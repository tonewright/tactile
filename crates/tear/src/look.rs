// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use contour_falloff::rise_single as rise;

use crate::{Texel, REACH};

const NARROWS: f32 = 0.25;
const DRIFT: f32 = 0.25;
const TALL: f32 = 1.22;
const WOBBLE: f32 = 0.14;
const TEARDROP: f32 = 0.22;
const A_PAIR_FROM: f32 = 14.0;
const PAIRED: f32 = 0.6;
const PAIR_SPACING: f32 = 1.12;
const CAUGHT: f32 = 0.45;
const SECOND: (f32, f32) = (0.45, 0.4);
const CONTRAST: f32 = 2.6;
const THREADED: f32 = 0.16;
const THINNED: f32 = 0.32;
const THINS_OVER: f32 = 2.2;
const HALO: f32 = 1.4;
const BARE: (f32, f32) = (0.15, 0.55);

fn mixed(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

fn hash(x: i32, y: i32) -> f32 {
    let h = mixed((x as u32).wrapping_mul(0x9e37_79b1) ^ mixed(y as u32));
    (h >> 8) as f32 / (1u32 << 24) as f32
}

pub(crate) fn drawn(seed: u32, which: i32) -> f32 {
    hash(seed as i32, which.wrapping_add(7919))
}

fn noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (sx, sy) = (rise(fx), rise(fy));
    let (ix, iy) = (ix as i32, iy as i32);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let low = lerp(hash(ix, iy), hash(ix + 1, iy), sx);
    let high = lerp(hash(ix, iy + 1), hash(ix + 1, iy + 1), sx);
    lerp(low, high, sy)
}

