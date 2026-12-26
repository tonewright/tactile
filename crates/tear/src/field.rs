// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use rayon::prelude::*;

use crate::cloth::{add, cross, dot, length, scale, sub, unit, Cloth, V3};
use crate::look::Break;
use crate::trace::Line;
use crate::{Texel, REACH, UNTOUCHED};

const TEXEL_MM: f32 = 1.25;
const FEWEST: u32 = 256;
const MOST: u32 = 1024;
const INSIDE: f32 = -1e-4;
const PADDED: usize = 2;
const FACING: f32 = 0.15;
const PAST: f32 = 6.0;
const EMPTY: u32 = 0;
const COVERED: u32 = u32::MAX;
const PENDING: u32 = u32::MAX - 1;
const CHUNK: u32 = 256;
const ROWS: usize = 32;

pub(crate) struct Feature {
    pub line: Line,
    pub shape: Break,
    pub part: u32,
}

impl Feature {
    fn reach(&self) -> Reach {
        let margin = self.shape.reach();
        let boxed = |points: &[V3]| {
            let lo = points.iter().fold([f32::MAX; 3], |a, p| [a[0].min(p[0]), a[1].min(p[1]), a[2].min(p[2])]);
            let hi = points.iter().fold([f32::MIN; 3], |a, p| [a[0].max(p[0]), a[1].max(p[1]), a[2].max(p[2])]);
            (sub(lo, [margin; 3]), add(hi, [margin; 3]))
        };
        Reach { bounds: boxed(&self.line.points), segments: self.line.points.windows(2).map(boxed).collect() }
    }

    fn at(&self, p: V3, normal: V3, near: &[u32], segments: &[(V3, V3)]) -> Option<Texel> {
        let (lateral, along, side) = nearest_on(&self.line, p, normal, near, segments)?;
        let across = length(lateral).copysign(dot(lateral, side));
        let left = self.shape.at(across, along);
        (left.outside < REACH || left.open > 0.0).then_some(left)
    }
}

struct Reach {
    bounds: (V3, V3),
    segments: Vec<(V3, V3)>,
}

fn within(p: V3, (lo, hi): (V3, V3)) -> bool {
    (0..3).all(|k| p[k] >= lo[k] && p[k] <= hi[k])
}

fn overlaps((lo, hi): (V3, V3), (flo, fhi): (V3, V3)) -> bool {
    (0..3).all(|k| lo[k] <= fhi[k] && hi[k] >= flo[k])
}

fn nearest_on(line: &Line, p: V3, normal: V3, near: &[u32], segments: &[(V3, V3)]) -> Option<(V3, f32, V3)> {
    let mut best: Option<(f32, usize, f32)> = None;
    for &i in near {
        let i = i as usize;
        if !within(p, segments[i]) {
            continue;
        }
        let ab = sub(line.points[i + 1], line.points[i]);
        let long = dot(ab, ab);
        if long <= 1e-12 {
            continue;
        }
        let t = (dot(sub(p, line.points[i]), ab) / long).clamp(0.0, 1.0);
        let off = sub(p, add(line.points[i], scale(ab, t)));
        let away = dot(off, off);
        if best.is_none_or(|(b, ..)| away < b) {
            best = Some((away, i, t));
        }
    }
    let (_, i, t) = best?;
    if dot(normal, line.normals[i]) <= FACING {
        return None;
    }
    let ab = sub(line.points[i + 1], line.points[i]);
    let ahead = unit(ab)?;
    let off = sub(p, add(line.points[i], scale(ab, t)));
    let past = dot(off, ahead);
    if past.abs() > PAST {
        return None;
    }
    let along = line.alongs[i] + t * (line.alongs[i + 1] - line.alongs[i]) + past;
    Some((sub(off, scale(ahead, past)), along, unit(cross(ahead, normal))?))
}

pub(crate) fn side_for(clothes: &[Cloth]) -> (u32, f32) {
    let (mut space, mut flat) = (0.0f64, 0.0f64);
    for cloth in clothes {
        for t in 0..cloth.triangles.len() as u32 {
            space += f64::from(cloth.area(t));
            flat += f64::from(cloth.uv_area(t));
        }
    }
    let per_uv = if flat > 0.0 { (space / flat).sqrt() as f32 } else { 0.0 };
    let side = ((per_uv / TEXEL_MM).clamp(1.0, MOST as f32) as u32).next_power_of_two().clamp(FEWEST, MOST);
    (side, per_uv / side as f32)
}

pub(crate) struct Texels {
    pub side: u32,
    slot: Vec<u32>,
    held: Vec<(u32, Texel)>,
    covered: Vec<u32>,
}

struct Near {
    feature: usize,
    segments: Vec<u32>,
}

enum Mark {
    Covered(u32),
    Reached(u32, Texel),
}

impl Texels {
    pub(crate) fn new(side: u32) -> Texels {
        Texels { side, slot: vec![EMPTY; (side * side) as usize], held: Vec::new(), covered: Vec::new() }
    }

