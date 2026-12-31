// SPDX-License-Identifier: GPL-3.0-or-later

//! Whole-opening dynamics in cylindrical material coordinates. Each row
//! carries mass, axial momentum and radial momentum per metre of circumference.
//! The angular shape comes from the fitted section. This reduction excludes
//! twist, inversion and local pinches (use Garment for those).
use super::{Knit, Profile, WearError, WearFit, WearPose};
use std::sync::Arc;

const DT: f32 = 1. / 120.;
const GRAVITY: f32 = 9.81;
const DRAG: f32 = 25.; // reciprocal seconds, same air and yarn damping as free grabs
const PITCH: f32 = 0.004; // rest row spacing, metres

// Order the rows so non-neighbours stay at least one layer apart.
// Adjacent samples share an edge and may lie on the same fold.
const CONTACT_STEP: f32 = 0.5;
const SWEEPS: usize = 8;
// Dampen alternating radial and axial corrections near a buckle.
const RELAX: f32 = 0.65;
const SPEED: f32 = 0.36; // nominal replay speed in metres per second
const HOLD: usize = 12; // let a held opening settle for 100 ms before publishing

#[derive(Clone, Copy, Default)]
struct Row {
    z: f32,
    r: f32,
    vz: f32,
    vr: f32,
    natural: f32,
    next: f32,
    target: [f32; 2],
    before: [f32; 2],
}

/// A stateful whole-opening pull on one binding. One tick is 1/120 s.
/// Draw the owner and any linked trim from the same clock.
pub struct WearMotion {
    pub(super) profile: Arc<Profile>,
    pub(super) knit: Knit,
    pub(super) end: f32,
    welt: f32,
    pitch: f32,
    limit: f32,
    rows: Vec<Row>,
    floor: Vec<f32>,
    touched: bool,
    pub(super) tail: super::trim::Pendulum,
}

// Reserve the upper 19% for the reinforced band and the lower fifth
// for the fixed foot. On short tubes share the remaining space.
pub(super) fn layout(length: f32, limit: f32, thick: f32) -> Option<(f32, f32, usize)> {
    let remaining = length - limit;
    let welt = (length * 0.19).min(remaining * 0.35);
    let end = length - (length * 0.2).min(remaining * 0.4);
    let span = end - welt;
    let capacity = ((span - limit) / (CONTACT_STEP * thick)).floor() as usize;
    if capacity < 2 {
        return None;
    }
    let n = ((span / PITCH).ceil() as usize).max(2).min(capacity);
    Some((welt, end, n))
}

impl WearFit {
    /// Start at the authored pose. The stroke limit reserves room for the
    /// reinforced opening, the lower anchor and the stacked fabric layers.
    pub fn motion(&self, knit: Knit, limit: f32) -> Result<WearMotion, WearError> {
        if !knit.valid() || !self.accepts(limit) {
            return Err(WearError::Input);
        }
        let profile = &self.profile;
        let (welt, end, n) = layout(profile.length, limit, knit.thick).ok_or(WearError::Input)?;
        let span = end - welt;
        let pitch = span / n as f32;
        let count = (profile.length / PITCH).ceil() as usize;
        let floor = (0..=count).map(|i| profile.floor(profile.length * i as f32 / count as f32).mean()).collect();
        let mut rows: Vec<Row> = (0..=n)
            .map(|i| {
                let z = welt + pitch * i as f32;
                let r = profile.floor(z).mean();
                Row { z, r, natural: r / (1. + knit.worn_round), ..Row::default() }
            })
            .collect();
        for i in 0..n {
            rows[i].next = pitch.hypot(rows[i].r - rows[i + 1].r) / (1. + knit.worn_along);
        }
        Ok(WearMotion {
            profile: profile.clone(),
            knit,
            end,
            welt,
            pitch,
            limit,
            rows,
            floor,
            touched: false,
            tail: Default::default(),
        })
    }
}