fn step(from: f32, to: f32, x: f32) -> f32 {
    rise((x - from) / (to - from))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Break {
    pub hole: f32,
    pub width: f32,
    pub up: f32,
    pub down: f32,
    pub rungs: f32,
    pub seed: u32,
}

struct Oval {
    across: f32,
    along: f32,
    half: f32,
}

impl Break {
    pub(crate) fn reach(&self) -> f32 {
        (self.width * (0.55 + DRIFT / 2.0)).max(self.above()).max(self.hole * 0.6 + REACH) + 1.0
    }

    pub(crate) fn above(&self) -> f32 {
        self.hole / 2.0 * TALL * (1.0 + HALO)
    }

    pub(crate) fn below(&self) -> f32 {
        let pair = if self.ovals().1.is_some() { self.hole * PAIR_SPACING } else { 0.0 };
        pair + self.above()
    }

    fn ovals(&self) -> (Oval, Option<Oval>) {
        let second = (self.hole >= A_PAIR_FROM && drawn(self.seed, 1) > PAIRED).then(|| Oval {
            across: (drawn(self.seed, 2) - 0.5) * self.hole * 0.3,
            along: -self.hole * PAIR_SPACING,
            half: self.hole / 2.0 * (SECOND.0 + SECOND.1 * drawn(self.seed, 3)),
        });
        (Oval { across: 0.0, along: 0.0, half: self.hole / 2.0 }, second)
    }

    pub(crate) fn at(&self, across: f32, along: f32) -> Texel {
        let from = (self.seed % 4096) as f32 * 1.37;
        let (reach, seed) = if along >= 0.0 { (self.up, from + 0.31) } else { (self.down, from * 1.54 + 5.7) };
        let rim = self.hole / 2.0 * TALL * 0.8;
        let run = ((along.abs() - rim).max(0.0) / reach.max(1.0)).min(2.0);
        let rows = |shift: f32| if self.rungs > 0.0 { along / self.rungs + shift } else { 0.0 };
        let mut texel = Texel {
            outside: REACH,
            // Mix local stitch jitter with slower row drift. Noise scales are in mm.
            row: rows(0.9 * noise(across / 5.0, along / 9.0 + from) + 0.8 * noise(across / 14.0 + from, along / 40.0)),
            open: if reach > 0.0 { self.bundled(across, along, run, seed) } else { 0.0 },
            grown: run.min(1.0),
        };
        if self.rungs <= 0.0 {
            texel.open = step(BARE.0, BARE.1, texel.open);
        }
        if self.hole > 0.0 {
            let (first, second) = self.ovals();
            let mut thinned = 0.0f32;
            for (k, oval) in [Some(first), second].into_iter().flatten().enumerate() {
                self.holed(&oval, k as f32 * 3.0 + from, (across, along), &mut texel, &mut thinned);
            }
            if texel.outside > 0.0 && thinned > texel.open {
                texel.open = thinned;
            }
        }
        texel
    }

    fn bundled(&self, across: f32, along: f32, run: f32, seed: f32) -> f32 {
        // The ladder wanders over roughly 83 mm, its edges over 20 mm.
        let x = across + (noise(along * 0.012 + seed, seed * 1.7) - 0.5) * self.width * DRIFT * (2.0 * run).min(1.0);
        let half = self.width / 2.0 * (1.0 - NARROWS * run);
        let edge = 1.0 - step(0.55, 1.02, x.abs() / half.max(0.1) + (noise(along * 0.05, seed + 9.0) - 0.5) * 0.25);
        if edge <= 0.0 {
            return 0.0;
        }
        // Long, narrow noise bands group vertical strands into uneven bundles.
        let wales = 0.34 * noise(x / 1.7 + seed * 13.0, along / 70.0 + seed)
            + 0.30 * noise(x / 3.6 + seed * 7.0, along / 120.0 + seed * 3.0)
            + 0.22 * noise(x / 9.0 + seed * 5.0, along / 160.0)
            + 0.14 * noise(x + seed * 3.0, along / 25.0);
        let wales = ((wales - 0.5) * CONTRAST + 0.5).clamp(0.0, 1.0);
        let stops = 0.86 * run.min(1.3).powf(0.7);
        let open = step(-0.12, 0.30, wales * (0.35 + 0.65 * edge) - stops) * edge.sqrt();
        // Shorter variations break up the exposed yarn ends.
        let frayed =
            0.50 + 0.34 * noise(x / 2.3 + seed * 3.0, along / 22.0) + 0.16 * noise(x / 6.0, along / 3.1 + seed);
        (open * frayed).min(0.94)
    }

    fn holed(&self, oval: &Oval, seed: f32, (across, along): (f32, f32), texel: &mut Texel, thinned: &mut f32) {
        let (a, b) = (oval.half, oval.half * TALL);
        let v = (along - oval.along) / b;
        let leans = if drawn(self.seed, 5) > 0.5 { TEARDROP } else { -TEARDROP };
        let u = (across - oval.across) / a * (1.0 + leans * v.clamp(-1.5, 1.5));
        let round = (u * u + v * v).sqrt();
        *thinned = thinned
            .max(THINNED * (-(round - 1.0).max(0.0) * THINS_OVER).exp() * (1.0 - step(HALO * 0.6, HALO, round - 1.0)));
        let (cos, sin) = if round > 0.0 { (u / round, v / round) } else { (1.0, 0.0) };
        let wobbled = round * (1.0 - WOBBLE / 2.0 + WOBBLE * noise(cos * 1.1 + seed * 3.0 + 9.0, sin * 1.1 + seed));
        let outside = (wobbled - 1.0) * a;
        texel.outside = texel.outside.min(outside);
        if outside >= 0.0 {
            return;
        }
        let sag = (across - oval.across) / a;
        let row = if self.rungs > 0.0 {
            (along - oval.along + v.signum() * 3.0 * (1.0 - sag * sag) * a / 20.0 + across * 0.06) / self.rungs
        } else {
            0.0
        };
        let caught = if self.rungs > 0.0 && noise((row * 0.5).round() + seed * 7.0, 3.0) > CAUGHT {
            step(0.45, 0.9, v.abs())
        } else {
            0.0
        };
        (texel.open, texel.row, texel.grown) = (1.0 - THREADED * caught, row, 0.0);
    }
}
