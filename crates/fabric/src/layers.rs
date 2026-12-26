// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::Four;
use contour_math::single::{cross, dot, norm, scale, sub};

use crate::limb::P;
use crate::weave::{Rows, Weave};

// Long across and short along, as a row of cells lies together in memory.
const CELL: P = [0.01, 0.01, 0.003];
// How far past a patch's edge a point is still kept by it, as a share of the patch, so that its face is known once it
// is over the patch.
const PAST: f32 = 0.15;

/// A point near a patch it is no corner of, and which face of the patch it lies over.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Near {
    pub(crate) point: u32,
    pub(crate) patch: u32,
    pub(crate) face: f32,
    /// Toward the point from the patch, and the patch's corners' shares of the place under it, as the step began.
    pub(crate) normal: P,
    pub(crate) share: [f32; 3],
    /// How the point stood off that place as the step began.
    pub(crate) was: P,
    /// How far the two have sheared since they last slid.
    pub(crate) shear: P,
    /// Whether the two may meet in the step: the point over the patch itself, rather than just past its edge, and near.
    pub(crate) on: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Touch {
    pub(crate) of: [u32; 4],
    pub(crate) share: [f32; 3],
    pub(crate) normal: P,
    pub(crate) was: P,
    pub(crate) shear: P,
    pub(crate) wide: f32,
    pub(crate) by: f32,
}

/// The layers of fabric lying by one another, found anew each step and each kept to the face it was first seen over, so
/// that a point carried through a layer in one step is put back.
#[derive(Clone, Debug, Default)]
pub(crate) struct Layers {
    pub(crate) pairs: Vec<Near>,
    first: Vec<u32>,
    /// Each point's pairs, and which corner of the pair's patch it is, three where it is the pair's own point.
    of: Rows<Touch>,
    room: Room,
}

/// What a search lays out its points and pairs in, kept from one to the next.
#[derive(Clone, Debug, Default)]
struct Room {
    cells: Vec<u32>,
    first: Vec<u32>,
    next: Vec<u32>,
    held: Laid,
    spans: Vec<(usize, usize)>,
    found: Vec<Near>,
}

#[derive(Clone, Debug, Default)]
struct Laid {
    point: Vec<u32>,
    axis: [Vec<f32>; 3],
    awake_prefix: Vec<u32>,
}

impl Laid {
    fn sized(&mut self, len: usize) {
        self.point.resize(len, 0);
        self.axis.iter_mut().for_each(|axis| axis.resize(len + 3, 0.0));
        self.awake_prefix.resize(len + 1, 0);
    }

    fn put(&mut self, at: usize, point: u32, x: P, awake: bool) {
        self.point[at] = point;
        (0..3).for_each(|a| self.axis[a][at] = x[a]);
        self.awake_prefix[at + 1] = u32::from(awake);
    }

    fn four(&self, a: usize, at: usize) -> Four {
        Four::of(self.axis[a][at..at + 4].try_into().unwrap())
    }
}

/// Where each of `lists` lists starts, in `first` and again in `next`, given the list each entry goes in.
fn counted<I: Iterator<Item = u32>>(lists: usize, first: &mut Vec<u32>, next: &mut Vec<u32>, each: impl Fn() -> I) {
    first.clear();
    first.resize(lists + 1, 0);
    each().for_each(|list| first[list as usize + 1] += 1);
    for k in 0..lists {
        first[k + 1] += first[k];
    }
    next.clone_from(first);
}

/// A patch's plane as a step begins, and how a place on it shares out between its corners.
#[derive(Clone, Copy, Debug, Default)]
struct Plane {
    from: P,
    normal: P,
    by: [P; 2],
}

impl Plane {
    fn of(t: [P; 3]) -> Plane {
        let (a, b) = (sub(t[1], t[0]), sub(t[2], t[0]));
        let n = cross(a, b);
        let long = norm(n).max(1e-12);
        let normal = scale(n, 1.0 / long);
        Plane { from: t[0], normal, by: [scale(cross(b, normal), 1.0 / long), scale(cross(normal, a), 1.0 / long)] }
    }
}