    pub(crate) fn draw(&mut self, cloth: &Cloth, parts: &[u32], features: &[Feature]) {
        let reaches: Vec<Reach> = features.iter().map(Feature::reach).collect();
        let count = cloth.triangles.len() as u32;
        let marked: Vec<Vec<Mark>> =
            (0..count.div_ceil(CHUNK))
                .into_par_iter()
                .map(|chunk| {
                    let (mut marks, mut near) = (Vec::new(), Vec::new());
                    for t in chunk * CHUNK..((chunk + 1) * CHUNK).min(count) {
                        let corners = cloth.corners(t);
                        let lo =
                            corners.iter().fold([f32::MAX; 3], |a, p| [a[0].min(p[0]), a[1].min(p[1]), a[2].min(p[2])]);
                        let hi =
                            corners.iter().fold([f32::MIN; 3], |a, p| [a[0].max(p[0]), a[1].max(p[1]), a[2].max(p[2])]);
                        near.clear();
                        for (feature, reach) in reaches.iter().enumerate().filter(|(f, reach)| {
                            features[*f].part == parts[t as usize] && overlaps((lo, hi), reach.bounds)
                        }) {
                            let segments: Vec<u32> = reach
                                .segments
                                .iter()
                                .enumerate()
                                .filter(|(_, b)| overlaps((lo, hi), **b))
                                .map(|(i, _)| i as u32)
                                .collect();
                            if !segments.is_empty() {
                                near.push(Near { feature, segments });
                            }
                        }
                        if !near.is_empty() {
                            triangle(cloth, t, self.side, (features, &reaches, &near), &mut marks);
                        }
                    }
                    marks
                })
                .collect();
        for mark in marked.into_iter().flatten() {
            match mark {
                Mark::Covered(at) if self.slot[at as usize] == EMPTY => {
                    self.slot[at as usize] = COVERED;
                    self.covered.push(at);
                }
                Mark::Covered(_) => {}
                Mark::Reached(at, reached) => self.reached(at, reached),
            }
        }
    }

    fn reached(&mut self, at: u32, left: Texel) {
        match self.slot[at as usize] {
            EMPTY | COVERED => {
                self.held.push((at, left));
                self.slot[at as usize] = self.held.len() as u32;
            }
            i => {
                let held = &mut self.held[i as usize - 1].1;
                let outside = held.outside.min(left.outside);
                *held = Texel { outside, ..if left.open > held.open { left } else { *held } };
            }
        }
    }

    pub(crate) fn levels(mut self) -> (Vec<u8>, Vec<u32>) {
        let side = self.side as usize;
        let total: usize = std::iter::successors(Some(side), |&s| (s > 1).then_some(s / 2)).map(|s| s * s).sum();
        let mut bytes = UNTOUCHED.repeat(total);
        let (texels, _) = bytes.as_chunks_mut::<4>();
        let boxed = self.paint::<false>(texels);
        levels(bytes, self.side, boxed)
    }

    // Only the current batch occupies the slot table. Reuse its allocation on the next break.
    pub(crate) fn paint<const REUSE: bool>(&mut self, texels: &mut [[u8; 4]]) -> ([usize; 2], [usize; 2]) {
        let side = self.side as usize;
        let mut boxed = ([side; 2], [0; 2]);
        let grow = |(lo, hi): &mut ([usize; 2], [usize; 2]), at: usize| {
            let (x, y) = (at % side, at / side);
            (*lo, *hi) = ([lo[0].min(x), lo[1].min(y)], [hi[0].max(x + 1), hi[1].max(y + 1)]);
        };
        let mut write = |at: usize, old: &mut [u8; 4], fresh: [u8; 4]| {
            let mut merged = fresh;
            if REUSE {
                if *old != UNTOUCHED && old[2] >= fresh[2] {
                    merged = *old;
                }
                merged[0] = old[0].max(fresh[0]);
                if *old == merged {
                    return;
                }
            }
            *old = merged;
            grow(&mut boxed, at);
        };
        for &(at, r) in &self.held {
            write(at as usize, &mut texels[at as usize], r.bytes());
        }
        let mut frontier: Vec<usize> =
            self.held.iter().map(|&(at, _)| at as usize).chain(self.covered.iter().map(|&at| at as usize)).collect();
        for _ in 0..PADDED {
            frontier = padded(texels, side, &frontier, &mut self.slot, &mut write);
            if REUSE {
                self.covered.extend(frontier.iter().map(|&at| at as u32));
            }
        }
        if REUSE {
            for (i, _) in self.held.drain(..) {
                self.slot[i as usize] = EMPTY;
            }
            for i in self.covered.drain(..) {
                self.slot[i as usize] = EMPTY;
            }
        }
        boxed
    }
}

