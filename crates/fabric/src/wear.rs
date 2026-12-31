// SPDX-License-Identifier: GPL-3.0-or-later

//! Prescribed whole-cuff travel. Unlike a free grab, the opening has an
//! absolute destination and must replay identically without a time history.
mod motion;
mod profile;
mod trim;
mod upright;
pub use motion::WearMotion;
pub use upright::Upright;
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
    /// The detail is too far from the cuff or the surface belongs to another motion.
    Detached,
    /// Two candidate surfaces match the same garment.
    Ambiguous,
    /// The garment exceeds the section sampling budget.
    Budget,
    /// Another binding or motion still uses the support being changed.
    InUse,
    /// Invalid travel or knit parameters.
    Input,
}

impl std::fmt::Display for WearError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Geometry => "Missing or invalid mesh geometry.",
            Self::NotTube => "Insufficient upright tube sections.",
            Self::Detached => "Surface does not belong to this cuff.",
            Self::Ambiguous => "Multiple body surfaces match the garment.",
            Self::Budget => "Section sampling limit exceeded.",
            Self::InUse => "Bind the body before attaching trim or starting motion.",
            Self::Input => "Invalid travel or knit parameters.",
        })
    }
}

impl std::error::Error for WearError {}

/// A binding to an upright, Z-up tube, measured in metres.
/// Bind once for a rest shape. A different shape needs a new binding.
pub struct WearFit {
    profile: Arc<Profile>,
    points: Vec<Anchor>,
    pivot: Option<f32>,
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
const CONTACT_RAMP: f32 = 0.018; // introduce the contact allowance over 18 mm of travel
const CLEARANCE: f32 = 0.0015; // keep the chords of the rendered mesh outside the sampled shell

impl WearFit {
    /// Sample a fitted garment using its original triangle indices.
    pub fn new(points: &[P], faces: &[[u32; 3]]) -> Result<Self, WearError> {
        let profile = Arc::new(Profile::new(points, faces)?);
        Self::bind(profile, points)
    }

    /// Try a body mesh before binding trim. Return false for a surface
    /// without enough matching sections. Multiple matches are ambiguous.
    /// Returns [WearError::InUse] while trim or motion shares the support.
    pub fn bind_body(&mut self, points: &[P], faces: &[[u32; 3]]) -> Result<bool, WearError> {
        let profile = Arc::get_mut(&mut self.profile).ok_or(WearError::InUse)?;
        match profile.support(points, faces) {
            Ok(_) => Ok(true),
            Err(WearError::NotTube) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Whether a separate surface supplies the supported sections.
    pub fn has_body(&self) -> bool {
        self.profile.body_bound()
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
        Ok(Self { profile, points, pivot: None })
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

    /// Check the room needed for two free rows of this knit.
    pub fn accepts_knit(&self, travel: f32, knit: Knit) -> bool {
        knit.valid() && self.accepts(travel) && motion::layout(self.profile.length, travel, knit.thick).is_some()
    }

    /// Set travel in metres without accumulating previous deformations.
    /// Excess length gathers below the welt. The lower fifth remains anchored
    /// on long garments so a foot cannot be dragged through the ankle.
    pub fn pose(&self, travel: f32, knit: Knit) -> Result<WearPose, WearError> {
        self.held(travel, knit)?.sample(self)
    }

    /// Reproduce the measured pose and retain its state for a free release.
    pub fn held(&self, travel: f32, knit: Knit) -> Result<WearMotion, WearError> {
        let mut motion = self.motion(knit, travel)?;
        motion.replay(travel)?;
        Ok(motion)
    }

    fn project(&self, guide: &WearMotion) -> Result<WearPose, WearError> {
        let knit = guide.knit;
        let surface = guide.surface();
        let mut strain = 0f32;
        let points = self
            .points
            .iter()
            .map(|p| {
                let (at, stretch) = self.place(&surface, p, p.depth);
                strain = strain.max(stretch * (1. + knit.worn_round) - 1.);
                let turn = if at == p.point {
                    IDENTITY
                } else {
                    // Transport the authored frame by the change in meridian slope.
                    let h = self.profile.span;
                    let slope = |d: f32| {
                        let a = guide.profile.sample(d);
                        let b = guide.profile.sample(d + h);
                        let delta = (b.centre[0] - a.centre[0]) * p.radial[0]
                            + (b.centre[1] - a.centre[1]) * p.radial[1]
                            + b.reach(p.turn)
                            - a.reach(p.turn);
                        delta.atan2(h)
                    };
                    let before = slope(p.depth - h * 0.5);
                    let a = self.place(&surface, p, p.depth - h * 0.5).0;
                    let b = self.place(&surface, p, p.depth + h * 0.5).0;
                    let dr = (b[0] - a[0]) * p.radial[0] + (b[1] - a[1]) * p.radial[1];
                    let dz = a[2] - b[2];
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
    fn place(&self, guide: &motion::Surface<'_>, p: &Anchor, d: f32) -> (P, f32) {
        let (mut depth, mut lift) = guide.map(d);
        if let Some(pivot) = self.pivot {
            let [dz, dr] = guide.motion.tail.offset((d - pivot).max(0.));
            depth += dz;
            lift += dr;
        }
        let from = self.profile.sample(d);
        let rest_radius = from.reach(p.turn) + p.offset;
        let [x, y] = p.radial;
        let rest = if d == p.depth {
            p.point
        } else {
            [from.centre[0] + x * rest_radius, from.centre[1] + y * rest_radius, self.profile.top - d]
        };
        if d == depth && lift == 0. {
            return (rest, 1.);
        }
        let to = self.profile.floor(depth);
        let reach = to.reach(p.turn);
        let blend = ((depth - d).abs() / CONTACT_RAMP).min(1.);
        // The mesh spans chords of the body between contact samples.
        // Estimate sagitta over a knee-sized (40 mm) bend.
        let chord = if self.has_body() { self.profile.span.powi(2) / (8. * 0.040) } else { 0. };
        // Follow the support for the full axial step. Blending XY in world
        // space cuts through a bent knee while the clearance ramps up.
        let authored = rest_radius - self.profile.floor(d).reach(p.turn);
        let allowance = p.offset.max(-CLEARANCE * 0.5) + CLEARANCE + chord;
        let r = reach + authored + blend * (allowance - authored) + lift;
        let at = [to.centre[0] + r * x, to.centre[1] + r * y, self.profile.top - depth];
        (at, r / rest_radius.max(1e-6))
    }
}
