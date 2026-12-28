// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! Local rupture on a staggered tube. The vertex numbers of the original fit
//! are permanent material addresses. Copies live after the original points.

use crate::{
    limb::P,
    solver::Cloth,
    tube::Ride,
    weave::{Patch, Rows, Weave},
    Knit, Limb,
};
use contour_math::single::{add, norm, scale, sub};

const MAX_SPLITS: usize = 64;
const PER_HOLD: usize = 10;
const TIP_ONSET: f32 = 0.42;
const BETWEEN_BREAKS: f32 = 0.045;
const MAX_CANDIDATES: usize = 96;
const MAX_DAMAGE_STEP_S: f32 = 1. / 30.;
const MAX_EXCESS_RATIO: f32 = 4.;
const RECOVERY_PER_SEC: f32 = 18.;

/// Effective tensile energy densities (J/m²) above the fitted preload at
/// which damage starts accumulating. Positive finite values only.
#[derive(Clone, Copy, Debug)]
pub struct Fracture {
    pub round: f32,
    pub along: f32,
    /// Seconds to failure at twice the onset energy.
    pub delay: f32,
}

impl Default for Fracture {
    fn default() -> Self {
        Self { round: 42., along: 40., delay: 0.10 }
    }
}

/// Path of the split in the original knit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Wale,
    Course,
}

/// One separated material point. Each bank names indices into the input
/// vertex array whose interpolation now follows that side of the opening.
/// A host can drop faces bridging the two banks or retessellate the rim.
#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    pub point: u32,
    pub rest: P,
    pub direction: Direction,
    pub banks: [Vec<u32>; 2],
}

#[derive(Clone, Debug)]
struct Site {
    v: usize,
    damage: [f32; 2],
}

#[derive(Clone, Debug)]
pub(crate) struct History {
    limits: Fracture,
    n: usize,
    base: usize,
    cut: Vec<Option<Direction>>,
    incident: Rows<u32>,
    attached: Rows<u32>,
    pub(crate) splits: Vec<Split>,
    sites: Vec<Site>,
    start: usize,
    centre: usize,
    cooldown: f32,
}

// Integral of the solver's linear + cubic tension curve, relative to
// the tangent at fitted strain. A compressed direction contributes nothing.
fn tensile(p: &Patch, at: &[P], k: &Knit) -> [f32; 2] {
    let [a, b, c] = p.of.map(|i| at[i as usize]);
    let (b, c) = (sub(b, a), sub(c, a));
    let work = |by: [f32; 3], worn: f32, young: f32| {
        let e = (norm(add(scale(b, by[1]), scale(c, by[2]))) - 1. - worn).max(0.);
        e * e * (0.5 * young + k.stiffens * (1.5 * worn * worn + worn * e + 0.25 * e * e))
    };
    [work(p.round, k.worn_round, k.round), work(p.along, k.worn_along, k.along)]
}

impl History {
    pub(crate) fn new(w: &Weave, rides: &[Ride], n: usize, limits: Fracture) -> Option<Self> {
        let base = w.worn.len();
        if n < 6 || ![limits.round, limits.along, limits.delay].into_iter().all(|x| x.is_finite() && x > 0.) {
            return None;
        }
        let mut incident = Rows::default();
        incident.sort(base, || w.patches.iter().enumerate().flat_map(|(i, p)| p.of.map(|v| (v, i as u32))));
        let mut attached = Rows::default();
        attached.sort(base, || {
            rides.iter().enumerate().filter(|(_, r)| r.under == 0).flat_map(|(i, r)| r.of.map(|v| (v, i as u32)))
        });
        Some(Self {
            limits,
            n,
            base,
            cut: vec![None; base],
            incident,
            attached,
            splits: Vec::new(),
            sites: Vec::new(),
            start: 0,
            centre: 0,
            cooldown: 0.,
        })
    }

    fn original(&self, i: usize) -> usize {
        if i < self.base {
            i
        } else {
            self.splits[i - self.base].point as usize
        }
    }

    pub(crate) fn opening(&self, at: &[P], index: usize) -> Option<f32> {
        Some(norm(sub(at[self.splits.get(index)?.point as usize], at[self.base + index])))
    }

