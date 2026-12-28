// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use std::f32::consts::TAU;

use contour_math::single::{add, cross, dot, norm, scale, sub};

pub(crate) type P = [f32; 3];

const ROUND: usize = 64;
const SAMPLE_SPACING_M: f32 = 0.0015;
const MAX_SUBDIVISIONS: usize = 32;

/// The skin round a limb at one place along it: how far out of `centre` it is at angles evenly round, the first half a
/// side from `across[0]` toward `across[1]`.
#[derive(Clone, Debug)]
pub struct Ring {
    pub centre: P,
    pub across: [P; 2],
    pub reach: Vec<f32>,
}

impl Ring {
    /// Convert a fitted cross section to metres. The caller supplies its positive scale.
    pub fn from_section(section: &tactile_cut::Section, units_per_metre: f32) -> Ring {
        Ring {
            centre: section.centre.map(|x| x as f32 / units_per_metre),
            across: section.across.map(|a| a.map(|x| x as f32)),
            reach: section.reach.iter().map(|r| *r as f32 / units_per_metre).collect(),
        }
    }
}

/// A limb's skin, its rings from the upper end down.
#[derive(Clone, Debug)]
pub struct Limb {
    rings: Vec<Ring>,
    way: Vec<P>,
    along: Vec<f32>,
}

/// Where a point lies over a limb.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Over {
    pub(crate) ring: u32,
    /// Metres down the limb, and out from the skin.
    pub(crate) down: f32,
    pub(crate) out: f32,
    pub(crate) normal: P,
    pub(crate) way: P,
    /// Its angle round the limb, as a share of a turn.
    pub(crate) turn: f32,
}

impl Limb {
    /// The limb of `rings`, its skin drawn in to where `worn` lies on it: each a triangle of what is worn there.
    /// Requires at least two finite rings, each with a nondegenerate frame and positive radii.
    pub fn new(rings: Vec<Ring>, worn: impl Iterator<Item = [P; 3]>) -> Option<Limb> {
        if rings.len() < 2
            || rings.iter().any(|r| {
                r.reach.is_empty()
                    || r.reach.iter().any(|x| !x.is_finite() || *x <= 0.)
                    || !r.centre.iter().chain(r.across.iter().flatten()).all(|x| x.is_finite())
                    || norm(cross(r.across[0], r.across[1])) < 1e-6
            })
        {
            return None;
        }
        let way: Vec<P> = rings.iter().map(|r| cross(r.across[0], r.across[1])).collect();
        let mut along = vec![0.0];
        for (k, two) in rings.windows(2).enumerate() {
            let step = 0.5 * dot(sub(two[1].centre, two[0].centre), add(way[k], way[k + 1]));
            along.push(along[along.len() - 1] + step.max(1e-4));
        }
        let fine = |r: &Ring| (0..ROUND).map(|k| between(&r.reach, (k as f32 + 0.5) / ROUND as f32)).collect();
        let mut limb = Limb { rings: rings.iter().map(|r| Ring { reach: fine(r), ..r.clone() }).collect(), way, along };
        let mut seen = vec![[f32::MAX; ROUND]; rings.len()];
        let mut hint = 0;
        for t in worn {
            let long = (0..3).map(|k| norm(sub(t[k], t[(k + 1) % 3]))).fold(0.0, f32::max);
            let n = ((long / SAMPLE_SPACING_M).ceil() as usize).clamp(1, MAX_SUBDIVISIONS);
            for (i, j) in (0..=n).flat_map(|i| (0..=n - i).map(move |j| (i, j))) {
                let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
                let p = add(scale(t[0], 1.0 - u - v), add(scale(t[1], u), scale(t[2], v)));
                let (ring, share, _, turn, long) = limb.polar(p, hint);
                hint = ring;
                let cell = &mut seen[ring + usize::from(share > 0.5)][((turn * ROUND as f32) as usize).min(ROUND - 1)];
                *cell = cell.min(long);
            }
        }
        for (ring, seen) in limb.rings.iter_mut().zip(&seen) {
            let known: Vec<usize> = (0..ROUND).filter(|&k| seen[k] < f32::MAX).collect();
            if known.len() * 2 < ROUND {
                continue;
            }
            for (k, reach) in ring.reach.iter_mut().enumerate() {
                let near = (0..ROUND)
                    .map(|d| [(k + d) % ROUND, (k + ROUND - d) % ROUND])
                    .find_map(|two| two.into_iter().find(|&k| seen[k] < f32::MAX));
                *reach = near.map_or(*reach, |k| seen[k]);
            }
        }
        for _ in 0..2 {
            let was: Vec<Vec<f32>> = limb.rings.iter().map(|r| r.reach.clone()).collect();
            for (r, ring) in limb.rings.iter_mut().enumerate() {
                let (up, down) = (&was[r.saturating_sub(1)], &was[(r + 1).min(was.len() - 1)]);
                for k in 0..ROUND {
                    // Blend in adjacent samples to soften spikes without shrinking a uniform ring.
                    ring.reach[k] = 0.4 * was[r][k]
                        + 0.15 * (up[k] + down[k] + was[r][(k + 1) % ROUND] + was[r][(k + ROUND - 1) % ROUND]);
                }
            }
        }
        Some(limb)
    }

