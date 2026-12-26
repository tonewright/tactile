// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Instant;
use tactile_fabric::{Fracture, FISHNET, LACE, LIVE, SHEER};
use tactile_lab::{sleeve, specimen, N, ROWS};

fn main() {
    let input = std::env::args_os().nth(1).map(|p| {
        std::fs::read(p).unwrap().chunks_exact(4).map(|x| u32::from_le_bytes(x.try_into().unwrap())).collect::<Vec<_>>()
    });
    for fine in [false, true] {
        for (style, knit) in [LACE, SHEER, FISHNET].into_iter().enumerate() {
            if input.is_none() && style > 0 {
                break;
            }
            let mut g = if let Some(words) = &input {
                specimen::with_knit(words, fine, 1., knit).unwrap()
            } else {
                sleeve(fine, 1.)
            };
            let pts = g.lies();
            let top = pts.iter().map(|p| p.at[2]).fold(f32::NEG_INFINITY, f32::max);
            let bottom = pts.iter().map(|p| p.at[2]).fold(f32::INFINITY, f32::min);
            let sign = pts[0].at[0].signum();
            let nearest = |x: f32, z: f32| {
                (0..pts.len())
                    .min_by(|&a, &b| {
                        let d = |i: usize| {
                            (pts[i].at[0] - sign * x).powi(2) + (pts[i].at[2] - z).powi(2) - pts[i].at[1] * 0.00065
                        };
                        d(a).total_cmp(&d(b))
                    })
                    .unwrap()
            };
            let side = if input.is_some() { nearest(0.19, top * 0.73 + bottom * 0.27) } else { N * (ROWS / 2) };
            let front = if input.is_some() { nearest(0.085, top * 0.6 + bottom * 0.4) } else { side + N / 4 };
            assert!(g.enable_fracture(Fracture::default()));
            for (v, dir) in [(side, [sign, 0., 0.]), (front, [sign, 0., 0.]), (front, [0., 0., -1.])] {
                for force in [4., 10., 20., 35.] {
                    g.again();
                    assert!(g.pinch_local(v, force, 0.015));
                    let mut first = 0;
                    let mut gap = 0f32;
                    let mut travel = 0.;
                    let mut slip = 0.;
                    let mut cost = Vec::new();
                    let mut edits = Vec::new();
                    for i in 1..=165 {
                        if i <= 45 {
                            g.drag(dir.map(|x| x * 0.002));
                        }
                        if i == 60 {
                            slip = g.slip().unwrap();
                            travel = g.let_go().unwrap();
                        }
                        let n = g.splits().len();
                        let now = Instant::now();
                        g.step(travel, 1. / 60., LIVE);
                        let dt = now.elapsed().as_secs_f32() * 1000.;
                        if g.splits().len() != n {
                            if first == 0 {
                                first = i;
                            }
                            edits.push(dt);
                        } else if i <= 45 {
                            cost.push(dt);
                        }
                        for j in 0..g.splits().len() {
                            gap = gap.max(g.opening(j).unwrap());
                        }
                        if i == 45 || i == 165 {
                            assert!(g.lies().iter().all(|p| p.at.iter().all(|x| x.is_finite())));
                        }
                    }
                    let post = (0..g.splits().len()).map(|i| g.opening(i).unwrap()).fold(0f32, f32::max);
                    cost.sort_by(f32::total_cmp);
                    let name = if dir[2] != 0. {
                        "down"
                    } else if v == side {
                        "side"
                    } else {
                        "front"
                    };
                    let worst = edits.into_iter().fold(0f32, f32::max);
                    println!(
                        "fine {fine} style {style} {name} {force:2}N start {first:2} count {} max/post {:.1}/{:.1} mm slip {:.0} solve {:.2}/{:.2} split max {worst:.2} ms",
                        g.splits().len(),gap*1000.,post*1000.,slip*1000.,cost[cost.len()/2],cost[cost.len()*95/100],
                    );
                }
            }
        }
    }
}
