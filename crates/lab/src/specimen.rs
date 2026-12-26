// SPDX-License-Identifier: GPL-3.0-or-later
//! Lab-only interchange for a welded rest mesh and its fitted cross sections.
//! All words are little endian. Coordinates are metres, Z up.
use tactile_fabric::{Garment, Grain, Limb, Ring, FOLDS, STOCKING};

pub fn from_words(words: &[u32], fine: bool, grip: f32) -> Option<Garment> {
    with_knit(words, fine, grip, STOCKING)
}

/// Bind a lab mesh to a material independently of its optical maps.
pub fn with_knit(words: &[u32], fine: bool, grip: f32, mut knit: tactile_fabric::Knit) -> Option<Garment> {
    let (&[nv, nt, nr, sides], body) = words.split_at_checked(4)? else {
        return None;
    };
    if !(3..=250_000).contains(&nv)
        || !(1..=500_000).contains(&nt)
        || !(2..=2048).contains(&nr)
        || !(3..=128).contains(&sides)
        || body.len() != (3 + 3 * nv + 3 * nt + nr * (9 + sides)) as usize
    {
        return None;
    }
    let mut it = body.iter().copied();
    let mut vector = || [(); 3].map(|_| f32::from_bits(it.next().unwrap()));
    let down = vector();
    let places: Vec<_> = (0..nv).map(|_| vector()).collect();
    let triangles: Vec<_> = (0..nt).map(|_| [(); 3].map(|_| it.next().unwrap())).collect();
    if triangles.iter().flatten().any(|&v| v >= nv)
        || !places.iter().flatten().chain(&down).all(|x| x.is_finite() && x.abs() < 10.)
    {
        return None;
    }
    let mut values = it.map(f32::from_bits);
    let rings = (0..nr)
        .map(|_| Ring {
            centre: [(); 3].map(|_| values.next().unwrap()),
            across: [(); 2].map(|_| [(); 3].map(|_| values.next().unwrap())),
            reach: values.by_ref().take(sides as usize).collect(),
        })
        .collect();
    let limb = Limb::new(rings, triangles.iter().map(|t| t.map(|i| places[i as usize])))?;
    let grain = if fine { FOLDS } else { Grain { round: 32, row: 0.009 } };
    knit.grip *= grip;
    knit.slip *= grip;
    let mut garment = Garment::new(&places, &triangles, limb, knit, grain, down)?;
    garment.set_compression(true);
    Some(garment)
}

#[test]
fn incomplete_or_oversized_specimens_fail_before_allocating() {
    for data in [&[][..], &[10, 20, 3, 16], &[u32::MAX; 4]] {
        assert!(from_words(data, false, 1.).is_none());
    }
}