fn tension(k: f32, cubic: f32, e: f32) -> (f32, f32) {
    let extra = cubic * e.max(0.).powi(2);
    ((k + extra) * e, k + 3. * extra)
}

impl WearMotion {
    /// Current axial excursion in metres. After release the opening can
    /// recover or continue slipping independently of the original request.
    pub fn travel(&self) -> f32 {
        self.rows[0].z - self.welt
    }

    /// Whether a surface uses this exact contact profile and rest geometry.
    pub fn supports(&self, fit: &WearFit) -> bool {
        Arc::ptr_eq(&self.profile, &fit.profile)
    }

    /// Sample a surface bound to this motion, without advancing it.
    pub fn sample(&self, fit: &WearFit) -> Result<WearPose, WearError> {
        if !self.supports(fit) {
            return Err(WearError::Detached);
        }
        fit.project(self)
    }

    pub(super) fn replay(&mut self, travel: f32) -> Result<(), WearError> {
        if travel == 0. {
            return Ok(());
        }
        let ticks = (travel / (DT * SPEED)).ceil() as usize;
        for i in 1..=ticks {
            self.tick(Some(travel * (i as f32 / ticks as f32)))?
        }
        for _ in 0..HOLD {
            self.tick(Some(travel))?
        }
        Ok(())
    }

    fn radius(&self, z: f32) -> f32 {
        let last = self.floor.len() - 1;
        let f = (z / self.profile.length).clamp(0., 1.) * last as f32;
        let i = (f as usize).min(last - 1);
        self.floor[i] + (self.floor[i + 1] - self.floor[i]) * (f - i as f32)
    }

    /// Drive the reinforced opening to an absolute distance in metres or
    /// release it with None. Invalid input leaves the clock unchanged.
    pub fn tick(&mut self, held: Option<f32>) -> Result<(), WearError> {
        if held.is_some_and(|x| !(0. ..=self.limit).contains(&x)) {
            return Err(WearError::Input);
        }
        if !self.touched && held.unwrap_or(0.) == 0. {
            return Ok(());
        }
        self.touched = true;
        let last = self.rows.len() - 1;
        let damping = (-DRAG * DT).exp();
        let old = self.rows[0].r;
        for row in &mut self.rows[..last] {
            row.before = [row.z, row.r];
            row.target = [row.z + DT * (damping * row.vz + GRAVITY * DT), row.r + DT * damping * row.vr];
        }
        if let Some(travel) = held {
            let z = self.welt + travel;
            self.rows[0].z = z;
            self.rows[0].r = self.radius(z);
        }
        let start = usize::from(held.is_some());
        // Axial order restricts folds to the outside of the limb. A forward
        // contact pass prevents a fast hand tunnelling through sleeping rows.
        for i in 1..last {
            self.rows[i].z = self.rows[i].z.max(self.rows[i - 1].z + CONTACT_STEP * self.knit.thick);
        }
        for sweep in 0..SWEEPS {
            for j in start..last {
                let i = if sweep % 2 == 0 { j } else { last - 1 - (j - start) };
                self.solve(i);
            }
        }
        for row in &mut self.rows[..last] {
            row.vz = (row.z - row.before[0]) / DT;
            row.vr = (row.r - row.before[1]) / DT;
        }
        self.tail.step(self.rows[0].r - old, DT, self.knit);
        Ok(())
    }

