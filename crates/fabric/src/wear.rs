// SPDX-License-Identifier: GPL-3.0-or-later

//! Prescribed whole-cuff travel. Unlike a free grab, the opening has an
//! absolute destination and must replay identically without a time history.
mod profile;
#[cfg(test)]
mod tests;

use crate::limb::P;
use crate::{Knit, Lies};
use profile::Profile;
use std::{f32::consts::TAU, sync::Arc};

/// Why an upright cuff or a decoration cannot follow the prescribed motion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WearError {
    /// Missing or invalid geometry.
    Geometry,
    /// Insufficient closed sections along the upright limb.
    NotTube,
    /// The proposed detail does not lie on this cuff.
    Detached,
    /// The garment exceeds the section sampling budget.
    Budget,
    /// Invalid travel or knit parameters.
    Input,
}

/// An immutable binding to an upright, Z-up tube, measured in metres.
/// Bind once for a rest shape. A different shape needs a new binding.
pub struct WearFit {
    profile: Arc<Profile>,
    points: Vec<Anchor>,
}

/// The original vertex order and maximum tensile strain of a prescribed pose.
pub struct WearPose {
    /// Positions and rotations, one per bound vertex.
    pub points: Vec<Lies>,
    /// Peak positive extension, including the knit's initial tension.
    pub strain: f32,
}

struct Anchor {
    point: P,
    depth: f32,
    radial: [f32; 2],
    turn: f32,
    offset: f32,
}

