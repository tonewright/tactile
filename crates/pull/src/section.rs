// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use std::f64::consts::TAU;

use contour_math::{add, cross, dot, norm, scale, sub, unit, Vec3};
use tactile_cut::{Section, SIDES};

use crate::limb::Along;
use crate::{opening, Mesh, Refused, Under};

/// How far apart the sections of a limb are, in metres.
pub(crate) const APART: f64 = 0.005;

// A triangle is read at points this near one another, in metres, so no side of a section it crosses is passed by.
const GRAIN: f64 = 0.002;
const MAX_SUBDIVISIONS: usize = 64;
// How deep under a piece, and how far through it, the skin it is worn on lies, in metres.
const DEEP: f64 = 0.04;
const THROUGH: f64 = 0.003;
// Skin as far out as the piece, to this much in metres, is under it: a stocking is often the leg's own surface again.
const FLUSH: f64 = 0.0005;
// A section is whole with this many sides seen, a slit or a seam's gap let pass, and a piece goes round its limb, or
// has skin under it, where this share of its sections are, as an opening cut aslant leaves its first ones open.
const WHOLE: usize = 13;
const MOST: f64 = 0.8;
const MAX_INFLUENCES: usize = 4;
const MIN_WEIGHT_SHARE: f64 = 1e-3;

#[derive(Clone)]
struct Seen {
    at: Vec3,
    from: [(u32, f64); 3],
}

fn subdivisions(corners: [Vec3; 3], grain: f64) -> usize {
    let long = (0..3).map(|k| norm(sub(corners[k], corners[(k + 1) % 3]))).fold(0.0, f64::max);
    ((long / grain).ceil() as usize).clamp(1, MAX_SUBDIVISIONS)
}

/// Count the section samples for all supplied garment triangles, stopping at the first
/// triangle that would exceed `limit`. Returns `None` if the limit would be exceeded.
///
/// Pass the same validated positions, in-range indices and units per metre as for [`crate::find`].
/// This counts visits before side selection and section clipping. It excludes any separate
/// support surfaces. No sample storage is allocated.
///
/// # Panics
///
/// An out-of-range vertex index can panic.
pub fn garment_samples(places: &[Vec3], triangles: &[[u32; 3]], metre: f64, limit: usize) -> Option<usize> {
    let grain = GRAIN * metre;
    let mut remaining = limit;
    for triangle in triangles {
        let n = subdivisions(triangle.map(|i| places[i as usize]), grain);
        // The inclusive rows below contain n + 1, n, ..., 1 samples.
        remaining = remaining.checked_sub((n + 1) * (n + 2) / 2)?;
    }
    Some(limit - remaining)
}

fn read_at(corners: [Vec3; 3], grain: f64, mut each: impl FnMut(Vec3, [f64; 3])) {
    let n = subdivisions(corners, grain);
    for i in 0..=n {
        for j in 0..=n - i {
            let (u, v) = (i as f64 / n as f64, j as f64 / n as f64);
            let w = [1.0 - u - v, u, v];
            each(add(scale(corners[0], w[0]), add(scale(corners[1], w[1]), scale(corners[2], w[2]))), w);
        }
    }
}

struct Frame {
    centre: Vec3,
    way: Vec3,
    across: [Vec3; 2],
}

impl Frame {
    fn turned(&self, p: Vec3) -> (usize, f64) {
        let off = sub(p, self.centre);
        let (x, y) = (dot(off, self.across[0]), dot(off, self.across[1]));
        let side = (y.atan2(x).rem_euclid(TAU) / TAU * SIDES as f64) as usize;
        (side.min(SIDES - 1), x.hypot(y))
    }
}

fn filled<T: Clone>(sides: [Option<T>; SIDES]) -> Option<[T; SIDES]> {
    let near = |k: usize| {
        (0..=SIDES / 2).find_map(|d| sides[(k + d) % SIDES].clone().or_else(|| sides[(k + SIDES - d) % SIDES].clone()))
    };
    let all: Vec<T> = (0..SIDES).map(near).collect::<Option<_>>()?;
    all.try_into().ok()
}

