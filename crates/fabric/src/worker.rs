// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! Optional native host adapter. At most two sleeping threads service the active set.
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
    /// Guide the rim outward while dragging along the limb.
    Roll {
        vertex: usize,
        newtons: f32,
        reach: f32,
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
    /// Compression samples for the support, synchronized with these vertices.
    pub compression: Vec<crate::Indent>,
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

// A piece owns its history and never shares mutable solver state. Move
// only its box and a recycled output buffer between the two threads.
struct Piece {
    garment: Garment,
    travel: f32,
    splits: Arc<[Split]>,
    actions: Vec<Action>,
}

struct Job {
    piece: usize,
    slot: usize,
    state: Box<Piece>,
    pose: Pose,
    changed: bool,
}

impl Job {
    fn run(&mut self) {
        let Piece { garment: g, travel, splits, actions } = &mut *self.state;
        for action in actions.drain(..) {
            match action {
                Action::Travel(x) => {
                    if x == *travel && g.moving() == 0 && g.slip().is_none() {
                        continue;
                    }
                    *travel = x;
                }
                Action::Grab { vertex, newtons, reach, local } => {
                    if local {
                        g.pinch_local(vertex, newtons, reach);
                    } else {
                        g.pinch(vertex, newtons, reach);
                    }
                }
                Action::Roll { vertex, newtons, reach } => {
                    g.roll_cuff(vertex, newtons, reach);
                }
                Action::Drag(delta) => g.drag(delta),
                Action::Release => *travel = g.let_go().unwrap_or(*travel),
                Action::Settle if g.moving() == 0 && g.slip().is_none() => continue,
                Action::Settle => {}
                Action::Repair => {
                    g.again();
                    *splits = Arc::default();
                    *travel = 0.;
                    self.changed = true;
                    continue;
                }
            }
            g.tick(*travel);
            self.changed = true;
        }
        if !self.changed {
            return;
        }
        self.pose.piece = self.piece;
        self.pose.travel = *travel;
        self.pose.moving = g.moving();
        self.pose.slip = g.slip();
        self.pose.compression.clear();
        self.pose.compression.extend_from_slice(g.compression());
        self.pose.vertices.clear();
        self.pose.vertices.extend_from_slice(g.lies_serial());
        // A split's banks are immutable until repair.
        if splits.len() != g.splits().len() {
            *splits = Arc::from(g.splits());
        }
        self.pose.splits = Arc::clone(splits);
    }
}

impl Worker {
    /// Transfer freshly fitted pieces at zero travel. Use one extra thread
    /// only when the host has multiple cores and multiple pieces.
    pub fn new(garments: Vec<Garment>) -> std::io::Result<Self> {
        let parallel = garments.len() > 1 && thread::available_parallelism().is_ok_and(|n| n.get() > 1);
        Self::start(garments, parallel)
    }

    /// Keep a strict single-thread budget even for simultaneous garments.
    pub fn serial(garments: Vec<Garment>) -> std::io::Result<Self> {
        Self::start(garments, false)
    }

    fn start(garments: Vec<Garment>, parallel: bool) -> std::io::Result<Self> {
        let pieces = garments.len();
        let (sender, requests) = sync_channel::<Packet>(1);
        let (results, receiver) = sync_channel(1);
        let (dispatch, tasks) = sync_channel::<Vec<Job>>(1);
        let (done, completed) = sync_channel(1);
        let helper = if parallel {
            Some(thread::Builder::new().name("Tactile pair".into()).spawn(move || {
                while let Ok(mut jobs) = tasks.recv() {
                    jobs.iter_mut().for_each(Job::run);
                    if done.send(jobs).is_err() {
                        break;
                    }
                }
            })?)
        } else {
            None
        };
        let thread = thread::Builder::new().name("Tactile".into()).spawn(move || {
            let mut states: Vec<_> = garments
                .into_iter()
                .map(|garment| {
                    Some(Box::new(Piece {
                        garment,
                        travel: 0.,
                        splits: Arc::default(),
                        actions: Vec::with_capacity(2),
                    }))
                })
                .collect();
            let mut local = Vec::with_capacity(pieces);
            let mut remote = Vec::with_capacity(pieces / 2);
            let mut changed = vec![false; pieces];
            while let Ok(mut batch) = requests.recv() {
                let started = Instant::now();
                for &Input { piece, action } in &batch.input {
                    let state = states[piece].as_mut().unwrap();
                    if state.actions.is_empty()
                        && matches!(action, Action::Settle)
                        && state.garment.moving() == 0
                        && state.garment.slip().is_none()
                    {
                        continue;
                    }
                    state.actions.push(action);
                }
                let mut slots = 0;
                for (piece, state) in states.iter_mut().enumerate() {
                    if state.as_ref().unwrap().actions.is_empty() {
                        continue;
                    }
                    if slots == batch.poses.len() {
                        batch.poses.push(Pose::default());
                    }
                    let pose = std::mem::take(&mut batch.poses[slots]);
                    let job = Job { piece, slot: slots, state: state.take().unwrap(), pose, changed: false };
                    if parallel && slots % 2 == 1 {
                        remote.push(job);
                    } else {
                        local.push(job);
                    }
                    slots += 1;
                }
                if remote.is_empty() {
                    local.iter_mut().for_each(Job::run);
                } else {
                    if dispatch.send(remote).is_err() {
                        break;
                    }
                    local.iter_mut().for_each(Job::run);
                    let Ok(jobs) = completed.recv() else { break };
                    remote = jobs;
                }
                // Restore input ownership and publish in stable piece order.
                for job in local.drain(..).chain(remote.drain(..)) {
                    states[job.piece] = Some(job.state);
                    changed[job.slot] = job.changed;
                    batch.poses[job.slot] = job.pose;
                }
                batch.count = 0;
                for (slot, &publish) in changed[..slots].iter().enumerate() {
                    if publish {
                        batch.poses.swap(batch.count, slot);
                        batch.count += 1;
                    }
                }
                batch.elapsed = started.elapsed();
                if results.send(batch).is_err() {
                    break;
                }
            }
            drop(dispatch);
            if let Some(helper) = helper {
                let _ = helper.join();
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
    fn parallel_batches_match_serial_through_grab_split_release_and_repair() {
        let (points, faces) = tube(AROUND);
        let mut g = garment(&points, &faces).unwrap();
        assert!(g.enable_fracture(Fracture::default()));
        g.set_compression(true);
        let mut serial = Worker::serial(vec![g.clone(); 3]).unwrap();
        let mut parallel = Worker::start(vec![g; 3], true).unwrap();
        let mut broke = false;
        fn collect(worker: &mut Worker) -> &[Pose] {
            let start = Instant::now();
            while worker.poll().unwrap().is_none() {
                assert!(start.elapsed().as_secs() < 15);
                thread::yield_now();
            }
            &worker.current.poses[..worker.current.count]
        }
        for tick in 0..110 {
            let mut input = vec![];
            // Deliberately submit out of order. Change the active subset
            // so that a garment can move between threads across ticks.
            for piece in [2, 0, 1] {
                if piece == 0 && tick % 3 == 1 && tick < 45 {
                    continue;
                }
                let action = match tick {
                    0 if piece == 0 => Action::Roll { vertex: 0, newtons: 15., reach: 0.015 },
                    1..=45 if piece == 0 => Action::Drag([0., 0., -0.00135]),
                    0 => Action::Grab {
                        vertex: 8 * AROUND as usize + piece,
                        newtons: 35.,
                        reach: 0.015,
                        local: piece != 0,
                    },
                    1..=45 => Action::Drag([0.001, 0., 0.]),
                    46 => Action::Release,
                    108 => Action::Repair,
                    _ => Action::Settle,
                };
                input.push(Input { piece, action });
                if matches!(action, Action::Drag(_)) {
                    input.push(Input { piece, action });
                }
            }
            serial.submit(&input).unwrap();
            parallel.submit(&input).unwrap();
            let a = collect(&mut serial);
            let b = collect(&mut parallel);
            assert_eq!(a.len(), b.len());
            assert!(b.windows(2).all(|p| p[0].piece < p[1].piece));
            if tick == 0 || tick == 108 {
                assert_eq!(b.len(), 3);
            }
            if tick == 109 {
                assert!(b.is_empty());
            }
            for (a, b) in a.iter().zip(b) {
                assert_eq!(a.piece, b.piece);
                assert_eq!(a.moving, b.moving);
                assert_eq!(a.travel, b.travel);
                assert_eq!(a.slip, b.slip);
                assert_eq!(a.splits, b.splits);
                assert_eq!(a.vertices, b.vertices);
                assert_eq!(a.compression, b.compression);
                if a.piece == 0 && tick == 46 {
                    assert!(a.compression[0].depth > 0.);
                }
                broke |= !b.splits.is_empty();
            }
        }
        assert!(broke);
    }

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