const IDENTITY: [P; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
const DETAIL_REACH: f32 = 0.024; // allowance in metres for raised embroidery and eyelets
const ANCHOR_GAP: f32 = 0.003; // at least one seam must meet the shell within 3 mm
const FOLD_PITCH: f32 = 0.055; // metres of rest fabric per ridge
const CONTACT_RAMP: f32 = 0.018; // introduce the contact allowance over 18 mm of travel
const CLEARANCE: f32 = 0.0015; // keep the chords of the rendered mesh outside the sampled shell

impl WearFit {
    /// Sample a fitted garment using its original triangle indices.
    pub fn new(points: &[P], faces: &[[u32; 3]]) -> Result<Self, WearError> {
        let profile = Arc::new(Profile::new(points, faces)?);
        Self::bind(profile, points)
    }

    fn bind(profile: Arc<Profile>, points: &[P]) -> Result<Self, WearError> {
        let points = points
            .iter()
            .map(|&point| {
                let depth = profile.top - point[2];
                let sample = profile.sample(depth);
                let x = point[0] - sample.centre[0];
                let y = point[1] - sample.centre[1];
                let radius = x.hypot(y);
                if !radius.is_finite() || !depth.is_finite() {
                    return Err(WearError::Geometry);
                }
                let angle = y.atan2(x);
                let turn = (angle / TAU).rem_euclid(1.);
                let (s, c) = angle.sin_cos();
                Ok(Anchor { point, depth, radial: [c, s], turn, offset: radius - sample.reach(turn) })
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { profile, points })
    }

    /// Bind an explicitly associated cuff detail to this same material field.
    /// A remote piece, a full second garment or an unsupported span must not
    /// be pulled onto the limb just because it shares a control.
    pub fn trim(&self, points: &[P]) -> Result<Self, WearError> {
        if points.is_empty() {
            return Err(WearError::Geometry);
        }
        let detail = Self::bind(self.profile.clone(), points)?;
        if !detail.points.iter().any(|a| a.offset.abs() <= ANCHOR_GAP)
            || detail
                .points
                .iter()
                .any(|a| a.depth < -CLEARANCE || a.depth > self.profile.length * 0.25 || a.offset.abs() > DETAIL_REACH)
        {
            return Err(WearError::Detached);
        }
        Ok(detail)
    }

    /// Whether this travel in metres leaves room for a pinned lower edge.
    /// Hosts can check a measured edit without materialising a pose.
    pub fn accepts(&self, travel: f32) -> bool {
        (0.0..self.profile.length).contains(&travel)
    }

    /// Set travel in metres without accumulating previous deformations.
    /// Excess length gathers below the welt. The lower fifth remains anchored
    /// on long garments so a foot cannot be dragged through the ankle.
    pub fn pose(&self, travel: f32, knit: Knit) -> Result<WearPose, WearError> {
        if !knit.valid() || !self.accepts(travel) {
            return Err(WearError::Input);
        }
        let guide = Guide::new(&self.profile, travel, knit);
        let mut strain = 0f32;
        let points = self
            .points
            .iter()
            .map(|p| {
                let (at, stretch) = guide.place(p, p.depth);
                strain = strain.max(stretch * (1. + knit.worn_round) - 1.);
                let turn = if travel == 0. || p.depth >= guide.end {
                    IDENTITY
                } else {
                    // Transport the authored frame by the change in meridian slope.
                    let h = 0.001;
                    let slope = |d: f32| {
                        let a = guide.profile.sample(d);
                        let b = guide.profile.sample(d + h);
                        let delta = (b.centre[0] - a.centre[0]) * p.radial[0]
                            + (b.centre[1] - a.centre[1]) * p.radial[1]
                            + b.reach(p.turn)
                            - a.reach(p.turn);
                        delta.atan2(h)
                    };
                    let before = slope(p.depth);
                    let b = guide.place(p, p.depth + h).0;
                    let dr = (b[0] - at[0]) * p.radial[0] + (b[1] - at[1]) * p.radial[1];
                    let dz = at[2] - b[2];
                    strain = strain.max(dr.hypot(dz) * before.cos() * (1. + knit.worn_along) / h - 1.);
                    let (s, c) = (dr.atan2(dz) - before).sin_cos();
                    let [x, y] = p.radial;
                    [
                        [1. + (c - 1.) * x * x, (c - 1.) * x * y, -s * x],
                        [(c - 1.) * x * y, 1. + (c - 1.) * y * y, -s * y],
                        [s * x, s * y, c],
                    ]
                };
                if !at.iter().chain(turn.iter().flatten()).all(|v| v.is_finite()) {
                    return Err(WearError::Input);
                }
                Ok(Lies { at, turn })
            })
            .collect::<Result<_, _>>()?;
        if !strain.is_finite() {
            return Err(WearError::Input);
        }
        Ok(WearPose { points, strain })
    }
}

struct Guide<'a> {
    profile: &'a Profile,
    travel: f32,
    welt: f32,
    end: f32,
    thickness: f32,
    gather: f32,
    ramp: f32,
    compression: f32,
}

impl<'a> Guide<'a> {
    fn new(profile: &'a Profile, travel: f32, knit: Knit) -> Self {
        let remaining = profile.length - travel;
        // Reserve space for both the authored edge and a monotone compression
        // interval even near the lower travel limit of a short sleeve.
        let welt = (profile.length * 0.19).min(remaining * 0.35);
        let end = profile.length - (profile.length * 0.2).min(remaining * 0.4);
        let compression = travel / (end - welt);
        // A trapezoidal strain profile eases both ends into the compressed
        // region. Limit its ramps so peak compression stays below one.
        let ramp = (0.5 * (1. - compression)).clamp(0., 0.18);
        Self {
            profile,
            travel,
            welt,
            end,
            thickness: knit.thick,
            gather: knit.grip.clamp(0.1, 1.),
            ramp,
            compression: compression / (1. - ramp),
        }
    }

    fn shift(&self, t: f32) -> f32 {
        // Integral of the remaining strain from this row to the anchor.
        let remaining = if t < self.ramp {
            1. - self.ramp - 0.5 * t * t / self.ramp
        } else if t > 1. - self.ramp {
            0.5 * (1. - t).powi(2) / self.ramp
        } else {
            1. - t - 0.5 * self.ramp
        };
        self.travel * (remaining / (1. - self.ramp))
    }

    fn place(&self, p: &Anchor, d: f32) -> (P, f32) {
        let from = self.profile.sample(d);
        let at_rest = from.reach(p.turn) + p.offset;
        let rest =
            [from.centre[0] + at_rest * p.radial[0], from.centre[1] + at_rest * p.radial[1], self.profile.top - d];
        if d >= self.end || self.travel == 0. {
            return (if d == p.depth { p.point } else { rest }, 1.);
        }
        let t = ((d - self.welt) / (self.end - self.welt)).clamp(0., 1.);
        let shift = self.shift(t);
        let to = self.profile.sample(d + shift);
        let reach = to.reach(p.turn);
        // Positive relief only. Conserve longitudinal order while allowing
        // the compressed material to fold outwards below the attached trim.
        let relief = if t == 0. {
            0.
        } else {
            // Stagger the ridges around a curved limb according to how far
            // the centreline moved along this ray. Seam duplicates agree.
            let bend = (to.centre[0] - from.centre[0]) * p.radial[0] + (to.centre[1] - from.centre[1]) * p.radial[1];
            let rise = ((d - self.welt) / FOLD_PITCH).min(1.);
            let phase = TAU * (d - self.welt) / FOLD_PITCH + rise * (bend / FOLD_PITCH).atan();
            self.thickness * (1. - phase.cos()) * self.compression * (1. + self.gather) * (-t * 3.).exp()
        };
        let blend = (shift / CONTACT_RAMP).min(1.);
        let offset = p.offset.max(-CLEARANCE * 0.5);
        let r = reach + offset + CLEARANCE + relief;
        let [x, y] = p.radial;
        let target = [to.centre[0] + r * x, to.centre[1] + r * y];
        let adjusted =
            [rest[0] + blend * (target[0] - rest[0]), rest[1] + blend * (target[1] - rest[1]), rest[2] - shift];
        (adjusted, reach / from.reach(p.turn))
    }
}
