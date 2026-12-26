// SPDX-License-Identifier: GPL-3.0-or-later
//! Offline inputs for the GPU benchmark. Keep fitted captures private.
use std::io::{BufWriter, Write};
use tactile_fabric::{Fracture, LACE};
use tactile_lab::{sleeve, specimen, N, ROWS};
use tactile_touch::PINCH_REACH;

fn main() {
    let input = std::env::args_os().nth(1).map(|p| {
        std::fs::read(p).unwrap().chunks_exact(4).map(|x| u32::from_le_bytes(x.try_into().unwrap())).collect::<Vec<_>>()
    });
    let mut g =
        if let Some(words) = &input { specimen::with_knit(words, true, 1., LACE).unwrap() } else { sleeve(true, 1.) };
    assert!(g.enable_fracture(Fracture::default()));
    let pts = g.lies_serial();
    let top = pts.iter().map(|p| p.at[2]).fold(f32::NEG_INFINITY, f32::max);
    let bottom = pts.iter().map(|p| p.at[2]).fold(f32::INFINITY, f32::min);
    let sign = pts[0].at[0].signum();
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
    let (edge, front) = if input.is_some() {
        (nearest(0.087, top, 0.), nearest(0.085, top * 0.6 + bottom * 0.4, 0.00065))
    } else {
        (0, N * (ROWS / 2))
    };
    for roll in [true, false] {
        g.again();
        let name = if roll { "roll" } else { "pull" };
        if roll {
            assert!(g.pinch(edge, 15., PINCH_REACH));
        } else {
            assert!(g.pinch_local(front, 25., PINCH_REACH));
        }
        for tick in 1..=90 {
            g.drag(if roll { [0., 0., -0.00135] } else { [sign * 0.000825, 0., 0.] });
            g.tick(0.);
            if ![24, 60, 90].contains(&tick) {
                continue;
            }
            let s = g.compute_probe().unwrap();
            println!("{name}-{tick}: {} active, {} colors, {} splits", s.order.len(), s.groups.len(), g.splits().len());
            assert!(!s.groups.is_empty());
            let mut file = BufWriter::new(std::fs::File::create(format!("target/{name}-{tick}.probe")).unwrap());
            for data in [
                s.material.as_flattened(),
                s.start.as_flattened(),
                s.vertices.as_flattened(),
                s.faces.as_flattened(),
                s.bends.as_flattened(),
                s.contacts.as_flattened(),
                s.colored.as_flattened(),
                s.production.as_flattened(),
            ] {
                file.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
                for f in data {
                    assert!(f.is_finite());
                    file.write_all(&f.to_le_bytes()).unwrap();
                }
            }
            for data in [s.order, s.groups] {
                file.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
                for i in data {
                    file.write_all(&i.to_le_bytes()).unwrap();
                }
            }
            file.flush().unwrap();
        }
    }
}
