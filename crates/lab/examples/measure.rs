// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Instant;
use tactile_fabric::LIVE;
use tactile_lab::{sleeve, specimen, N, ROWS};
use tactile_touch::{PINCH, PINCH_REACH};

fn summary(mut times: Vec<f64>) -> (f64, f64) {
    times.sort_by(f64::total_cmp);
    (times[times.len() / 2], times[(95 * times.len()).div_ceil(100) - 1])
}

fn main() {
    println!("ms per 60 Hz frame, solve and output mapping timed separately");
    let file = std::env::args_os().nth(1).map(|p| {
        let bytes = std::fs::read(p).expect("read lab specimen");
        let (words, tail) = bytes.as_chunks::<4>();
        assert!(tail.is_empty());
        words.iter().copied().map(u32::from_le_bytes).collect::<Vec<_>>()
    });
    for fine in [false, true] {
        let (mut g, edge, patch, sign) = if let Some(words) = &file {
            let mut g = specimen::from_words(words, fine, 1.).expect("fitted lab specimen");
            let points = g.lies();
            let top = points.iter().map(|p| p.at[2]).fold(f32::NEG_INFINITY, f32::max);
            let bottom = points.iter().map(|p| p.at[2]).fold(f32::INFINITY, f32::min);
            let sign = points.iter().map(|p| p.at[0]).sum::<f32>().signum();
            let nearest = |x: f32, z: f32| {
                (0..points.len())
                    .min_by(|&a, &b| {
                        let d = |i: usize| (points[i].at[0] - sign * x).powi(2) + (points[i].at[2] - z).powi(2);
                        d(a).total_cmp(&d(b))
                    })
                    .unwrap()
            };
            let edge = nearest(0.087, top);
            let patch = nearest(0.19, top * 0.73 + bottom * 0.27);
            println!("{} vertices, edge {edge}, patch {patch}", points.len());
            (g, edge, patch, sign)
        } else {
            (sleeve(fine, 1.), 0, N * (ROWS / 2), 1.)
        };
        for (case, vertex, by) in [("edge", edge, [0., 0., -0.002]), ("patch", patch, [sign * 0.001, 0., 0.])] {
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
            for (name, (solve, map)) in ["drag", "hold", "release", "late"].into_iter().zip(timings) {
                let (p, q) = summary(solve);
                let (u, v) = summary(map);
                println!("{fine:5} {case:5} {name:7} solve p50 {p:.4} p95 {q:.4}   map p50 {u:.4} p95 {v:.4}");
            }
        }
    }
}