/// The sections of the limb from `top` to `end` along it: the surface under the piece where one lies there, the piece's
/// own where the game draws its skin, each point weighted as the piece is there.
pub(crate) fn read(
    along: &Along,
    mesh: &Mesh,
    triangles: &[[u32; 3]],
    under: &Under,
    (top, end): (f64, f64),
    metre: f64,
) -> Result<Vec<Section>, Refused> {
    let (apart, grain) = (APART * metre, GRAIN * metre);
    let count = ((end - top) / apart).ceil().max(2.0) as usize;
    let cell = |s: f64| ((s - top) / apart).floor();
    let mut worn: Vec<Vec<Seen>> = vec![Vec::new(); count];
    for t in triangles {
        read_at(t.map(|v| mesh.places[v as usize]), grain, |at, w| {
            let k = cell(along.of(at).0);
            if k >= 0.0 && k < count as f64 {
                worn[k as usize].push(Seen { at, from: std::array::from_fn(|c| (t[c], w[c])) });
            }
        });
    }
    let frames = frames(along, &worn, top, apart);
    let mut reach: Vec<[Option<(f64, usize)>; SIDES]> = vec![[None; SIDES]; count];
    let mut mean = vec![[(0.0, 0.0); SIDES]; count];
    for (k, seen) in worn.iter().enumerate() {
        for (i, s) in seen.iter().enumerate() {
            let (side, r) = frames[k].turned(s.at);
            mean[k][side].0 += r;
            mean[k][side].1 += 1.0;
            if reach[k][side].is_none_or(|(most, _)| r > most) {
                reach[k][side] = Some((r, i));
            }
        }
    }
    let round = reach.iter().filter(|r| r.iter().flatten().count() >= WHOLE).count();
    if (round as f64) < MOST * count as f64 {
        return Err(Refused::Open);
    }
    let own: Vec<[Option<f64>; SIDES]> = mean.iter().map(|m| m.map(|(sum, n)| (n > 0.0).then(|| sum / n))).collect();
    let skin = beneath(along, &frames, &reach, under, (top, apart), metre);
    let skin = if inward(&skin, &reach, metre) { skin } else { vec![[None; SIDES]; count] };
    let covered = skin.iter().filter(|s| s.iter().flatten().count() >= WHOLE).count();
    if (covered as f64) < MOST * count as f64 && !under.game {
        return Err(Refused::Bare);
    }

    let mut out: Vec<Option<Section>> = frames
        .iter()
        .enumerate()
        .map(|(k, frame)| {
            let lies = match skin[k].iter().flatten().count() >= WHOLE {
                true => skin[k],
                false => own[k],
            };
            let from = filled(reach[k].map(|r| r.map(|(_, i)| &worn[k][i])))?;
            Some(Section {
                centre: frame.centre,
                across: frame.across,
                reach: filled(lies)?,
                skin: from.map(|s| weighted(mesh, s)),
            })
        })
        .collect();
    for k in 1..count {
        if out[k].is_none() {
            out[k] = out[k - 1].clone().map(|s| Section { centre: frames[k].centre, ..s });
        }
    }
    for k in (0..count - 1).rev() {
        if out[k].is_none() {
            out[k] = out[k + 1].clone().map(|s| Section { centre: frames[k].centre, ..s });
        }
    }
    out.into_iter().collect::<Option<_>>().ok_or(Refused::Open)
}

fn frames(along: &Along, worn: &[Vec<Seen>], top: f64, apart: f64) -> Vec<Frame> {
    let mut side = opening::across(along.place(top).1);
    let mut off = [0.0; 3];
    worn.iter()
        .enumerate()
        .map(|(k, seen)| {
            let (on, way) = along.place(top + (k as f64 + 0.5) * apart);
            side = unit(sub(side, scale(way, dot(side, way)))).unwrap_or_else(|| opening::across(way));
            let across = [side, cross(way, side)];
            let mut frame = Frame { centre: add(on, off), way, across };
            for _ in 0..4 {
                let mut sides = [([0.0; 2], 0.0); SIDES];
                for s in seen {
                    let (k, _) = frame.turned(s.at);
                    let o = sub(s.at, frame.centre);
                    sides[k].0[0] += dot(o, across[0]);
                    sides[k].0[1] += dot(o, across[1]);
                    sides[k].1 += 1.0;
                }
                let seen: Vec<[f64; 2]> = sides.iter().filter(|s| s.1 > 0.0).map(|s| s.0.map(|x| x / s.1)).collect();
                if seen.len() < WHOLE {
                    break;
                }
                let mid = |i: usize| seen.iter().map(|p| p[i]).sum::<f64>() / seen.len() as f64;
                frame.centre = add(frame.centre, add(scale(across[0], mid(0)), scale(across[1], mid(1))));
            }
            off = sub(frame.centre, on);
            off = sub(off, scale(frame.way, dot(off, frame.way)));
            frame
        })
        .collect()
}

