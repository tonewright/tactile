// SPDX-License-Identifier: GPL-3.0-or-later
//! Model a 120 Hz host polling once per frame. Use a single shared worker
//! and keep drawing the last pose if the next one is late.
use std::time::{Duration, Instant};
use tactile_fabric::{
    worker::{Action, Input, Worker},
    Fracture, LACE,
};
use tactile_lab::{sleeve, specimen, N, ROWS};
use tactile_touch::PINCH_REACH;

fn percentiles(samples: &mut [Duration]) -> String {
    samples.sort_unstable();
    let at = |q: usize| samples[(samples.len() * q).div_ceil(100) - 1].as_secs_f64() * 1000.;
    format!("{:.4}/{:.4}", at(50), at(95))
}
fn main() {
    let serial = std::env::args_os().skip(1).any(|s| s == "--serial");
    let gather = std::env::args_os().skip(1).any(|s| s == "--gather");
    let files: Vec<_> = std::env::args_os()
        .skip(1)
        .filter(|s| s != "--serial" && s != "--gather")
        .map(|p| {
            std::fs::read(p)
                .unwrap()
                .chunks_exact(4)
                .map(|x| u32::from_le_bytes(x.try_into().unwrap()))
                .collect::<Vec<_>>()
        })
        .collect();
    for fine in [false, true] {
        let mut garments = if files.is_empty() {
            vec![sleeve(fine, 1.)]
        } else {
            files.iter().map(|words| specimen::with_knit(words, fine, 1., LACE).unwrap()).collect()
        };
        let mut anchors = vec![];
        for g in &mut garments {
            assert!(g.enable_fracture(Fracture::default()));
            let pts = g.lies_serial();
            let sign = pts[0].at[0].signum();
            let top = pts.iter().map(|p| p.at[2]).fold(f32::NEG_INFINITY, f32::max);
            let low = pts.iter().map(|p| p.at[2]).fold(f32::INFINITY, f32::min);
            let nearest = |x: f32, z: f32, depth: f32| {
                pts.iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| {
                        let d = |[u, v, w]: [f32; 3]| (u - sign * x).powi(2) + (w - z).powi(2) - v * depth;
                        d(a.at).total_cmp(&d(b.at))
                    })
                    .unwrap()
                    .0
            };
            anchors.push(if files.is_empty() {
                (0, N * (ROWS / 2), 1.)
            } else {
                (nearest(0.087, top, 0.), nearest(0.085, top * 0.6 + low * 0.4, 0.00065), sign)
            });
        }
        let mut worker = if serial { Worker::serial(garments) } else { Worker::new(garments) }.unwrap();
        let mut input = Vec::with_capacity(2 * anchors.len());
        for roll in [false, true] {
            let mut work = vec![];
            let mut host = vec![];
            let (mut late, mut missed, mut cuts) = (0, 0, 0);
            for rep in 0..3 {
                let start = Instant::now();
                let mut tick = 0;
                let mut sent = 0;
                let mut complete = false;
                for frame in 0..240 {
                    let due = start + Duration::from_secs_f64(frame as f64 / 120.);
                    std::thread::sleep(due.saturating_duration_since(Instant::now()));
                    let mark = Instant::now();
                    if sent > 0 {
                        let Some(poses) = worker.poll().unwrap() else {
                            if rep > 0 && tick <= 92 {
                                late += 1;
                            }
                            continue;
                        };
                        cuts = poses.iter().map(|p| p.splits.len()).sum::<usize>();
                        if rep > 0 && (3..=92).contains(&tick) {
                            let elapsed = worker.last_work();
                            work.push(elapsed);
                            if elapsed > Duration::from_secs_f64(sent as f64 / 120.) {
                                missed += 1;
                            }
                        }
                    }
                    if tick >= 92 {
                        complete = true;
                        break;
                    }
                    sent = (frame + 1 - tick).min(2).min(92 - tick);
                    input.clear();
                    for t in tick..tick + sent {
                        for (piece, &(edge, front, sign)) in anchors.iter().enumerate() {
                            let action = match t {
                                0 => Action::Repair,
                                1 if roll && !gather => Action::Roll { vertex: edge, newtons: 15., reach: PINCH_REACH },
                                1 => Action::Grab {
                                    vertex: if roll { edge } else { front },
                                    newtons: if roll { 15. } else { 25. },
                                    reach: PINCH_REACH,
                                    local: !roll,
                                },
                                _ => Action::Drag(if roll { [0., 0., -0.00135] } else { [sign * 0.000825, 0., 0.] }),
                            };
                            input.push(Input { piece, action });
                        }
                    }
                    worker.submit(&input).unwrap();
                    tick += sent;
                    if rep > 0 && tick > 2 {
                        host.push(mark.elapsed());
                    }
                }
                assert!(complete, "simulation could not keep up");
            }
            println!("pieces={} fine={fine} roll={roll} cuts={cuts} batches={} host {} worker {} ms late polls {late} over budget {missed}",
                anchors.len(),work.len(),percentiles(&mut host),percentiles(&mut work));
        }
    }
}
