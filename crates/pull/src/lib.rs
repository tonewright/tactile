// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a piece pulled along a limb is made of (docs/PULLED-PIECES.md decisions 1 to 4): its limb, found from its
//! weights and never from a name, its opening, the section of the limb it lies on, and the bands it is cut into.

mod bands;
mod limb;
mod opening;
mod section;

use std::collections::BTreeSet;

use contour_math::{dot, sub, Vec3};
use tactile_cut::Section;

pub use bands::{cut, Banded, Room};
use limb::{Along, Tree};

/// A bone of the figure at rest, `body` for one of the figure's own rather than a cloth's, a hair's or a prop's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bone {
    pub parent: Option<usize>,
    pub joint: Vec3,
    pub body: bool,
}

/// The figure a mesh is worn by, in the space of the mesh's palette.
#[derive(Clone, Copy, Debug)]
pub struct Figure<'a> {
    pub bones: &'a [Bone],
    /// The way of its left side.
    pub left: Vec3,
    /// How many of the space's units a metre is.
    pub metre: f64,
}

/// A mesh at rest: each vertex's place and the palette slots and weights it is skinned by, and the bone each slot is.
#[derive(Clone, Copy, Debug)]
pub struct Mesh<'a> {
    pub places: &'a [Vec3],
    pub weights: &'a [Vec<(usize, f64)>],
    pub bones: &'a [Option<usize>],
}

/// What lies under a piece: the mod's other surfaces, each its triangles by their corners, and whether the game draws its skin
/// there.
#[derive(Clone, Copy, Debug, Default)]
pub struct Under<'a> {
    pub surfaces: &'a [&'a [[Vec3; 3]]],
    pub game: bool,
}

/// One side of a pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// What a description's line says past the piece: the side of a pair, and whether it rolls from the limb's far end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    pub side: Option<Side>,
    pub from_end: bool,
}

/// Why a piece cannot be pulled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// It is not worn along an arm or a leg.
    NoLimb,
    /// It is worn along one segment of a limb, with no joint to roll past.
    OneJoint,
    /// It lies along a limb and not round it.
    Open,
    /// It is on two limbs, and no side was asked for.
    Pair,
    /// It is not on the side asked for.
    NoSide,
    /// Its two sides are one surface.
    Shared,
    /// It has no opening at the limb's far end.
    Closed,
    /// Nothing lies under it.
    Bare,
    /// Its mesh has no room for its bands' bones.
    Room { needs: usize, has: usize },
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Refused::NoLimb => write!(f, "it is not worn along an arm or a leg"),
            Refused::OneJoint => write!(f, "it crosses no knee, ankle, elbow or wrist to roll past"),
            Refused::Open => write!(f, "it does not go all the way round the limb"),
            Refused::Pair => write!(f, "it is on two limbs: say side = \"left\" or side = \"right\""),
            Refused::NoSide => write!(f, "it is not on that side"),
            Refused::Shared => write!(f, "its left and right are one surface"),
            Refused::Closed => write!(f, "it has no opening at its far end"),
            Refused::Bare => write!(f, "nothing lies under it, so pulling it would show a hole"),
            Refused::Room { needs, has } => write!(f, "its bands need {needs} bones and its mesh has room for {has}"),
        }
    }
}

/// A piece found along its limb, its places measured in metres from its opening.
#[derive(Clone, Debug)]
pub struct Found {
    pub(crate) sections: Vec<Section>,
    pub(crate) length: f64,
    pub(crate) placed: Vec<(u32, f64, Vec<usize>)>,
    pub(crate) metre: f64,
}

impl Found {
    /// Travel along the fitted limb in metres, before band spacing limits.
    pub fn length(&self) -> f64 {
        self.length
    }

    /// Surface samples in input coordinates. Skin indices refer to input palette slots.
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    /// Source vertex and signed distance from the opening in metres.
    pub fn distances(&self) -> impl Iterator<Item = (u32, f64)> + '_ {
        self.placed.iter().map(|p| (p.0, p.1))
    }

    /// The vertices of its mesh it is.
    pub fn vertices(&self) -> impl Iterator<Item = u32> + '_ {
        self.placed.iter().map(|p| p.0)
    }
}

// The least share of a piece's weight the limbs hold, under which it is the trunk's, a stocking's top on the hip let
// pass; and the least a limb or a joint holds to count, as a smoothed seam leaves strays on the next.
const MINE: f64 = 0.6;
const COUNTS: f64 = 0.02;

