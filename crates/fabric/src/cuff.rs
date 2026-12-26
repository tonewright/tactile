// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! A reduced model for a turning edge. Only the sectors inside the fingertip
//! follow the drag. The remaining sectors transfer tension to their neighbours.
//! The full cloth still solves stretch, contact and bending at every active row.

use crate::knit::Knit;
use crate::limb::P;
use contour_math::single::{norm, sub};

/// Samples of a deformable support at equally spaced turns around the fitted
/// limb, starting at turn zero. Both lengths are metres. Positive depth moves
/// the contact surface inward along the outward normal.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Indent {
    pub down: f32,
    pub depth: f32,
}

impl Indent {
    /// Signed indentation in metres. A small negative shoulder models tissue
    /// displaced on either side of the loaded band. Subtract along the normal.
    pub fn at(samples: &[Self], turn: f32, down: f32) -> f32 {
        if samples.is_empty() {
            return 0.;
        }
        let x = turn.rem_euclid(1.) * samples.len() as f32;
        let i = x as usize % samples.len();
        let a = samples[i];
        let b = samples[(i + 1) % samples.len()];
        let u = x.fract();
        let centre = a.down + u * (b.down - a.down);
        let z = (down - centre) / 0.045;
        if z.abs() >= 1. {
            return 0.;
        }
        let q = z * z;
        (a.depth + u * (b.depth - a.depth)) * (1. - 5. * q) * (1. - q).powi(3)
    }
}

#[derive(Clone, Debug)]
struct Sector {
    width: f32,
    held: bool,
    feed: f32,
    speed: f32,
    previous: f32,
    load: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct Roll {
    rim: Vec<Sector>,
    pub indent: Vec<Indent>,
    stiffness: f32,
    core_squared: f32,
    pitch: f32,
    wave: f32,
    friction: f32,
    reaction: Vec<f32>,
}

impl Roll {
    pub fn new(rim: &[P], knit: &Knit, soft: bool, points: usize) -> Self {
        let tension = (knit.round * knit.worn_round).max(1.);
        let core = (3.5 * (knit.bend / tension).sqrt()).clamp(0.0045, 0.009);
        let n = rim.len();
        let sectors = rim
            .iter()
            .enumerate()
            .map(|(i, &point)| Sector {
                width: norm(sub(point, rim[(i + 1) % n])).max(0.002),
                held: false,
                previous: 0.,
                feed: 0.,
                speed: 0.,
                load: 0.,
            })
            .collect();
        Self {
            reaction: if soft { vec![0.; points] } else { Vec::new() },
            rim: sectors,
            indent: if soft { vec![Indent::default(); n] } else { Vec::new() },
            stiffness: 0.,
            core_squared: core * core,
            pitch: knit.thick * 1.3 / std::f32::consts::PI,
            // Effective wave speed of the wound edge, including drag from
            // adjacent rows. Friction can arrest a partial turn.
            wave: (0.068 * (tension / knit.weight).sqrt()).clamp(0.45, 1.8),
            friction: 3. * knit.grip,
        }
    }

    pub fn split(&mut self) {
        if !self.indent.is_empty() {
            self.reaction.push(0.);
        }
    }

    pub fn grip(&mut self, sectors: impl Iterator<Item = u32>, holds: f32) -> f32 {
        let mut feed = 0.;
        let mut held = 0;
        self.stiffness = 140. * (holds / 12.).min(1.);
        for s in &mut self.rim {
            s.held = false;
            s.speed = 0.;
        }
        for sector in sectors {
            let s = &mut self.rim[(sector / 2) as usize];
            if !s.held {
                s.held = true;
                feed += s.feed;
                held += 1;
            }
        }
        feed / held.max(1) as f32
    }

    pub fn advance(&mut self, travel: f32, h: f32, reach: f32) {
        for s in &mut self.rim {
            s.previous = s.feed;
        }
        let n = self.rim.len();
        // Keep a wave step shorter than the narrowest sector. The cap bounds
        // work even for very fine custom grids and large offline time steps.
        let width = self.rim.iter().map(|s| s.width).fold(f32::MAX, f32::min);
        let steps = (self.wave * h / (0.75 * width)).ceil().clamp(1., 12.) as usize;
        let dt = (h / steps as f32).min(0.75 * width / self.wave);
        for _ in 0..steps {
            for i in 0..n {
                let left = &self.rim[(i + n - 1) % n];
                let right = &self.rim[(i + 1) % n];
                let s = &self.rim[i];
                let force = (right.feed - s.feed) / s.width + (left.feed - s.feed) / left.width;
                let accel = self.wave * self.wave * 2. * force / (s.width + left.width);
                let drag = self.friction * (1. + 0.4 * s.load / (s.load + 24. * s.width));
                let v = (s.speed + dt * accel) / (1. + 24. * dt);
                self.rim[i].speed = (v.abs() - drag * dt).max(0.).copysign(v).clamp(-0.48, 0.48);
            }
            for s in &mut self.rim {
                if s.held {
                    s.feed = travel;
                    s.speed = 0.;
                } else {
                    s.feed = (s.feed + dt * s.speed).clamp(0., reach.max(0.));
                }
            }
        }
    }

    // Staggered rows in the material grid sit halfway between sectors.
    pub fn feed(&self, sector: u32) -> f32 {
        let n = self.rim.len();
        let i = (sector / 2) as usize;
        let a = self.rim[i].feed;
        if sector & 1 == 0 {
            a
        } else {
            0.5 * (a + self.rim[(i + 1) % n].feed)
        }
    }

    pub fn wake(&self, sector: u32, depth: f32) -> bool {
        let s = &self.rim[(sector / 2) as usize];
        depth <= s.feed.max(s.previous) + 0.012 && (s.feed > 0. || s.previous > 0.)
    }

    // Walk from the moving tangent toward the original free edge.
    pub fn guide(&self, fed: f32, depth: f32) -> Option<(f32, f32, f32)> {
        if depth >= fed {
            return None;
        }
        let radius = |length| f32::sqrt(self.core_squared + self.pitch * length);
        let outer = radius(fed);
        let r = radius(depth);
        let angle = 2. * (fed - depth) / (outer + r);
        let (sin, cos) = (angle - 0.10 * (2. * angle).sin()).sin_cos();
        Some((fed - 1.12 * r * sin, 0.76 * (outer - r * cos), self.stiffness))
    }

    // Integrate normal reactions in the turned material into a line load.
    pub fn press(&mut self, v: usize, sector: u32, depth: f32, force: f32) {
        if self.indent.is_empty() {
            return;
        }
        let force = if depth <= self.feed(sector) + 0.009 { force } else { 0. };
        // A sleeping point still exerts its last force. Apply only changes
        // to the sector sum when a contact wakes, slides or lifts off.
        let i = (sector / 2) as usize;
        let delta = force - std::mem::replace(&mut self.reaction[v], force);
        self.rim[i].load = (self.rim[i].load + delta).max(0.);
    }

    pub fn compress(&mut self, edge: &[[f32; 2]], h: f32) {
        let n = self.indent.len();
        let relax = h / (0.035 + h);
        for (i, sample) in self.indent.iter_mut().enumerate() {
            let s = &self.rim[i];
            let line = |j: usize| self.rim[j].load / self.rim[j].width;
            let load = 0.5 * line(i) + 0.25 * (line((i + n - 1) % n) + line((i + 1) % n));
            let amount = 0.0045 * load / (load + 24.) * (s.feed / 0.025).min(1.);
            sample.down = edge[i][0] + s.feed;
            sample.depth += relax * (amount - sample.depth);
        }
    }
}