fn triangle(
    cloth: &Cloth,
    t: u32,
    sides: u32,
    (features, reaches, near): (&[Feature], &[Reach], &[Near]),
    marks: &mut Vec<Mark>,
) {
    let side = sides as f32;
    let uv = cloth.uvs[t as usize];
    let shift = [((uv[0][0] + uv[1][0] + uv[2][0]) / 3.0).floor(), ((uv[0][1] + uv[1][1] + uv[2][1]) / 3.0).floor()];
    let at = uv.map(|c| [(c[0] - shift[0]) * side, (c[1] - shift[1]) * side]);
    let corners = cloth.corners(t);
    let normal = cloth.normals[t as usize];
    let area = (at[1][0] - at[0][0]) * (at[2][1] - at[0][1]) - (at[2][0] - at[0][0]) * (at[1][1] - at[0][1]);
    if area.abs() < 1e-12 {
        return;
    }
    let x0 = at.iter().map(|c| c[0]).fold(f32::MAX, f32::min).floor().max(0.0) as u32;
    let x1 = (at.iter().map(|c| c[0]).fold(f32::MIN, f32::max).ceil().min(side) as u32).min(sides);
    let y0 = at.iter().map(|c| c[1]).fold(f32::MAX, f32::min).floor().max(0.0) as u32;
    let y1 = (at.iter().map(|c| c[1]).fold(f32::MIN, f32::max).ceil().min(side) as u32).min(sides);
    for y in y0..y1 {
        for x in x0..x1 {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let w1 = ((px - at[0][0]) * (at[2][1] - at[0][1]) - (at[2][0] - at[0][0]) * (py - at[0][1])) / area;
            let w2 = ((at[1][0] - at[0][0]) * (py - at[0][1]) - (px - at[0][0]) * (at[1][1] - at[0][1])) / area;
            let w0 = 1.0 - w1 - w2;
            if w0 < INSIDE || w1 < INSIDE || w2 < INSIDE {
                continue;
            }
            let p = add(scale(corners[0], w0), add(scale(corners[1], w1), scale(corners[2], w2)));
            if !near.iter().any(|one| within(p, reaches[one.feature].bounds)) {
                continue;
            }
            let texel = y * sides + x;
            marks.push(Mark::Covered(texel));
            for one in near {
                let reach = &reaches[one.feature];
                if !within(p, reach.bounds) {
                    continue;
                }
                if let Some(left) = features[one.feature].at(p, normal, &one.segments, &reach.segments) {
                    marks.push(Mark::Reached(texel, left));
                }
            }
        }
    }
}

fn around(at: usize, side: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (at % side, at / side);
    [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)]
        .into_iter()
        .filter(move |&(x, y)| x < side && y < side)
        .map(move |(x, y)| y * side + x)
}

fn padded(
    texels: &mut [[u8; 4]],
    side: usize,
    frontier: &[usize],
    slot: &mut [u32],
    write: &mut impl FnMut(usize, &mut [u8; 4], [u8; 4]),
) -> Vec<usize> {
    let mut open = Vec::new();
    for n in frontier.iter().flat_map(|&at| around(at, side)) {
        if slot[n] == EMPTY {
            slot[n] = PENDING;
            open.push(n);
        }
    }
    let grown: Vec<[u8; 4]> = open
        .iter()
        .map(|&at| {
            around(at, side)
                .filter(|&n| slot[n] != EMPTY && slot[n] != PENDING)
                .map(|n| texels[n])
                .max_by_key(|t| (t[0], t[2]))
                .unwrap_or(UNTOUCHED)
        })
        .collect();
    for (&at, t) in open.iter().zip(grown) {
        write(at, &mut texels[at], t);
        slot[at] = COVERED;
    }
    open
}

fn levels(mut bytes: Vec<u8>, side: u32, (mut lo, mut hi): ([usize; 2], [usize; 2])) -> (Vec<u8>, Vec<u32>) {
    let mut sides = vec![side];
    let (mut from, mut at) = (0usize, side as usize);
    while at > 1 {
        let half = at / 2;
        (lo, hi) = ([lo[0] / 2, lo[1] / 2], [hi[0].div_ceil(2).min(half), hi[1].div_ceil(2).min(half)]);
        let to = from + at * at * 4;
        let (above, level) = bytes.split_at_mut(to);
        let (above, _) = above[from..].as_chunks::<4>();
        let (level, _) = level[..half * half * 4].as_chunks_mut::<4>();
        level
            .par_chunks_mut(half)
            .enumerate()
            .skip(lo[1])
            .take(hi[1].saturating_sub(lo[1]))
            .with_min_len(ROWS)
            .for_each(|(y, row)| {
                for x in lo[0]..hi[0] {
                    let [a, b, c, d] = [
                        above[2 * y * at + 2 * x],
                        above[2 * y * at + 2 * x + 1],
                        above[(2 * y + 1) * at + 2 * x],
                        above[(2 * y + 1) * at + 2 * x + 1],
                    ];
                    row[x] = std::array::from_fn(|k| {
                        ((u32::from(a[k]) + u32::from(b[k]) + u32::from(c[k]) + u32::from(d[k]) + 2) / 4) as u8
                    });
                }
            });
        from = to;
        sides.push(half as u32);
        at = half;
    }
    (bytes, sides)
}