    // One implicit local relaxation of inertia, hoop pressure, axial
    // stretch, curvature and unilateral contact. Forces are N/m of width.
    fn solve(&mut self, i: usize) {
        let k = self.knit;
        let p = self.rows[i];
        let last = self.rows.len() - 1;
        let inertia = k.weight * self.pitch / (DT * DT);
        let mut fz = inertia * (p.target[0] - p.z);
        let mut fr = inertia * (p.target[1] - p.r);
        let mut hz = inertia;
        let mut hr = inertia;
        let (hoop, stiff) = tension(k.round, k.stiffens, p.r / p.natural - 1.);
        fr -= hoop * self.pitch / p.natural;
        hr += stiff * self.pitch / p.natural.powi(2);
        for j in i.saturating_sub(1)..=i + 1 {
            if i == j {
                continue;
            }
            let q = self.rows[j];
            let dz = q.z - p.z;
            let dr = q.r - p.r;
            let len = dz.hypot(dr).max(1e-7);
            let rest = self.rows[i.min(j)].next;
            let (force, stiff) = tension(k.along, k.stiffens, len / rest - 1.);
            let (a, b) = (dz / len, dr / len);
            fz += force * a;
            fr += force * b;
            hz += stiff / rest * a * a + force.max(0.) / len * b * b;
            hr += stiff / rest * b * b + force.max(0.) / len * a * a;
        }
        let bend = k.bend / self.pitch.powi(3);
        for j in i.saturating_sub(1).max(1)..=(i + 1).min(last - 1) {
            let d = if j == i { -2. } else { 1. };
            fr -= bend * d * (self.rows[j - 1].r - 2. * self.rows[j].r + self.rows[j + 1].r);
            hr += bend * d * d;
        }
        let floor = self.radius(p.z);
        let normal = (-fr + (floor - p.r) * hr).max(0.);
        // Cancel the force needed to leave the last contact point up to
        // the static limit. Beyond breakaway use the sliding coefficient.
        let shear = fz + hz * (p.z - p.before[0]);
        fz -= if shear.abs() <= normal * k.grip { shear } else { normal * k.slip.min(k.grip) * shear.signum() };
        let low = if i == 0 { self.welt } else { self.rows[i - 1].z + CONTACT_STEP * k.thick };
        let high =
            (self.rows[i + 1].z - CONTACT_STEP * k.thick).min(if i == 0 { self.welt + self.limit } else { self.end });
        let z = (p.z + RELAX * fz / hz).clamp(low, high.max(low));
        let r = (p.r + RELAX * fr / hr).max(self.radius(z));
        self.rows[i].z = z;
        self.rows[i].r = r;
    }

    // Low-pass the solved displacements in material space before sampling
    // a coarser triangle mesh. Never feed projected data back into physics.
    pub(super) fn surface(&self) -> Surface<'_> {
        let width = (self.profile.span / self.pitch).ceil().max(2.) as usize;
        let last = self.rows.len() - 1;
        let width = width.min(last);
        let values = (0..=last)
            .map(|i| {
                // Reflect the material coordinates about each endpoint. A
                // positive filter then preserves order and both exact anchors.
                let mut weight = 0.;
                let mut depth = 0.;
                let mut lift = 0.;
                for j in i..=i + 2 * width {
                    let w = (width + 1 - j.abs_diff(i + width)) as f32;
                    weight += w;
                    if j < width {
                        depth += w * (2. * self.rows[0].z - self.rows[width - j].z);
                    } else if j > last + width {
                        depth += w * (2. * self.end - self.rows[2 * last + width - j].z);
                    } else {
                        let row = self.rows[j - width];
                        depth += w * row.z;
                        lift += w * (row.r - self.radius(row.z)).max(0.);
                    }
                }
                [depth / weight, lift / weight]
            })
            .collect();
        Surface { motion: self, values }
    }
}

pub(super) struct Surface<'a> {
    pub motion: &'a WearMotion,
    values: Vec<[f32; 2]>,
}

impl Surface<'_> {
    pub fn map(&self, d: f32) -> (f32, f32) {
        let m = self.motion;
        if !m.touched || d >= m.end {
            return (d, 0.);
        }
        if d <= m.welt {
            return (d + m.travel(), 0.);
        }
        let u = (d - m.welt) / m.pitch;
        let i = (u as usize).min(self.values.len() - 2);
        let t = (u - i as f32).min(1.);
        let (a, b) = (self.values[i], self.values[i + 1]);
        let edge = u.min(self.values.len() as f32 - 1. - u).clamp(0., 1.);
        (a[0] * (1. - t) + b[0] * t, edge * (a[1] * (1. - t) + b[1] * t))
    }
}