    pub(crate) fn repair(&mut self, w: &mut Weave, rides: &mut [Ride], limb: &Limb, k: &Knit) {
        self.release();
        if self.splits.is_empty() {
            return;
        }
        let restore = |v: u32| self.original(v as usize) as u32;
        for r in rides {
            r.of = r.of.map(restore);
        }
        let triangles: Vec<_> = w.patches.iter().map(|p| p.of.map(restore)).collect();
        *w = Weave::new(w.worn[..self.base].to_vec(), &triangles, limb, k);
        self.splits.clear();
        self.cut.fill(None);
    }

    pub(crate) fn release(&mut self) {
        self.sites.clear();
    }

    pub(crate) fn begin(&mut self, w: &Weave, c: &Cloth, r: &Ride, local: bool) {
        self.release();
        if !local || r.under != 0 || self.splits.len() >= MAX_SPLITS {
            return;
        }
        self.start = self.splits.len();
        self.cooldown = 0.;
        let j = (0..3).max_by(|&a, &b| r.share[a].total_cmp(&r.share[b])).unwrap();
        self.centre = self.original(r.of[j] as usize);
        // Only the grip and its immediate neighborhood can nucleate a crack.
        let mut points = Vec::new();
        for v in c.held_points() {
            points.extend(w.near.at(v).iter().map(|&o| self.original(o as usize)));
            points.push(self.original(v));
        }
        points.sort_unstable();
        points.dedup();
        // The usual patch has a few dozen candidates. Bound even an
        // unusually broad virtual hand by distance from the picked point.
        if points.len() > MAX_CANDIDATES {
            let d = |&v: &usize| norm(sub(w.worn[v], w.worn[self.centre]));
            points.select_nth_unstable_by(MAX_CANDIDATES, |a, b| d(a).total_cmp(&d(b)).then(a.cmp(b)));
            points.truncate(MAX_CANDIDATES);
            points.sort_unstable();
        }
        for v in points {
            self.add_site(v);
        }
    }

    fn add_site(&mut self, v: usize) {
        if self.incident.at(v).len() == 6 && self.cut[v].is_none() && !self.sites.iter().any(|s| s.v == v) {
            self.sites.push(Site { v, damage: [0.; 2] });
        }
    }

    fn offset(&self, v: usize, o: usize, d: Direction) -> i32 {
        match d {
            Direction::Course => (o / self.n) as i32 - (v / self.n) as i32,
            Direction::Wale => ((o % self.n + self.n + self.n / 2 - v % self.n) % self.n) as i32 - (self.n / 2) as i32,
        }
    }

    fn tips(&self, v: usize, d: Direction) -> [usize; 2] {
        let col = v % self.n;
        match d {
            Direction::Wale => [v - self.n, v + self.n],
            Direction::Course => [v - col + (col + self.n - 1) % self.n, v - col + (col + 1) % self.n],
        }
    }

    // Nucleate under the fingertip. After failure only a loaded crack
    // tip can advance. Lost support at the tip lowers its effective onset.
    fn failure(&mut self, w: &Weave, at: &[P], k: &Knit, seconds: f32) -> Option<(usize, Direction)> {
        if self.sites.is_empty() {
            return None;
        }
        self.cooldown -= seconds;
        if self.cooldown > 0. {
            return None;
        }
        let mut best = None;
        let mut peak = 1.;
        let dt = seconds.min(MAX_DAMAGE_STEP_S);
        for site in &mut self.sites {
            let v = site.v;
            let mut tip = None;
            let mut adjacent = false;
            for &o in w.near.at(v) {
                let o = o as usize;
                let p = if o < self.base { o } else { self.splits[o - self.base].point as usize };
                if let Some(direction) = self.cut[p] {
                    adjacent = true;
                    let follows = match direction {
                        Direction::Wale => v % self.n == p % self.n,
                        Direction::Course => v / self.n == p / self.n,
                    };
                    if follows {
                        tip = Some(direction);
                    }
                }
            }
            if (adjacent || self.splits.len() > self.start) && tip.is_none() {
                continue;
            }
            let mut work = [0f32; 2];
            for &p in self.incident.at(v) {
                let energy = tensile(&w.patches[p as usize], at, k);
                for i in 0..2 {
                    work[i] = work[i].max(energy[i]);
                }
            }
            for (i, d) in [Direction::Wale, Direction::Course].into_iter().enumerate() {
                if tip.is_some_and(|t| t != d) {
                    continue;
                }
                let onset = [self.limits.round, self.limits.along][i] * if tip.is_some() { TIP_ONSET } else { 1. };
                let ratio = work[i] / onset;
                if ratio > 1. && ratio.is_finite() {
                    site.damage[i] += (ratio - 1.).min(MAX_EXCESS_RATIO) * dt / self.limits.delay;
                    if site.damage[i] >= peak {
                        peak = site.damage[i];
                        best = Some((v, d));
                    }
                } else {
                    site.damage[i] *= (-dt * RECOVERY_PER_SEC).exp();
                }
            }
        }
        best
    }

