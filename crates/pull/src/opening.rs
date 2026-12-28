// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::HashMap;

use contour_math::{cells, cross, dot, sub, unit, Vec3};

use crate::limb::Along;

// Corners this near are one, in metres: a texture's seam splits a vertex where the surface is whole.
const ONE: f64 = 1e-5;
// How far down the piece its opening is looked for, a share of it: a lace's points stand above the rim they hang from.
const NEAR: f64 = 0.15;

/// How far along its limb the rim nearest the start of a piece lying from `least` to `end` is; none where no rim near
/// it goes round the limb.
pub(crate) fn top(
    along: &Along,
    places: &[Vec3],
    triangles: &[[u32; 3]],
    (least, end): (f64, f64),
    metre: f64,
) -> Option<f64> {
    let mut one: HashMap<[i64; 3], usize> = HashMap::new();
    let mut at: Vec<Vec3> = Vec::new();
    let mut corner = |v: u32| {
        let p = places[v as usize];
        *one.entry(cells::key(p, ONE * metre)).or_insert_with(|| {
            at.push(p);
            at.len() - 1
        })
    };
    let mut edges: HashMap<(usize, usize), u32> = HashMap::new();
    for t in triangles {
        let c = t.map(&mut corner);
        for k in 0..3 {
            let (a, b) = (c[k], c[(k + 1) % 3]);
            if a != b {
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    let mut open: Vec<(usize, usize)> = edges.into_iter().filter(|e| e.1 == 1).map(|e| e.0).collect();
    // A sloping rim must be averaged in the same order on every bake.
    open.sort_unstable();
    let mut joined = union_find::UnionFind::new(at.len());
    open.iter().for_each(|&(a, b)| {
        joined.join(a, b);
    });
    let mut rings: HashMap<usize, Vec<usize>> = HashMap::new();
    for &(a, b) in &open {
        rings.entry(joined.root(a)).or_default().extend([a, b]);
    }
    let round = |ring: &Vec<usize>, s: f64| {
        let (centre, way) = along.place(s);
        let side = across(way);
        let mut sides = 0_u8;
        for &v in ring {
            let off = sub(at[v], centre);
            let turn = dot(off, cross(way, side)).atan2(dot(off, side)).rem_euclid(std::f64::consts::TAU);
            sides |= 1 << ((turn / std::f64::consts::TAU * 8.0) as u32).min(7);
        }
        // Allow a sparsely sampled rim to miss one octant.
        sides.count_ones() >= 7
    };
    rings
        .values()
        .map(|ring| (ring, ring.iter().map(|&v| along.of(at[v]).0).sum::<f64>() / ring.len() as f64))
        .filter(|&(ring, s)| s <= least + NEAR * (end - least) && round(ring, s))
        .map(|r| r.1)
        .min_by(f64::total_cmp)
}

/// A way square to `way`.
pub(crate) fn across(way: Vec3) -> Vec3 {
    let axis = (0..3).min_by(|&a, &b| way[a].abs().total_cmp(&way[b].abs())).unwrap_or(0);
    unit(cross(way, std::array::from_fn(|k| if k == axis { 1.0 } else { 0.0 }))).unwrap_or([1.0, 0.0, 0.0])
}
