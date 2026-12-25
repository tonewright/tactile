// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! Synthetic meshes in metres. The figure faces -Y, with +Z up.

use std::f64::consts::TAU;

use contour_math::{add, cross, norm, scale, sub, unit, Vec3};

/// How high the figure's knee and ankle are, in metres.
pub const KNEE: f64 = 0.5;
pub const ANKLE: f64 = 0.1;
/// Its bones, the left first.
pub const THIGH: [usize; 2] = [3, 7];
pub const CALF: [usize; 2] = [4, 8];
pub const FOOT: [usize; 2] = [5, 9];
/// Its left hand.
pub const HAND: usize = 14;
/// How many points a tube has round it.
pub const ROUND: u32 = 24;

/// The figure's bones, each its parent and its joint: the left is +x, up is +z, in metres.
pub fn joints() -> Vec<(Option<usize>, Vec3)> {
    let mut out: Vec<(Option<usize>, Vec3)> = Vec::new();
    let mut add = |parent: Option<usize>, joint: Vec3| {
        out.push((parent, joint));
        out.len() - 1
    };
    let hips = add(None, [0.0, 0.0, 1.0]);
    let chest = add(Some(hips), [0.0, 0.0, 1.3]);
    add(Some(chest), [0.0, 0.0, 1.6]);
    for side in [1.0, -1.0] {
        let thigh = add(Some(hips), [0.1 * side, 0.0, 0.9]);
        let calf = add(Some(thigh), [0.1 * side, 0.0, KNEE]);
        let foot = add(Some(calf), [0.1 * side, 0.0, ANKLE]);
        add(Some(foot), [0.1 * side, -0.13, 0.02]);
    }
    for side in [1.0, -1.0] {
        let shoulder = add(Some(chest), [0.05 * side, 0.0, 1.4]);
        let upper = add(Some(shoulder), [0.17 * side, 0.0, 1.4]);
        let fore = add(Some(upper), [0.45 * side, 0.0, 1.4]);
        let hand = add(Some(fore), [0.7 * side, 0.0, 1.4]);
        for finger in 0..4 {
            let y = 0.02 * f64::from(finger) - 0.03;
            let knuckle = add(Some(hand), [0.79 * side, y, 1.4]);
            let middle = add(Some(knuckle), [0.83 * side, y, 1.4]);
            add(Some(middle), [0.86 * side, y, 1.4]);
        }
    }
    out
}

/// Surfaces worn on the figure.
#[derive(Clone, Debug, Default)]
pub struct Made {
    pub places: Vec<Vec3>,
    pub weights: Vec<Vec<(usize, f64)>>,
    pub triangles: Vec<[u32; 3]>,
}

impl Made {
    /// It and `other` beside it.
    pub fn with(mut self, other: Made) -> Made {
        let first = self.places.len() as u32;
        self.places.extend(other.places);
        self.weights.extend(other.weights);
        self.triangles.extend(other.triangles.iter().map(|t| t.map(|v| v + first)));
        self
    }

    /// It with a tube round `line`, each place of it a centre and a radius, weighted to `bones`, each from how far along
    /// it begins, blended over `blend` either side.
    pub fn tube(mut self, line: &[(Vec3, f64)], bones: &[(usize, f64)], blend: f64) -> Made {
        let base = self.places.len() as u32;
        for (row, &(centre, radius)) in line.iter().enumerate() {
            let way = unit(sub(line[(row + 1).min(line.len() - 1)].0, line[row.saturating_sub(1)].0)).unwrap();
            let least = (0..3).min_by(|&a, &b| way[a].abs().total_cmp(&way[b].abs())).unwrap();
            let side = unit(cross(way, std::array::from_fn(|i| f64::from(u8::from(i == least))))).unwrap();
            let up = cross(way, side);
            let at = line[..=row].windows(2).map(|w| norm(sub(w[1].0, w[0].0))).sum::<f64>();
            for k in 0..ROUND {
                let (s, c) = (TAU * f64::from(k) / f64::from(ROUND)).sin_cos();
                self.places.push(add(centre, scale(add(scale(side, c), scale(up, s)), radius)));
                self.weights.push(skin(bones, at, blend));
            }
            if row > 0 {
                let (a, b) = (base + (row as u32 - 1) * ROUND, base + row as u32 * ROUND);
                for k in 0..ROUND {
                    let n = (k + 1) % ROUND;
                    self.triangles.extend([[a + k, a + n, b + n], [a + k, b + n, b + k]]);
                }
            }
        }
        self
    }
}

fn skin(bones: &[(usize, f64)], at: f64, blend: f64) -> Vec<(usize, f64)> {
    let k = bones.iter().rposition(|b| b.1 <= at + blend).unwrap_or(0);
    let over = ((at - bones[k].1) / blend).clamp(-1.0, 1.0) * 0.5 + 0.5;
    match k {
        0 => vec![(bones[0].0, 1.0)],
        _ if over < 1.0 => vec![(bones[k - 1].0, 1.0 - over), (bones[k].0, over)],
        _ => vec![(bones[k].0, 1.0)],
    }
}

/// What a tube is laid along: its centres and radii, and the bones that carry it, each from how far along it begins.
pub type Line = (Vec<(Vec3, f64)>, Vec<(usize, f64)>);

/// A leg's line from `top` down to its toes, the left's for 0.
pub fn leg(side: usize, top: f64) -> Line {
    let x = [0.1, -0.1][side];
    let rows = ((top - ANKLE) / 0.005).round() as usize;
    let mut line: Vec<(Vec3, f64)> = (0..=rows).map(|i| ([x, 0.0, top - 0.005 * i as f64], 0.05)).collect();
    line.extend((1..=24).map(|i| ([x, -0.005 * f64::from(i), ANKLE - 0.003 * f64::from(i)], 0.035)));
    (line, vec![(THIGH[side], 0.0), (CALF[side], top - KNEE), (FOOT[side], top - ANKLE)])
}

/// A stocking on that leg, its rim at 0.8.
pub fn stocking(side: usize) -> Made {
    let (line, bones) = leg(side, 0.8);
    Made::default().tube(&line, &bones, 0.03)
}
