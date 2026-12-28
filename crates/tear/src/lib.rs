// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! Visual damage over a triangulated rest surface. Use [field] for authored sets with mipmaps
//! and [Damage] for incremental additions to one surface. Mesh connectivity stays intact.

use std::sync::Arc;

use cloth::{scale, unit, Cloth, V3};
use field::{Feature, Texels};
use flow::Flow;
use look::Break;
use rayon::prelude::*;

mod damage;
pub use damage::{Damage, Region};
mod cloth;
mod field;
mod flow;
mod look;
mod trace;

/// How far from the pieces a tear's point may lie and still be taken to them, in millimetres.
pub const NEAREST: f32 = 30.0;
/// How far from a hole's edge a field's red reaches either way, in millimetres: red 0.5 at the edge.
pub const REACH: f32 = 4.0;
/// A field's texel no tear reaches: far outside any hole, its cloth whole.
pub const UNTOUCHED: [u8; 4] = [0, 0, 0, 255];

/// What tears leave of the cloth at a texel of a [`Field`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Texel {
    /// Millimetres from the nearest hole's edge, below 0 inside it.
    pub outside: f32,
    /// Where it lies among the threads that cross it, a thread at each half: one a whole number.
    pub row: f32,
    /// The share of the cloth gone.
    pub open: f32,
    /// The share of its tear's length at which it opens.
    pub grown: f32,
}

impl Texel {
    /// The texel as a field holds it: its row rises and falls, once each two threads, so texels blend across the turn.
    pub fn bytes(&self) -> [u8; 4] {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let row = ((self.row / 2.0).rem_euclid(1.0) * 2.0 - 1.0).abs();
        [
            byte(0.5 - self.outside / (2.0 * REACH)),
            byte(row),
            byte(self.open),
            // Alpha 255 is reserved for UNTOUCHED.
            (self.grown.clamp(0.0, 1.0) * 254.0).round() as u8,
        ]
    }
}

/// Maximum number of holes in a single scatter.
pub const MAX_SCATTER: u32 = 64;
/// Maximum length, diameter or row spacing in millimetres.
pub const MAX_MM: f32 = 2000.0;

const SNAG: f32 = 6.0;
const LEAST_ROW: f32 = 1.7;
const TRIES: u32 = 24;
const OTHER_SIDE: f32 = 150.0;
const OFF_AN_EDGE: f32 = 80.0;
const HOLES: (f32, f32) = (0.6, 1.3);
const LADDERS: (f32, f32) = (0.35, 1.35);

/// One tear as a statement gives it: where the knit broke, in the rest pose's units, or else how many to scatter, and
/// its sizes in millimetres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tear {
    pub at: Option<[f32; 3]>,
    pub count: u32,
    pub seed: u32,
    pub hole: f32,
    pub up: f32,
    pub down: f32,
    pub width: f32,
    pub rungs: f32,
}

impl Default for Tear {
    fn default() -> Self {
        Tear { at: None, count: 1, seed: 0, hole: 0.0, up: 0.0, down: 0.0, width: 0.0, rungs: 1.6 }
    }
}

/// The rest pose's way up, a unit vector in its axes, and how many of its units make a metre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rest {
    pub up: [f32; 3],
    pub per_metre: f32,
}

/// The pieces a field is drawn over: positions at rest, their first UVs and the triangles drawn of them.
#[derive(Debug, Clone, Copy)]
pub struct Pieces<'a> {
    pub positions: &'a [[f32; 3]],
    pub uvs: &'a [[f32; 2]],
    pub triangles: &'a [[u32; 3]],
}

/// One cloth and the tears that may open it: pieces joined where they meet in place, and their tears.
#[derive(Debug, Clone, Copy)]
pub struct Torn<'a> {
    pub pieces: Pieces<'a>,
    pub tears: &'a [Tear],
}

/// What tears leave of a part: a square linear RGBA8 image over its UVs, every level from `side` down to one texel. Red is
/// the distance to the nearest hole's edge over ±4 mm, green a [`Texel`]'s row, blue the share of the cloth gone, so a
/// field not yet bound reads as whole cloth, and alpha the share of its tear's length at which the texel opens; `far`
/// names invalid tears and those whose point lay past [`NEAREST`] from their pieces, by their cloth's place and theirs.
#[derive(Debug, Clone)]
pub struct Field {
    pub sides: Vec<u32>,
    pub bytes: Arc<[u8]>,
    pub far: Vec<(usize, usize)>,
}

