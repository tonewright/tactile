// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::BTreeMap;

use crate::Four;
use contour_math::single::{cross, dot, norm, scale, sub, unit};

use crate::knit::Knit;
use crate::limb::{Limb, P};

/// One triangle of fabric: how each corner's place moves its stretch round the limb and along it, and its area, as it
/// is off the limb.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Patch {
    pub(crate) of: [u32; 3],
    pub(crate) round: [f32; 3],
    pub(crate) along: [f32; 3],
    pub(crate) area: f32,
}

/// Four of a point's patches: the other two corners of each, how its own place and each of those moves the stretch, and
/// the area, nought where there is no patch.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fan {
    pub(crate) others: [[u32; 4]; 2],
    pub(crate) round: [Four; 3],
    pub(crate) along: [Four; 3],
    pub(crate) area: Four,
}

impl Fan {
    fn of(point: u32, meets: &[(u32, u8)], patches: &[Patch]) -> Fan {
        let corner = |lane: usize, k: usize| {
            meets.get(lane).map(|&(patch, corner)| (&patches[patch as usize], (usize::from(corner) + k) % 3))
        };
        let each = |k: usize, by: fn(&Patch) -> [f32; 3]| {
            Four::of(std::array::from_fn(|lane| corner(lane, k).map_or(0.0, |(patch, c)| by(patch)[c])))
        };
        Fan {
            others: [1, 2].map(|k| std::array::from_fn(|lane| corner(lane, k).map_or(point, |(patch, c)| patch.of[c]))),
            round: [0, 1, 2].map(|k| each(k, |patch| patch.round)),
            along: [0, 1, 2].map(|k| each(k, |patch| patch.along)),
            area: each(0, |patch| [patch.area; 3]),
        }
    }
}

/// Fabric as it is made: its patches and how it bends.
#[derive(Clone, Debug)]
pub struct Weave {
    pub(crate) worn: Vec<P>,
    pub(crate) patches: Vec<Patch>,
    /// Each point's patches, four at a time.
    pub(crate) fans: Rows<Fan>,
    /// What each point's bending takes of each other's place, its own first.
    pub(crate) bends: Rows<(u32, f32)>,
    pub(crate) mass: Vec<f32>,
    pub(crate) area: Vec<f32>,
    pub(crate) near: Rows<u32>,
}

/// A list a point.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rows<T> {
    spans: Vec<[u32; 2]>,
    all: Vec<T>,
}

impl<T: Clone> Rows<T> {
    pub(crate) fn of(lists: Vec<Vec<T>>) -> Rows<T> {
        let mut rows = Rows { spans: Vec::with_capacity(lists.len()), all: Vec::new() };
        for list in lists {
            let start = rows.all.len() as u32;
            rows.all.extend(list);
            rows.spans.push([start, rows.all.len() as u32]);
        }
        rows
    }

    pub(crate) fn sort<I: Iterator<Item = (u32, T)>>(&mut self, points: usize, each: impl Fn() -> I)
    where
        T: Default,
    {
        self.spans.clear();
        self.spans.resize(points, [0; 2]);
        each().for_each(|(v, _)| self.spans[v as usize][1] += 1);
        let mut total = 0;
        for span in &mut self.spans {
            let count = span[1];
            *span = [total, total];
            total += count;
        }
        self.all.clear();
        self.all.resize(total as usize, T::default());
        for (v, one) in each() {
            let end = &mut self.spans[v as usize][1];
            self.all[*end as usize] = one;
            *end += 1;
        }
    }

    // Only a crack can change a static row. Reuse its slot where possible.
    pub(crate) fn replace(&mut self, v: usize, data: &[T]) {
        if v == self.spans.len() {
            self.spans.push([0; 2]);
        }
        let [a, b] = self.spans[v];
        if data.len() <= (b - a) as usize {
            self.all[a as usize..a as usize + data.len()].clone_from_slice(data);
            self.spans[v][1] = a + data.len() as u32;
        } else {
            self.spans[v] = [self.all.len() as u32, (self.all.len() + data.len()) as u32];
            self.all.extend_from_slice(data);
        }
    }

    pub(crate) fn at(&self, point: usize) -> &[T] {
        let [a, b] = self.spans[point];
        &self.all[a as usize..b as usize]
    }
}

fn cot(o: [f32; 2], p: [f32; 2], q: [f32; 2]) -> f32 {
    let (u, v) = ([p[0] - o[0], p[1] - o[1]], [q[0] - o[0], q[1] - o[1]]);
    (u[0] * v[0] + u[1] * v[1]) / (u[0] * v[1] - u[1] * v[0]).abs().max(1e-12)
}

