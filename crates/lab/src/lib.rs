// SPDX-License-Identifier: GPL-3.0-or-later
//! Shared sample for native measurements and the browser. Positions are metres, Z points up.
use tactile_fabric::{Garment, Grain, Limb, Ring, STOCKING};

pub const N: usize = 64;
pub const ROWS: usize = 65;
pub const LENGTH: f32 = 0.24;
pub const RADIUS: f32 = 0.05;
const LIGHT: Grain = Grain { round: 32, row: 0.009 };

pub fn sleeve(fine: bool, grip: f32) -> Garment {
    let places: Vec<_> = (0..N * ROWS)
        .map(|i| {
            let (s, c) = (std::f32::consts::TAU * (i % N) as f32 / N as f32).sin_cos();
            [RADIUS * c, RADIUS * s, -LENGTH * (i / N) as f32 / (ROWS - 1) as f32]
        })
        .collect();
    let triangles: Vec<_> = (0..N * (ROWS - 1))
        .flat_map(|i| {
            let a = i as u32;
            let b = (i / N * N + (i + 1) % N) as u32;
            [[a, a + N as u32, b], [b, a + N as u32, b + N as u32]]
        })
        .collect();
    let rings = (0..=8)
        .map(|i| Ring {
            centre: [0., 0., -LENGTH * i as f32 / 8.],
            across: [[1., 0., 0.], [0., -1., 0.]],
            reach: vec![RADIUS; 16],
        })
        .collect();
    let limb = Limb::new(rings, triangles.iter().map(|t| t.map(|v| places[v as usize]))).unwrap();
    let grain = if fine { tactile_fabric::FOLDS } else { LIGHT };
    let mut knit = STOCKING;
    knit.grip *= grip;
    knit.slip *= grip;
    let mut garment = Garment::new(&places, &triangles, limb, knit, grain, [0., 0., -1.]).unwrap();
    garment.set_compression(true);
    garment
}

#[cfg(target_arch = "wasm32")]
mod browser;
pub mod specimen;

#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
#[doc = include_str!("../../../docs/INTEGRATION.md")]
mod guides {}