fn inward(skin: &[[Option<f64>; SIDES]], reach: &[[Option<(f64, usize)>; SIDES]], metre: f64) -> bool {
    let depths = skin
        .iter()
        .zip(reach)
        .flat_map(|(s, r)| s.iter().zip(r))
        .filter_map(|(s, r)| Some(r.as_ref()?.0 - s.as_ref()?));
    let mut depths: Vec<f64> = depths.collect();
    depths.sort_by(f64::total_cmp);
    depths.get(depths.len() / 2).is_some_and(|&middle| middle >= -FLUSH * metre)
}

fn beneath(
    along: &Along,
    frames: &[Frame],
    reach: &[[Option<(f64, usize)>; SIDES]],
    under: &Under,
    (top, apart): (f64, f64),
    metre: f64,
) -> Vec<[Option<f64>; SIDES]> {
    let mut out = vec![[None::<f64>; SIDES]; frames.len()];
    let most = reach.iter().flatten().flatten().map(|r| r.0).fold(0.0, f64::max) + THROUGH * metre;
    for corners in under.surfaces.iter().copied().flatten() {
        let long = (0..3).map(|k| norm(sub(corners[k], corners[(k + 1) % 3]))).fold(0.0, f64::max);
        if along.of(corners[0]).1 > 2.0 * most + long {
            continue;
        }
        read_at(*corners, GRAIN * metre, |at, _| {
            let k = ((along.of(at).0 - top) / apart).floor();
            if k < 0.0 || k >= frames.len() as f64 {
                return;
            }
            let k = k as usize;
            let (side, r) = frames[k].turned(at);
            let Some((over, _)) = reach[k][side] else { return };
            if r <= over + THROUGH * metre && r >= over - DEEP * metre && out[k][side].is_none_or(|held| r > held) {
                out[k][side] = Some(r);
            }
        });
    }
    out
}

fn weighted(mesh: &Mesh, seen: &Seen) -> Vec<(usize, f64)> {
    let mut held: Vec<(usize, f64)> = Vec::new();
    for (v, share) in seen.from {
        for &(slot, weight) in &mesh.weights[v as usize] {
            match held.iter_mut().find(|h| h.0 == slot) {
                Some(h) => h.1 += share * weight,
                None => held.push((slot, share * weight)),
            }
        }
    }
    held.sort_by(|a, b| b.1.total_cmp(&a.1));
    held.truncate(MAX_INFLUENCES);
    let all: f64 = held.iter().map(|h| h.1).sum();
    held.retain(|h| h.1 > MIN_WEIGHT_SHARE * all);
    let all: f64 = held.iter().map(|h| h.1).sum();
    held.iter_mut().for_each(|h| h.1 /= all.max(1e-12));
    held
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_matches_visits_at_rounding_boundaries_and_the_cap() {
        let widened = f64::from(0.002_f32);
        for (edge, metre, expected) in [
            (0., 1., 3),
            (GRAIN.next_down(), 1., 3),
            (GRAIN, 1., 3),
            (GRAIN.next_up(), 1., 6),
            (widened, 1., 6),
            (2., 1000., 3),
            (1., 1., 2145),
        ] {
            let points = [[0.; 3], [edge, 0., 0.], [edge / 2., edge / 2., 0.]];
            let mut visits = 0;
            read_at(points, GRAIN * metre, |_, _| visits += 1);
            assert_eq!(visits, expected);
            let faces = [[0, 1, 2], [2, 1, 0]];
            assert_eq!(garment_samples(&points, &faces, metre, visits * 2), Some(visits * 2));
            assert_eq!(garment_samples(&points, &faces, metre, visits * 2 - 1), None);
            assert_eq!(garment_samples(&points, &faces, metre, usize::MAX), Some(visits * 2));
        }
        assert_eq!(garment_samples(&[], &[], 1., 0), Some(0));
    }
}