    pub(crate) fn advance(
        &mut self,
        w: &mut Weave,
        c: &mut Cloth,
        rides: &mut [Ride],
        (limb, k): (&Limb, &Knit),
        seconds: f32,
    ) -> Option<usize> {
        let (v, d) = self.failure(w, c.at(), k, seconds)?;
        // Both directions use connected strips of the original tube. A
        // point moves only on triangles on the positive side of this strip.
        let moved = |of: [u32; 3]| of.iter().any(|&o| self.offset(v, self.original(o as usize), d) > 0);
        let mut banks = [Vec::new(), Vec::new()];
        let copy = w.worn.len() as u32;
        for &i in self.attached.at(v) {
            let ride = &mut rides[i as usize];
            let side = moved(ride.of);
            banks[side as usize].push(i);
            if side {
                ride.of = ride.of.map(|o| if o == v as u32 { copy } else { o });
            }
        }
        for &p in self.incident.at(v) {
            let patch = &mut w.patches[p as usize];
            if moved(patch.of) {
                patch.of = patch.of.map(|o| if o == v as u32 { copy } else { o });
            }
        }
        let keep_new = self.offset(v, self.centre, d) > 0;
        self.cut[v] = Some(d);
        self.splits.push(Split { point: v as u32, rest: w.worn[v], direction: d, banks });
        let wake = self.rebuild(v, w, limb, k);
        c.split(v, keep_new, &wake);
        self.sites.retain(|s| s.v != v);
        for o in self.tips(v, d) {
            self.add_site(o);
        }
        self.cooldown = BETWEEN_BREAKS;
        if self.splits.len() >= MAX_SPLITS || self.splits.len() - self.start >= PER_HOLD {
            self.release();
        }
        Some(v)
    }

    // Only hinges touching a changed triangle can change a force row.
    // Rebuild these rows from their complete triangle neighborhoods using
    // the same code as the intact fit. The size is independent of leg length.
    fn rebuild(&self, v: usize, w: &mut Weave, limb: &Limb, k: &Knit) -> Vec<usize> {
        let copy = w.worn.len();
        w.worn.push(w.worn[v]);
        w.area.push(0.);
        w.mass.push(0.);
        let mut affected = vec![v, copy];
        for &o in w.near.at(v) {
            affected.push(o as usize);
            affected.extend(w.near.at(o as usize).iter().map(|&u| u as usize));
        }
        affected.sort_unstable();
        affected.dedup();
        let mut patches = Vec::new();
        let mut ring = affected.clone();
        for _ in 0..2 {
            for &o in &ring {
                patches.extend_from_slice(self.incident.at(self.original(o)));
            }
            patches.sort_unstable();
            patches.dedup();
            ring.clear();
            for &id in &patches {
                ring.extend(w.patches[id as usize].of.map(|i| i as usize));
            }
            ring.sort_unstable();
            ring.dedup();
        }
        let local = |v: usize| ring.binary_search(&v).unwrap();
        let tris: Vec<_> =
            patches.iter().map(|&id| w.patches[id as usize].of.map(|o| local(o as usize) as u32)).collect();
        let compact = Weave::new(ring.iter().map(|&i| w.worn[i]).collect(), &tris, limb, k);
        let global = |v: u32| ring[v as usize] as u32;
        for &o in &affected {
            let i = local(o);
            w.area[o] = compact.area[i];
            w.mass[o] = compact.mass[i];
            let near: Vec<_> = compact.near.at(i).iter().copied().map(global).collect();
            let bends: Vec<_> = compact.bends.at(i).iter().map(|&(v, b)| (global(v), b)).collect();
            let mut fans = compact.fans.at(i).to_vec();
            for f in &mut fans {
                f.others = f.others.map(|vs| vs.map(global));
            }
            w.near.replace(o, &near);
            w.bends.replace(o, &bends);
            w.fans.replace(o, &fans);
        }
        affected
    }
}