/// The field the tears of each of `torn` leave on its pieces, none where no piece holds a triangle with an area.
pub fn field(torn: &[Torn], rest: Rest) -> Option<Field> {
    if !rest.valid() {
        return None;
    }
    let mm = 1000.0 / rest.per_metre;
    let up = unit(rest.up)?;
    let clothes: Vec<Cloth> =
        torn.par_iter().map(|t| Cloth::of(t.pieces.positions, t.pieces.uvs, t.pieces.triangles, mm)).collect();
    if clothes.iter().all(|c| c.triangles.is_empty()) {
        return None;
    }
    let (side, texel) = field::side_for(&clothes);
    let mut texels = Texels::new(side);
    let mut far = Vec::new();
    let flows: Vec<Option<Flow>> = clothes
        .par_iter()
        .zip(torn)
        .map(|(cloth, torn)| (!cloth.triangles.is_empty() && !torn.tears.is_empty()).then(|| flow::flow(cloth, up)))
        .collect();
    for (c, ((cloth, flow), torn)) in clothes.iter().zip(&flows).zip(torn).enumerate() {
        let Some(flow) = flow else { continue };
        let breaks: Vec<Option<Vec<Feature>>> =
            torn.tears.par_iter().map(|tear| broken((cloth, flow), tear, (mm, texel))).collect();
        let mut features = Vec::new();
        for (i, one) in breaks.into_iter().enumerate() {
            match one {
                Some(one) => features.extend(one),
                None => far.push((c, i)),
            }
        }
        texels.draw(cloth, &flow.part, &features);
    }
    let (bytes, sides) = texels.levels();
    Some(Field { sides, bytes: bytes.into(), far })
}

fn broken((cloth, flow): (&Cloth, &Flow), tear: &Tear, (mm, texel): (f32, f32)) -> Option<Vec<Feature>> {
    if !tear.valid() || tear.at.is_some_and(|p| scale(p, mm).iter().any(|v| !v.is_finite())) {
        return None;
    }
    let seed = |k: usize| tear.seed.wrapping_mul(0x85EB_CA6B).wrapping_add((k as u32).wrapping_mul(0x27D4_EB2F)) >> 8;
    let one = |k: usize, start: (u32, V3), scattered: bool| {
        let seed = seed(k);
        let sized = |(least, most): (f32, f32), which: i32| {
            if scattered {
                least + (most - least) * look::drawn(seed, which)
            } else {
                1.0
            }
        };
        // Stable draw IDs vary the hole and each ladder independently.
        let hole = tear.hole * sized(HOLES, 11);
        let mut shape = Break {
            hole,
            width: if tear.width > 0.0 { tear.width } else { hole.max(SNAG) },
            up: tear.up * sized(LADDERS, 12),
            down: tear.down * sized(LADDERS, 13),
            rungs: if tear.rungs > 0.0 { tear.rungs.max(LEAST_ROW * texel) } else { 0.0 },
            seed,
        };
        let line = trace::line(cloth, flow, start, (shape.up, shape.above()), (shape.down, shape.below()));
        if scattered {
            let short = |stated: f32, over: f32, ran: Option<f32>| {
                ran.map_or(stated, |ran| stated.min((ran - over - OFF_AN_EDGE / 2.0).max(0.0)))
            };
            (shape.up, shape.down) =
                (short(shape.up, shape.above(), line.stopped.0), short(shape.down, shape.below(), line.stopped.1));
        }
        Feature { line, shape, part: flow.part[start.0 as usize] }
    };
    match tear.at {
        Some(at) => {
            let near = cloth.nearest(scale(at, mm)).filter(|near| near.away <= NEAREST)?;
            Some(vec![one(0, (near.triangle, near.point), false)])
        }
        None => Some(
            cloth
                .scattered(tear.count, tear.seed, &flow.edge)
                .into_iter()
                .enumerate()
                .map(|(k, start)| one(k, start, true))
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests;

impl Rest {
    fn valid(self) -> bool {
        self.per_metre.is_finite()
            && self.per_metre > 0.
            && (1000. / self.per_metre).is_finite()
            && self.up.iter().all(|v| v.is_finite())
    }
}
impl Tear {
    fn valid(self) -> bool {
        self.at.is_none_or(|p| p.iter().all(|v| v.is_finite()))
            && (self.at.is_some() || (1..=MAX_SCATTER).contains(&self.count))
            && [self.hole, self.up, self.down, self.width, self.rungs].iter().all(|v| (0.0..=MAX_MM).contains(v))
    }
}