    /// How long it is, in metres.
    pub fn long(&self) -> f32 {
        self.along[self.along.len() - 1]
    }

    /// The skin `down` the limb, in metres, at an angle round it, `turn` a share of a whole one.
    pub(crate) fn skin(&self, down: f32, turn: f32) -> P {
        let k = self.along.partition_point(|a| *a <= down).clamp(1, self.rings.len() - 1) - 1;
        let share = (down - self.along[k]) / (self.along[k + 1] - self.along[k]);
        // A one-ulp angular difference can swap the contacting layers of a
        // compressed cuff. Round the trigonometric results only after evaluation.
        let (sin, cos) = f64::from(TAU * turn).sin_cos();
        let (sin, cos) = (sin as f32, cos as f32);
        let on = |r: &Ring| {
            let reach = between(&r.reach, turn);
            add(r.centre, add(scale(r.across[0], reach * cos), scale(r.across[1], reach * sin)))
        };
        add(scale(on(&self.rings[k]), 1.0 - share), scale(on(&self.rings[k + 1]), share))
    }

    fn polar(&self, p: P, hint: usize) -> (usize, f32, P, f32, f32) {
        let last = self.rings.len() - 2;
        let (mut k, mut gone) = (hint.min(last), 0);
        let share = loop {
            let past = |k: usize| dot(sub(p, self.rings[k].centre), self.way[k]);
            let (upper, lower) = (past(k), past(k + 1));
            let share = upper / (upper - lower).max(1e-4);
            if share < 0.0 && k > 0 && gone <= 0 {
                (k, gone) = (k - 1, -1);
            } else if share > 1.0 && k < last && gone >= 0 {
                (k, gone) = (k + 1, 1);
            } else {
                break share;
            }
        };
        let held = share.clamp(0.0, 1.0);
        let mix = |a: P, b: P| add(scale(a, 1.0 - held), scale(b, held));
        let (a, b) = (&self.rings[k], &self.rings[k + 1]);
        let off = sub(p, mix(a.centre, b.centre));
        let across = [mix(a.across[0], b.across[0]), mix(a.across[1], b.across[1])];
        let (x, y) = (dot(off, across[0]), dot(off, across[1]));
        let turn = (f64::from(y).atan2(f64::from(x)) as f32 / TAU).rem_euclid(1.0);
        (k, share, add(scale(across[0], x), scale(across[1], y)), turn, (x * x + y * y).sqrt())
    }

    pub(crate) fn over(&self, p: P, hint: u32) -> Over {
        let (k, share, off, turn, long) = self.polar(p, hint as usize);
        let held = share.clamp(0.0, 1.0);
        let (a, b) = (&self.rings[k], &self.rings[k + 1]);
        let at = turn * ROUND as f32 - 0.5;
        let low = at.floor();
        let (part, j) = (at - low, (low as i32).rem_euclid(ROUND as i32) as usize);
        let i = (j + 1) % ROUND;
        let (upper, lower) =
            (a.reach[j] * (1.0 - part) + a.reach[i] * part, b.reach[j] * (1.0 - part) + b.reach[i] * part);
        let apart = self.along[k + 1] - self.along[k];
        let reach = upper * (1.0 - held) + lower * held;
        let round = ((a.reach[i] - a.reach[j]) * (1.0 - held) + (b.reach[i] - b.reach[j]) * held) * ROUND as f32
            / (TAU * reach.max(1e-4));
        let slope = (lower - upper) / apart;
        let way = add(scale(self.way[k], 1.0 - held), scale(self.way[k + 1], held));
        let out = scale(off, 1.0 / long.max(1e-6));
        let normal = sub(out, add(scale(way, slope), scale(cross(way, out), round)));
        let steep = norm(normal);
        Over {
            ring: k as u32,
            down: self.along[k] + share * apart,
            out: (long - reach) / steep,
            normal: scale(normal, 1.0 / steep),
            way,
            turn,
        }
    }
}

fn between(reach: &[f32], turn: f32) -> f32 {
    let at = turn * reach.len() as f32 - 0.5;
    let low = at.floor();
    let j = (low as i32).rem_euclid(reach.len() as i32) as usize;
    reach[j] * (1.0 - at + low) + reach[(j + 1) % reach.len()] * (at - low)
}