/// The piece `triangles` draws of `mesh`, found along the limb `figure` wears it on; `under` is asked only for a piece
/// that lies round one, as reading what lies there is most of the time a mod takes.
///
/// Supply finite, aligned rest positions and weights, in-range triangle indices and a finite positive
/// number of units per metre. Every mapped bone and parent must index the same acyclic rig. This
/// kernel assumes validated arrays and can panic on invalid indices. A refusal describes fit only.
pub fn find<'u>(
    figure: &Figure,
    mesh: &Mesh,
    triangles: &[[u32; 3]],
    under: impl FnOnce() -> Under<'u>,
    asked: Asked,
) -> Result<Found, Refused> {
    let tree = Tree::new(figure.bones);
    let used: BTreeSet<u32> = triangles.iter().flatten().copied().collect();
    let bone = |slot: usize| mesh.bones.get(slot).copied().flatten();
    let on = |slot: usize| bone(slot).and_then(|b| tree.limb(b));
    let (mut mass, mut all) = (std::collections::BTreeMap::<usize, f64>::new(), 0.0);
    for &v in &used {
        for &(slot, weight) in &mesh.weights[v as usize] {
            let Some(b) = bone(slot) else { continue };
            if let Some(limb) = tree.limb(b) {
                *mass.entry(limb).or_default() += weight;
            }
            all += weight;
        }
    }
    let limbs: Vec<usize> = mass.iter().filter(|m| *m.1 >= COUNTS * all).map(|m| *m.0).collect();
    if all <= 0.0 || limbs.is_empty() || limbs.len() > 2 || mass.values().sum::<f64>() < MINE * all {
        return Err(Refused::NoLimb);
    }
    let limb = sided(figure, &limbs, asked.side)?;
    let on_mine = |v: u32| {
        let share = |l: usize| mesh.weights[v as usize].iter().filter(|w| on(w.0) == Some(l)).map(|w| w.1).sum::<f64>();
        limbs.iter().copied().max_by(|&a, &b| share(a).total_cmp(&share(b))) == Some(limb)
    };
    let mine: BTreeSet<u32> = used.iter().copied().filter(|&v| on_mine(v)).collect();
    if triangles.iter().any(|t| t.iter().any(|v| mine.contains(v)) && !t.iter().all(|v| mine.contains(v))) {
        return Err(Refused::Shared);
    }
    let triangles: Vec<[u32; 3]> = triangles.iter().filter(|t| mine.contains(&t[0])).copied().collect();

    let path = tree.path(limb);
    let mut held = vec![0.0; path.len()];
    for &v in &mine {
        for &(slot, weight) in &mesh.weights[v as usize] {
            if let Some(k) = bone(slot).and_then(|b| tree.on(&path, b)) {
                held[k] += weight / mine.len() as f64;
            }
        }
    }
    let first = held.iter().position(|&h| h >= COUNTS).ok_or(Refused::NoLimb)?;
    if held.iter().rposition(|&h| h >= COUNTS) == Some(first) {
        return Err(Refused::OneJoint);
    }
    let mut line: Vec<Vec3> = path[first..].iter().map(|&b| figure.bones[b].joint).collect();
    if asked.from_end {
        line.reverse();
    }
    let along = Along::new(line);
    let places: Vec<(u32, f64)> = mine.iter().map(|&v| (v, along.of(mesh.places[v as usize]).0)).collect();
    let least = places.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let most = places.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let end = along.long().min(most);
    let top = opening::top(&along, mesh.places, &triangles, (least, end), figure.metre);
    let top = match top {
        None if asked.from_end => return Err(Refused::Closed),
        top => top.unwrap_or(least),
    };
    let length = (end - top) / figure.metre;
    if length < 4.0 * bands::TALL {
        return Err(Refused::OneJoint);
    }
    let sections = section::read(&along, mesh, &triangles, &under(), (top, end), figure.metre)?;
    let slots = |v: u32| mesh.weights[v as usize].iter().map(|w| w.0).collect();
    let placed = places.into_iter().map(|(v, at)| (v, (at - top) / figure.metre, slots(v))).collect();
    Ok(Found { sections, length, placed, metre: figure.metre })
}

fn sided(figure: &Figure, limbs: &[usize], side: Option<Side>) -> Result<usize, Refused> {
    let middle = figure.bones.iter().position(|b| b.parent.is_none()).map_or([0.0; 3], |root| figure.bones[root].joint);
    let left = |limb: usize| dot(sub(figure.bones[limb].joint, middle), figure.left);
    match (limbs, side) {
        ([one], None) => Ok(*one),
        (_, None) => Err(Refused::Pair),
        (_, Some(side)) => {
            let sign = if side == Side::Left { 1.0 } else { -1.0 };
            limbs
                .iter()
                .copied()
                .max_by(|&a, &b| (sign * left(a)).total_cmp(&(sign * left(b))))
                .filter(|&l| sign * left(l) > 0.0)
                .ok_or(Refused::NoSide)
        }
    }
}

#[cfg(test)]
mod tests;

/// The limb containing a skeleton joint, in order from trunk towards extremity.
/// Use this to validate a rig independently of a garment. Parents must form a forest.
pub fn limb_path(bones: &[Bone], joint: usize) -> Option<Vec<usize>> {
    if joint >= bones.len() {
        return None;
    }
    let tree = Tree::new(bones);
    tree.limb(joint).map(|first| tree.path(first))
}
