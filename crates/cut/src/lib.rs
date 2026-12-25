// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! A pulled piece as it is cut (docs/PULLED-PIECES.md): what the bake writes, a mesh's skeleton carries and a frame runs.

use contour_math::{add, scale, Vec3};

/// How many ways round a limb its surface is sampled.
pub const SIDES: usize = 16;

/// A limb's surface at one place along it, at rest in the palette's space: round `centre`, `reach[k]` out at the `k`th
/// of [`SIDES`] angles from `across[0]` toward `across[1]`, and what carries each of those points: a bone, by its place
/// in [`Worn::slots`] after cutting or its original slot before cutting, and its weight.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub centre: Vec3,
    pub across: [Vec3; 2],
    pub reach: [f64; SIDES],
    pub skin: [Vec<(usize, f64)>; SIDES],
}

impl Section {
    /// Its `k`th point in its own plane, from its centre.
    pub fn flat(&self, k: usize) -> [f64; 2] {
        let a = std::f64::consts::TAU * (k as f64 + 0.5) / SIDES as f64;
        [self.reach[k] * a.cos(), self.reach[k] * a.sin()]
    }

    /// Its `k`th point.
    pub fn point(&self, k: usize) -> Vec3 {
        let [x, y] = self.flat(k);
        add(self.centre, add(scale(self.across[0], x), scale(self.across[1], y)))
    }
}

/// One band: how far down the limb its middle is worn, in metres, and the bones its vertices read, by their places in
/// [`Worn::slots`], a copy of each in this order.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    pub rest: f64,
    pub bones: Vec<usize>,
}

/// One of the game's meshes a piece is worn on, where its character has one for each distance: the parts that draw it
/// there, a bit for each of the mesh's first 32, and the palette slot each bone the piece reads is at.
#[derive(Clone, Debug, PartialEq)]
pub struct Worn {
    pub parts: u32,
    pub slots: Vec<usize>,
}

/// A pulled piece as it is cut: its copies from palette slot `first`, band after band.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    pub first: usize,
    /// How many of the palette's units a metre is.
    pub metre: f64,
    /// How tall a band is, and how far apart the sections are, in metres.
    pub tall: f64,
    pub apart: f64,
    /// The limb from its upper end, the first section half `apart` down it.
    pub sections: Vec<Section>,
    pub bands: Vec<Band>,
    /// Each of the game's meshes it is worn on, every one's slots the same bones in the same order; the bands follow
    /// the one drawn.
    pub worn: Vec<Worn>,
    /// Gravity's acceleration in the palette's space.
    pub gravity: Vec3,
}

impl Cut {
    /// How many slots its bands' copies fill.
    pub fn copies(&self) -> usize {
        self.bands.iter().map(|b| b.bones.len()).sum()
    }

    /// The palette slots each band's copies fill, band after band.
    pub fn copies_of(&self) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
        self.bands.iter().scan(self.first, |at, band| {
            let copies = *at..*at + band.bones.len();
            *at = copies.end;
            Some(copies)
        })
    }

    /// The band whose copies fill palette slot `slot`; none for a slot past them.
    pub fn band_of(&self, slot: usize) -> Option<usize> {
        self.copies_of().position(|copies| copies.contains(&slot))
    }

    /// Every number of it into `digest`.
    pub fn digest(&self, digest: &mut impl std::hash::Hasher) {
        let Cut { first, metre, tall, apart, sections, bands, worn, gravity } = self;
        let mut number = |n: f64| digest.write_u64(n.to_bits());
        [*metre, *tall, *apart].into_iter().chain(*gravity).for_each(&mut number);
        for Section { centre, across, reach, skin } in sections {
            centre.iter().chain(across.iter().flatten()).chain(reach).copied().for_each(&mut number);
            skin.iter().for_each(|on| {
                on.iter().flat_map(|&(bone, share)| [bone as f64, share]).chain([f64::NAN]).for_each(&mut number)
            });
        }
        for Band { rest, bones } in bands {
            std::iter::once(*rest).chain(bones.iter().map(|&b| b as f64)).chain([f64::NAN]).for_each(&mut number);
        }
        for Worn { parts, slots } in worn {
            std::iter::once(f64::from(*parts))
                .chain(slots.iter().map(|&s| s as f64))
                .chain([f64::NAN])
                .for_each(&mut number);
        }
        digest.write_usize(*first);
    }
}