impl Weave {
    /// The fabric of `triangles` as it lies at `worn` round `limb`, of `knit`.
    pub fn new(worn: Vec<P>, triangles: &[[u32; 3]], limb: &Limb, knit: &Knit) -> Weave {
        let n = worn.len();
        let (mut patches, mut flat) = (Vec::new(), Vec::new());
        let (mut mass, mut area, mut meets) = (vec![0.0; n], vec![0.0; n], vec![Vec::new(); n]);
        let mut sides: BTreeMap<(u32, u32), Vec<(u32, u8)>> = BTreeMap::new();
        let mut hint = 0;
        for t in triangles {
            let p = t.map(|v| worn[v as usize]);
            let (a, b) = (sub(p[1], p[0]), sub(p[2], p[0]));
            let (Some(normal), over) = (unit(cross(a, b)), limb.over(p[0], hint)) else { continue };
            hint = over.ring;
            let lean = sub(over.way, scale(normal, dot(over.way, normal)));
            let Some(along) = unit(lean).or_else(|| unit(a)) else { continue };
            let round = cross(along, normal);
            let made = |d: P| [dot(d, round) / (1.0 + knit.worn_round), dot(d, along) / (1.0 + knit.worn_along)];
            let (u, v) = (made(a), made(b));
            let det = u[0] * v[1] - v[0] * u[1];
            if det.abs() < 1e-10 {
                continue;
            }
            let (r, s) = ([v[1] / det, -u[1] / det], [-v[0] / det, u[0] / det]);
            let at = patches.len() as u32;
            let whole = 0.5 * norm(cross(a, b));
            patches.push(Patch {
                of: *t,
                round: [-r[0] - r[1], r[0], r[1]],
                along: [-s[0] - s[1], s[0], s[1]],
                area: 0.5 * det.abs(),
            });
            let worn = |d: P| [dot(d, round), dot(d, along)];
            flat.push([[0.0; 2], worn(a), worn(b)]);
            for k in 0..3 {
                let v = t[k] as usize;
                mass[v] += whole * knit.weight / 3.0;
                area[v] += whole / 3.0;
                meets[v].push((at, k as u8));
                let (a, b) = (t[k], t[(k + 1) % 3]);
                sides.entry((a.min(b), a.max(b))).or_default().push((at, k as u8));
            }
        }
        let mut bends: Vec<BTreeMap<u32, f32>> = vec![BTreeMap::new(); n];
        for two in sides.values().filter(|s| s.len() == 2) {
            let (mut of, mut k, mut wide) = ([0u32; 4], [0.0f32; 4], 0.0);
            for (side, &(patch, corner)) in two.iter().enumerate() {
                let (patch, flat, c) = (&patches[patch as usize], &flat[patch as usize], usize::from(corner));
                let (mut i, mut j, o) = (c, (c + 1) % 3, (c + 2) % 3);
                if patch.of[i] > patch.of[j] {
                    (i, j) = (j, i);
                }
                (of[0], of[1], of[2 + side]) = (patch.of[i], patch.of[j], patch.of[o]);
                let (at_i, at_j) = (cot(flat[i], flat[j], flat[o]), cot(flat[j], flat[i], flat[o]));
                k[0] += at_j;
                k[1] += at_i;
                k[2 + side] -= at_i + at_j;
                let [_, b, c] = flat;
                wide += 0.5 * (b[0] * c[1] - b[1] * c[0]).abs();
            }
            // Skip sliver triangles whose cotangent weights would dominate bending.
            if of[2] == of[3] || k.iter().any(|k| k.abs() > 40.0) {
                continue;
            }
            for i in 0..4 {
                for j in 0..4 {
                    *bends[of[i] as usize].entry(of[j]).or_default() += 3.0 * knit.bend / wide * k[i] * k[j];
                }
            }
        }
        let near: Vec<Vec<u32>> = meets
            .iter()
            .enumerate()
            .map(|(v, meets)| {
                let mut near: Vec<u32> =
                    meets.iter().flat_map(|&(p, _)| patches[p as usize].of).filter(|&o| o as usize != v).collect();
                near.sort_unstable();
                near.dedup();
                near
            })
            .collect();
        let rows = |(v, row): (usize, BTreeMap<u32, f32>)| {
            let own = (v as u32, row.get(&(v as u32)).copied().unwrap_or_default());
            std::iter::once(own).chain(row.into_iter().filter(|(o, _)| *o as usize != v)).collect::<Vec<_>>()
        };
        let fans = meets
            .iter()
            .enumerate()
            .map(|(v, meets)| meets.chunks(4).map(|some| Fan::of(v as u32, some, &patches)).collect());
        let fans = Rows::of(fans.collect());
        Weave {
            worn,
            patches,
            fans,
            bends: Rows::of(bends.into_iter().enumerate().map(rows).collect()),
            mass,
            area,
            near: Rows::of(near),
        }
    }
}
