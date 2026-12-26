// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! Optional native host adapter. One sleeping thread services all pieces.
//! Submit one tick per 120 Hz interval or two at 60 Hz. Keep displaying the
//! previous pose if the worker has not finished. Drop off the render path
//! before unloading the host, since shutdown joins the thread.
use crate::{Garment, Lies, Split};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TryRecvError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Input for a piece at a single fixed tick. Index in the slice is its
/// index at construction. An omitted or sleeping piece costs no solve.
#[derive(Clone, Copy, Debug)]
pub struct Input {
    pub piece: usize,
    pub action: Action,
}

#[derive(Clone, Copy, Debug)]
pub enum Action {
    /// Move the opening (metres).
    Travel(f32),
    Grab {
        vertex: usize,
        newtons: f32,
        reach: f32,
        local: bool,
    },
    Drag([f32; 3]),
    Release,
    /// Relax at the last travel, skipping sleeping pieces.
    Settle,
    Repair,
}

/// Complete publication for one changed piece. Topology always accompanies
/// the matching positions. Unchanged pieces remain in the host's buffers.
#[derive(Default)]
pub struct Pose {
    pub piece: usize,
    pub vertices: Vec<Lies>,
    pub splits: Arc<[Split]>,
    pub moving: usize,
    pub slip: Option<f32>,
    pub travel: f32,
}

#[derive(Default)]
struct Packet {
    input: Vec<Input>,
    poses: Vec<Pose>,
    count: usize,
    elapsed: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Busy,
    InvalidBatch,
    Disconnected,
}

/// One request in flight, with two reused buffers. No Rayon pool, frame
/// queue, internal polling loop or render-thread wait for a tick.
pub struct Worker {
    sender: Option<SyncSender<Packet>>,
    receiver: Receiver<Packet>,
    thread: Option<JoinHandle<()>>,
    counts: Vec<u8>,
    current: Packet,
    spare: Option<Packet>,
}

impl Worker {
    /// Transfer ownership of freshly fitted pieces at zero travel during host setup.
    pub fn new(mut garments: Vec<Garment>) -> std::io::Result<Self> {
        let pieces = garments.len();
        let (sender, requests) = sync_channel::<Packet>(1);
        let (results, receiver) = sync_channel(1);
        let thread = thread::Builder::new().name("Tactile".into()).spawn(move || {
            let mut travel = vec![0.; pieces];
            let mut splits = vec![Arc::<[Split]>::default(); pieces];
            let mut changed = vec![false; pieces];
            while let Ok(mut batch) = requests.recv() {
                let started = Instant::now();
                changed.fill(false);
                for &Input { piece, action } in &batch.input {
                    let g = &mut garments[piece];
                    let t = &mut travel[piece];
                    match action {
                        Action::Travel(x) => {
                            if x == *t && g.moving() == 0 && g.slip().is_none() {
                                continue;
                            }
                            *t = x;
                        }
                        Action::Grab { vertex, newtons, reach, local } => {
                            if local {
                                g.pinch_local(vertex, newtons, reach);
                            } else {
                                g.pinch(vertex, newtons, reach);
                            }
                        }
                        Action::Drag(delta) => g.drag(delta),
                        Action::Release => *t = g.let_go().unwrap_or(*t),
                        Action::Settle if g.moving() == 0 && g.slip().is_none() => continue,
                        Action::Settle => {}
                        Action::Repair => {
                            g.again();
                            splits[piece] = Arc::default();
                            *t = 0.;
                            changed[piece] = true;
                            continue;
                        }
                    }
                    g.tick(*t);
                    changed[piece] = true;
                }
                batch.count = 0;
                for (piece, g) in garments.iter_mut().enumerate() {
                    if !changed[piece] {
                        continue;
                    }
                    if batch.count == batch.poses.len() {
                        batch.poses.push(Pose::default());
                    }
                    let pose = &mut batch.poses[batch.count];
                    batch.count += 1;
                    pose.piece = piece;
                    pose.travel = travel[piece];
                    pose.moving = g.moving();
                    pose.slip = g.slip();
                    pose.vertices.clear();
                    pose.vertices.extend_from_slice(g.lies_serial());
                    // A split's banks are immutable until repair.
                    if splits[piece].len() != g.splits().len() {
                        splits[piece] = Arc::from(g.splits());
                    }
                    pose.splits = Arc::clone(&splits[piece]);
                }
                batch.elapsed = started.elapsed();
                if results.send(batch).is_err() {
                    break;
                }
            }
        })?;
        let packet = || Packet { input: Vec::with_capacity(2 * pieces), ..Packet::default() };
        Ok(Self {
            sender: Some(sender),
            receiver,
            thread: Some(thread),
            counts: vec![0; pieces],
            current: packet(),
            spare: Some(packet()),
        })
    }