fn grid(low: P, high: P) -> (P, [usize; 3]) {
    let mut width = CELL;
    loop {
        let wide = std::array::from_fn(|a| (((high[a] - low[a]) / width[a]) as usize).saturating_add(1));
        if wide.iter().copied().fold(1usize, usize::saturating_mul) < 1 << 21 {
            return (width, wide);
        }
        let axis = (0..3).max_by_key(|&a| wide[a]).unwrap();
        width[axis] *= 2.;
    }
}

#[test]
fn large_bounds_coarsen_the_grid_instead_of_overflowing_indices() {
    let (width, wide) = grid([0.; 3], [10., 10., 24.]);
    assert!(wide.iter().product::<usize>() < 1 << 21);
    assert!(width.into_iter().zip(CELL).all(|(a, b)| a >= b));
}

impl Layers {
    pub(crate) fn at(&self, point: usize) -> &[Touch] {
        match self.pairs.is_empty() {
            true => &[],
            false => self.of.at(point),
        }
    }

    pub(crate) fn forget(&mut self) {
        self.pairs.clear();
        self.first.clear();
    }

    /// The layers within `reach` of one another at `x`, of the points and patches `awake` says may move.
    pub(crate) fn find(&mut self, weave: &Weave, x: &[P], (reach, meets): (f32, f32), awake: &[bool]) {
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        for p in x.iter().zip(awake).filter(|(_, awake)| **awake).map(|(p, _)| p) {
            for a in 0..3 {
                low[a] = low[a].min(p[a] - 2.0 * reach);
                high[a] = high[a].max(p[a] + 2.0 * reach);
            }
        }
        if low[0] > high[0] {
            self.forget();
            return;
        }
        // The two dense u32 tables share a 16 MiB budget. Coarsening only increases
        // candidates. The same point/triangle distance test still decides each contact.
        let (width, wide) = grid(low, high);
        let cell = |p: P| -> [usize; 3] {
            // Conversion to usize already saturates negative offsets at zero.
            std::array::from_fn(|a| (((p[a] - low[a]) / width[a]) as usize).min(wide[a] - 1))
        };
        let Room { cells, first, next, held, spans, found } = &mut self.room;
        cells.clear();
        cells.extend(x.iter().map(|p| match (0..3).all(|a| p[a] >= low[a] && p[a] <= high[a]) {
            true => {
                let [i, j, k] = cell(*p);
                ((i * wide[1] + j) * wide[2] + k) as u32
            }
            false => u32::MAX,
        }));
        counted(wide.iter().product(), first, next, || cells.iter().copied().filter(|c| *c != u32::MAX));
        held.sized(first[first.len() - 1] as usize);
        for (v, c) in cells.iter().enumerate().filter(|(_, c)| **c != u32::MAX) {
            let at = &mut next[*c as usize];
            held.put(*at as usize, v as u32, x[v], awake[v]);
            *at += 1;
        }

        // The candidates of one grid span are contiguous. Sleeping
        // triangles can skip every span containing only sleeping points.
        let mut sum = 0;
        for value in &mut held.awake_prefix[1..] {
            sum += *value;
            *value = sum;
        }
        found.clear();
        let corners = |patch: u32| weave.patches[patch as usize].of.map(|v| x[v as usize]);
        for (t, patch) in weave.patches.iter().enumerate() {
            let (p, of) = (patch.of.map(|v| x[v as usize]), patch.of);
            let centre: P = std::array::from_fn(|a| (p[0][a] + p[1][a] + p[2][a]) / 3.0);
            let grown =
                p.map(|c| std::array::from_fn::<f32, 3, _>(|a| centre[a] + (1.0 + 3.0 * PAST) * (c[a] - centre[a])));
            // The solver supplies finite positions. Comparisons avoid a
            // libm min/max call per axis and corner on WebAssembly.
            let min = |x: f32, y: f32| if x < y { x } else { y };
            let max = |x: f32, y: f32| if x > y { x } else { y };
            let least: P = std::array::from_fn(|a| min(min(grown[0][a], grown[1][a]), grown[2][a]) - reach);
            let most: P = std::array::from_fn(|a| max(max(grown[0][a], grown[1][a]), grown[2][a]) + reach);
            if (0..3).any(|a| most[a] < low[a] || least[a] > high[a]) {
                continue;
            }
            let moves = of.iter().any(|&o| awake[o as usize]);
            let (least, most) = (cell(least), cell(most));
            let (all, first) = (&*held, &first[..]);
            spans.clear();
            for i in least[0]..=most[0] {
                for j in least[1]..=most[1] {
                    let row = (i * wide[1] + j) * wide[2];
                    let (a, b) = (first[row + least[2]] as usize, first[row + most[2] + 1] as usize);
                    if a < b && (moves || all.awake_prefix[b] != all.awake_prefix[a]) {
                        spans.push((a, b));
                    }
                }
            }
            if spans.is_empty() {
                continue;
            }
            let plane = Plane::of(p);
            let beside = |v: u32| of.contains(&v) || of.iter().any(|&o| weave.near.at(o as usize).contains(&v));
            let along = |way: P, off: &[Four; 3]| {
                off[0] * Four::all(way[0]) + off[1] * Four::all(way[1]) + off[2] * Four::all(way[2])
            };
            let (near, least) = (Four::all(reach), Four::all(-PAST));
            for &(a, b) in spans.iter() {
                for four in (a..b).step_by(4) {
                    let off: [Four; 3] = std::array::from_fn(|k| all.four(k, four) - Four::all(plane.from[k]));
                    let (high, one, two) =
                        (along(plane.normal, &off), along(plane.by[0], &off), along(plane.by[1], &off));
                    let mut kept = high.below(near)
                        & (Four::ZERO - high).below(near)
                        & least.below(Four::all(1.0) - one - two)
                        & least.below(one)
                        & least.below(two);
                    kept &= (1 << (b - four).min(4)) - 1;
                    while kept != 0 {
                        let lane = kept.trailing_zeros() as usize;
                        kept &= kept - 1;
                        let (v, at) = (all.point[four + lane], std::array::from_fn(|k| all.axis[k][four + lane]));
                        if (!moves && !awake[v as usize]) || beside(v) {
                            continue;
                        }
                        let off = sub(at, plane.from);
                        let (high, one, two) = (dot(off, plane.normal), dot(off, plane.by[0]), dot(off, plane.by[1]));
                        let (share, normal) = ([1.0 - one - two, one, two], plane.normal);
                        let t = t as u32;
                        let before = self
                            .first
                            .get(v as usize..v as usize + 2)
                            .map_or(&[][..], |f| &self.pairs[f[0] as usize..f[1] as usize]);
                        let seen = before.iter().find(|n| n.patch == t).or_else(|| {
                            before.iter().find(|n| {
                                let other = weave.patches[n.patch as usize].of;
                                other.iter().any(|v| of.contains(v))
                                    && dot(Plane::of(corners(n.patch)).normal, normal) > 0.0
                            })
                        });
                        let (face, shear) =
                            seen.map_or((if high >= 0.0 { 1.0 } else { -1.0 }, [0.0; 3]), |n| (n.face, n.shear));
                        let shear = sub(shear, scale(normal, dot(shear, normal)));
                        let on = share.iter().all(|s| *s >= -0.02) && high * face < meets;
                        found.push(Near {
                            point: v,
                            patch: t,
                            face,
                            normal: scale(normal, face),
                            share,
                            was: scale(normal, high),
                            shear,
                            on,
                        });
                    }
                }
            }
        }

        if found.is_empty() {
            self.forget();
            return;
        }
        counted(x.len(), &mut self.first, next, || found.iter().map(|pair| pair.point));
        self.pairs.clear();
        self.pairs.extend_from_slice(found);
        for pair in found.iter() {
            let at = &mut next[pair.point as usize];
            self.pairs[*at as usize] = *pair;
            *at += 1;
        }
        self.listed(weave, x.len());
    }

    fn listed(&mut self, weave: &Weave, points: usize) {
        let each = || {
            self.pairs.iter().filter(|pair| pair.on).flat_map(|pair| {
                let [a, b, c] = weave.patches[pair.patch as usize].of;
                let touch = |by: f32| Touch {
                    of: [a, b, c, pair.point],
                    share: pair.share,
                    normal: pair.normal,
                    was: pair.was,
                    shear: pair.shear,
                    wide: weave.area[pair.point as usize],
                    by,
                };
                [
                    (pair.point, touch(1.0)),
                    (a, touch(-pair.share[0])),
                    (b, touch(-pair.share[1])),
                    (c, touch(-pair.share[2])),
                ]
            })
        };
        self.of.sort(points, each);
    }
}
