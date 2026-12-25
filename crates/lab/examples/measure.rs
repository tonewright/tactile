// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Instant;
use tactile_fabric::LIVE;
use tactile_lab::{sleeve, N, ROWS};
use tactile_touch::{PINCH, PINCH_REACH};

fn summary(mut times: Vec<f64>) -> (f64, f64) {
    times.sort_by(f64::total_cmp);
    (
        times[times.len() / 2],
        times[(95 * times.len()).div_ceil(100) - 1],
    )
}

fn main() {
    println!("ms per 60 Hz frame, solve and output mapping timed separately");
    for fine in [false, true] {
        let mut g = sleeve(fine, 1.);
        for (case, vertex, by) in [
            ("edge", 0, [0., 0., -0.002]),
            ("patch", N * (ROWS / 2), [0.001, 0., 0.]),
        ] {
            let mut timings = vec![(Vec::new(), Vec::new()); 4];
            for rep in 0..6 {
                g.again();
                assert!(g.pinch(vertex, PINCH, PINCH_REACH));
                let mut travel = 0.;
                for i in 0..240 {
                    if i < 30 {
                        g.drag(by);
                    }
                    if i == 60 {
                        travel = g.let_go().unwrap();
                    }
                    let started = Instant::now();
                    g.step(travel, 1. / 60., LIVE);
                    let solve = started.elapsed();
                    let moved = Instant::now();
                    let points = std::hint::black_box(g.lies());
                    let map = moved.elapsed();
                    assert!(points.iter().all(|p| p.at.iter().all(|x| x.is_finite())));
                    let phase = match i {
                        0..30 => 0,
                        30..60 => 1,
                        60..90 => 2,
                        210..240 => 3,
                        _ => continue,
                    };
                    if rep > 0 {
                        timings[phase].0.push(solve.as_secs_f64() * 1000.);
                        timings[phase].1.push(map.as_secs_f64() * 1000.);
                    }
                }
            }
            for (name, (solve, map)) in ["drag", "hold", "release", "late"].into_iter().zip(timings)
            {
                let (p, q) = summary(solve);
                let (u, v) = summary(map);
                println!("{fine:5} {case:5} {name:7} solve p50 {p:.4} p95 {q:.4}   map p50 {u:.4} p95 {v:.4}");
            }
        }
    }
}