    /// At most two successive ticks per piece, in input order. On Busy no
    /// input was consumed. Retain transitions and coalesce drag in the host.
    pub fn submit(&mut self, input: &[Input]) -> Result<(), Error> {
        if self.spare.is_none() {
            return Err(Error::Busy);
        }
        self.counts.fill(0);
        if input.is_empty() || input.len() > 2 * self.counts.len() {
            return Err(Error::InvalidBatch);
        }
        for a in input {
            let count = self.counts.get_mut(a.piece).ok_or(Error::InvalidBatch)?;
            if *count == 2 || matches!(a.action, Action::Travel(t) if !t.is_finite()) {
                return Err(Error::InvalidBatch);
            }
            *count += 1;
        }
        let mut batch = self.spare.take().unwrap();
        batch.input.clear();
        batch.input.extend_from_slice(input);
        // Only poll can return the spare, so the one-slot channel is empty.
        self.sender.as_ref().unwrap().try_send(batch).map_err(|_| Error::Disconnected)
    }

    /// Time spent processing the last collected batch, including output mapping.
    pub fn last_work(&self) -> Duration {
        self.current.elapsed
    }

    /// Collect a completed publication without waiting. None means reuse
    /// the last display buffers, Some(empty) means all inputs were asleep.
    pub fn poll(&mut self) -> Result<Option<&[Pose]>, Error> {
        match self.receiver.try_recv() {
            Ok(packet) => {
                self.spare = Some(std::mem::replace(&mut self.current, packet));
                Ok(Some(&self.current.poses[..self.current.count]))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(Error::Disconnected),
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        drop(self.sender.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        tests::{garment, tube, AROUND},
        Fracture,
    };

    #[test]
    fn bounded_publication_matches_direct_ticks_through_split_and_repair() {
        let (points, faces) = tube(AROUND);
        let mut g = garment(&points, &faces).unwrap();
        assert!(g.enable_fracture(Fracture::default()));
        let mut worker = Worker::new(vec![g.clone()]).unwrap();
        let send = |action| Input { piece: 0, action };
        assert_eq!(worker.submit(&[send(Action::Settle); 3]), Err(Error::InvalidBatch));
        assert_eq!(worker.submit(&[send(Action::Travel(f32::NAN))]), Err(Error::InvalidBatch));
        let vertex = 8 * AROUND as usize;
        let mut travel = 0.;
        let mut broke = false;
        for i in 0..70 {
            let action = match i {
                0 => Action::Grab { vertex, newtons: 35., reach: 0.015, local: true },
                1..=45 => Action::Drag([0.001, 0., 0.]),
                46 => Action::Release,
                69 => Action::Repair,
                _ => Action::Settle,
            };
            let batch = [send(action); 2];
            let n = if matches!(action, Action::Drag(_)) { 2 } else { 1 };
            worker.submit(&batch[..n]).unwrap();
            assert_eq!(worker.submit(&batch), Err(Error::Busy));
            for _ in 0..n {
                match action {
                    Action::Grab { .. } => assert!(g.pinch_local(vertex, 35., 0.015)),
                    Action::Drag(d) => g.drag(d),
                    Action::Release => travel = g.let_go().unwrap(),
                    Action::Repair => {
                        g.again();
                        continue;
                    }
                    _ => {}
                }
                g.tick(travel);
            }
            let start = std::time::Instant::now();
            loop {
                if let Some(poses) = worker.poll().unwrap() {
                    if poses.is_empty() {
                        assert_eq!(g.moving(), 0);
                        break;
                    }
                    let pose = &poses[0];
                    assert_eq!(pose.vertices, g.lies_serial());
                    assert_eq!(&*pose.splits, g.splits());
                    assert_eq!(pose.slip, g.slip());
                    broke |= !pose.splits.is_empty();
                    break;
                }
                assert!(start.elapsed().as_secs() < 15);
                thread::yield_now();
            }
        }
        assert!(broke && g.splits().is_empty());
    }
}
