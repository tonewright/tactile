// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::BTreeSet;

use contour_math::Vec3;
use tactile_cut::{Band, Cut, Section, Worn};

use crate::section::APART;
use crate::{Found, Refused};

/// How tall a band is, in metres, where its mesh has room.
pub(crate) const TALL: f64 = 0.010;

// A limb cut coarser than this has no cuff to roll.
pub(super) const FEWEST: usize = 4;
const TALLER: f64 = 1.25;

/// How many slots one run's vertices address, and how many a mesh's palette has free.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    pub run: usize,
    pub palette: usize,
}

/// One pull of a mesh cut: what a frame runs, worn on one mesh any part draws, each vertex in a band with the band it
/// is in, and the limb's other vertices, past the last band, with the bones they still read off the mesh's own slots.
#[derive(Clone, Debug, PartialEq)]
pub struct Banded {
    pub cut: Cut,
    pub vertices: Vec<(u32, u32)>,
    pub past: Vec<u32>,
    pub kept: Vec<usize>,
}

impl Banded {
    /// Which of its copies is band `band`'s of `bone`, a place in its worn slots.
    pub fn copy(&self, band: u32, bone: usize) -> Option<usize> {
        let before: usize = self.cut.bands[..band as usize].iter().map(|b| b.bones.len()).sum();
        Some(before + self.cut.bands[band as usize].bones.iter().position(|&b| b == bone)?)
    }
}

fn banded(found: &Found, tall: f64, first: usize, gravity: Vec3) -> Option<Banded> {
    let count = (found.length / tall + 1e-9).floor() as usize;
    if count < FEWEST {
        return None;
    }
    let skinned = found.sections.iter().flat_map(|s| &s.skin).flatten().map(|on| on.0);
    let read: BTreeSet<usize> = found.placed.iter().flat_map(|p| &p.2).copied().chain(skinned).collect();
    let read: Vec<usize> = read.into_iter().collect();
    let bone = |slot: &usize| read.partition_point(|s| s < slot);
    let mut bones = vec![BTreeSet::new(); count];
    let (mut vertices, mut past, mut kept) = (Vec::new(), Vec::new(), BTreeSet::new());
    for (v, at, reads) in &found.placed {
        let band = (at / tall).floor().max(0.0) as usize;
        match bones.get_mut(band) {
            Some(held) => {
                held.extend(reads.iter().map(bone));
                vertices.push((*v, band as u32));
            }
            None => {
                kept.extend(reads.iter().map(bone));
                past.push(*v);
            }
        }
    }
    let bands: Vec<Band> = bones
        .into_iter()
        .enumerate()
        .map(|(i, held)| Band { rest: (i as f64 + 0.5) * tall, bones: held.into_iter().collect() })
        .collect();
    let carried = |s: &Section| Section {
        skin: s.skin.each_ref().map(|on| on.iter().map(|(slot, share)| (bone(slot), *share)).collect()),
        ..s.clone()
    };
    let sections = found.sections.iter().map(carried).collect();
    let worn = vec![Worn { parts: u32::MAX, slots: read }];
    let cut = Cut { first, metre: found.metre, tall, apart: APART, sections, bands, worn, gravity };
    Some(Banded { cut, vertices, past, kept: kept.into_iter().collect() })
}

/// Every pull of one mesh cut into bands of one height, the shortest that fits `room`, their copies from palette slot
/// `first`; `gravity` is its acceleration in the palette's space.
pub fn cut(pulls: &[&Found], first: usize, room: Room, gravity: Vec3) -> Result<Vec<Banded>, Refused> {
    let mut tall = TALL;
    let mut short = Refused::Room { needs: FEWEST, has: room.palette.min(room.run) };
    loop {
        let mut next = first;
        let made: Option<Vec<Banded>> = pulls
            .iter()
            .map(|found| {
                let one = banded(found, tall, next, gravity)?;
                next += one.cut.copies();
                Some(one)
            })
            .collect();
        let Some(made) = made else { return Err(short) };
        let run = made.iter().map(|b| b.cut.copies() + b.kept.len()).max().unwrap_or_default();
        if run <= room.run && next - first <= room.palette {
            return Ok(made);
        }
        short = if run > room.run {
            Refused::Room { needs: run, has: room.run }
        } else {
            Refused::Room { needs: next - first, has: room.palette }
        };
        tall *= TALLER;
    }
}
