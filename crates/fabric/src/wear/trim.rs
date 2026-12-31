// SPDX-License-Identifier: GPL-3.0-or-later

//! A free end below a tied detail can swing away from the surface. Keep
//! the attachment and the crossing laces on the original material field.
use super::{Knit, WearError, WearFit, P};
use union_find::UnionFind;

impl WearFit {
    /// Bind an indexed decoration. Recognise a pair of pendant strips
    /// meeting at the same height under the crossing strands. When the
    /// topology is inconclusive keep the whole detail sewn.
    pub fn trim_mesh(&self, points: &[P], faces: &[[u32; 3]]) -> Result<Self, WearError> {
        let mut trim = self.trim(points)?;
        let mut groups = UnionFind::new(points.len());
        for &face in faces {
            let [a, b, c] = face.map(|v| v as usize);
            if [a, b, c].iter().any(|&v| v >= points.len()) {
                return Err(WearError::Geometry);
            }
            groups.join(a, b);
            groups.join(a, c);
        }
        let mut spans = vec![[f32::INFINITY, f32::NEG_INFINITY]; points.len()];
        let mut bottom = 0f32;
        for (p, i) in trim.points.iter().zip(groups.roots()) {
            let span = &mut spans[i];
            span[0] = span[0].min(p.depth);
            span[1] = span[1].max(p.depth);
            bottom = bottom.max(p.depth);
        }
        // A drop spans most of the lower third, starting below the centre
        // of the detail. Ignore short disconnected bevels at its tip.
        let top = trim.points.iter().map(|p| p.depth).fold(f32::INFINITY, f32::min);
        let height = bottom - top;
        let mut drops = spans.into_iter().filter(|&[a, b]| a > top + 0.5 * height && b - a > 0.25 * height);
        if let (Some(a), Some(b), None) = (drops.next(), drops.next(), drops.next()) {
            if (a[0] - b[0]).abs() <= super::ANCHOR_GAP {
                trim.pivot = Some(a[0].max(b[0]));
            }
        }
        Ok(trim)
    }
}

/// Small-angle hinge with gravity and bending restoring torque. Contact
/// prevents rotation into the supporting cloth.
#[derive(Default)]
pub(super) struct Pendulum {
    angle: f32,
    speed: f32,
    last_speed: f32,
}
impl Pendulum {
    pub fn step(&mut self, radial_step: f32, dt: f32, k: Knit) {
        const LENGTH: f32 = 0.035; // reference length for an unmeasured ribbon, metres
        const DAMPING: f32 = 12.; // per second
        let speed = radial_step / dt;
        let acceleration = (speed - self.last_speed) / dt;
        self.last_speed = speed;
        let spring = 9.81 / LENGTH + k.bend / (k.weight * LENGTH.powi(4));
        self.speed = (self.speed - dt * (acceleration / LENGTH + spring * self.angle)) / (1. + dt * DAMPING);
        let angle = self.angle + dt * self.speed;
        // Limit the small-angle approximation to 30 degrees.
        self.angle = angle.clamp(0., std::f32::consts::FRAC_PI_6);
        if angle != self.angle {
            self.speed = 0.;
        }
    }
    pub fn offset(&self, length: f32) -> [f32; 2] {
        let (s, c) = self.angle.sin_cos();
        [length * (c - 1.), length * s]
    }
}
