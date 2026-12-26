// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::{
    broken,
    cloth::{unit, Cloth},
    field::{self, Texels},
    flow::{self, Flow},
    Pieces, Rest, Tear, UNTOUCHED,
};

/// A changed rectangle, top row first, with tightly packed linear RGBA8 texels.
pub struct Region {
    pub origin: [u32; 2],
    pub size: [u32; 2],
    pub bytes: Vec<u8>,
}

/// Cached rest geometry and an accumulating visual damage map. Keep one per surface.
/// The caller owns the ordered tear events for replay or persistence. Never use
/// the filtered image as a mechanical constraint or as the source of a break.
pub struct Damage {
    cloth: Cloth,
    flow: Flow,
    mm: f32,
    texel: f32,
    scratch: Texels,
    pixels: Vec<[u8; 4]>,
}

impl Damage {
    /// Weld the rest surface and solve its knit direction once, away from the render thread.
    pub fn new(pieces: Pieces<'_>, rest: Rest) -> Option<Self> {
        if !rest.valid() {
            return None;
        }
        let up = unit(rest.up)?;
        let mm = 1000. / rest.per_metre;
        let cloth = Cloth::of(pieces.positions, pieces.uvs, pieces.triangles, mm);
        if cloth.triangles.is_empty() {
            return None;
        }
        let (side, texel) = field::side_for(std::slice::from_ref(&cloth));
        let flow = flow::flow(&cloth, up);
        Some(Self {
            cloth,
            flow,
            mm,
            texel,
            scratch: Texels::new(side),
            pixels: vec![UNTOUCHED; (side * side) as usize],
        })
    }

    /// Side of the square texture. Initialize the host texture to [UNTOUCHED].
    pub fn side(&self) -> u32 {
        self.scratch.side
    }

    /// Clear damage while retaining the welded surface and directional solve.
    pub fn clear(&mut self) {
        self.pixels.fill(UNTOUCHED);
    }

    /// Add one irreversible mark. Returns no update for a miss, unchanged map or invalid request.
    /// The strongest opening wins in overlapping runs, retaining the deepest hole.
    /// The rectangle can span multiple UV islands. Refilter after applying it.
    pub fn add(&mut self, tear: Tear) -> Option<Region> {
        if !tear.valid() {
            return None;
        }
        let features = broken((&self.cloth, &self.flow), &tear, (self.mm, self.texel))?;
        self.scratch.draw(&self.cloth, &self.flow.part, &features);
        let ([x, y], [right, bottom]) = self.scratch.paint::<true>(&mut self.pixels);
        if right <= x || bottom <= y {
            return None;
        }
        let w = right - x;
        let h = bottom - y;
        let mut bytes = Vec::with_capacity(w * h * 4);
        for j in y..bottom {
            let from = j * self.side() as usize + x;
            bytes.extend_from_slice(self.pixels[from..from + w].as_flattened());
        }
        Some(Region { origin: [x as u32, y as u32], size: [w as u32, h as u32], bytes })
    }
}
