// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! Move a chain of elastic knit bands along a limb with sliding friction and recovery.
//! Distances are in metres from the upper end of the limb.

/// How a fabric moves along a limb; lengths in metres, rates in hertz, accelerations in metres a second squared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knit {
    /// How far past its rest a link stretches, as a share of it.
    pub stretch: f64,
    /// How stiff a link is within that.
    pub link: f64,
    /// How fast the fabric draws itself back to its worn place, and the share of critical damping it does it with.
    pub recover: f64,
    pub damp: f64,
    /// The push a band at rest holds against, and the one it slides against.
    pub grip: f64,
    pub slip: f64,
    /// How tall a gathered band is.
    pub pitch: f64,
    /// The fastest a hand moves the opening, in metres a second.
    pub hand: f64,
}

/// Knit as a stocking is.
pub const KNIT: Knit =
    Knit { stretch: 0.5, link: 55.0, recover: 9.0, damp: 0.22, grip: 14.0, slip: 6.0, pitch: 0.002, hand: 2.5 };

impl Knit {
    /// The place nearest `to` a hand takes `band` to: never above where `rest` wears it, nor past what the bands below
    /// it leave once gathered.
    pub(crate) fn reached(&self, rest: &[f64], band: usize, to: f64) -> f64 {
        let last = rest.len() - 1;
        to.min(rest[last] - (last - band) as f64 * self.pitch).max(rest[band])
    }
}

// Below a pixel at any distance a character is drawn from.
const STILL: f64 = 1e-4;
const SWEEPS: usize = 8;
const HOLD_TOLERANCE: f64 = STILL * 0.1;
const SETTLE_SPEED_MPS: f64 = 2e-2;
const GRIP_SPACING_RATIO: f64 = 1.2;
const SLIP_SPEED_MPS: f64 = 1e-3;

/// The bands' places and speeds, and where the hand holds the opening.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    at: Vec<f64>,
    speed: Vec<f64>,
    hand: f64,
    before: Vec<f64>,
    settled: bool,
    left: bool,
    pinch: Option<Pinch>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Pinch {
    band: usize,
    to: f64,
}

impl Chain {
    /// The bands standing where `rest` wears them. Use a strictly increasing finite array in metres
    /// with at least two bands. Pass the same array to every subsequent step and settle call.
    pub fn worn(rest: &[f64]) -> Chain {
        Chain {
            at: rest.to_vec(),
            speed: vec![0.0; rest.len()],
            hand: rest.first().copied().unwrap_or_default(),
            before: rest.to_vec(),
            settled: true,
            left: false,
            pinch: None,
        }
    }

    /// The bands' places.
    pub fn places(&self) -> &[f64] {
        &self.at
    }

    /// Whether nothing moves and the hand is where it was asked to be.
    pub fn settled(&self) -> bool {
        self.settled
    }

    /// Every band where a hand that has long held the opening at `to` leaves it: gathered ahead of it at the pitch, worn
    /// past the gather. Fabric fingers hold, or left, stays as it lies while the hand is asked nowhere else.
    pub fn settle(&mut self, knit: &Knit, rest: &[f64], to: f64) {
        if self.pinch.is_some() || self.lies(to) {
            return;
        }
        self.left = false;
        let mut least = f64::NEG_INFINITY;
        self.hand = to;
        for (i, (at, &worn)) in self.at.iter_mut().zip(rest).enumerate() {
            *at = worn.max(if i == 0 { to } else { least });
            least = *at + knit.pitch;
        }
        self.speed.iter_mut().for_each(|s| *s = 0.0);
        self.settled = true;
    }

    /// Whether a push of `pull` along the limb, or a hand asked to be at `to`, moves it.
    pub fn wakes(&self, knit: &Knit, to: f64, pull: f64) -> bool {
        !self.lies(to)
            && (!self.settled || self.pinch.is_some() || (to - self.hand).abs() > STILL || pull.abs() > knit.grip)
    }

    fn lies(&self, to: f64) -> bool {
        self.left && self.pinch.is_none() && (to - self.hand).abs() <= STILL
    }

    /// Fingers holding `band` at `to`, or as near it as the band goes; the hand on the opening lets go while they hold.
    pub fn pinch(&mut self, band: usize, to: f64) {
        if !to.is_finite() {
            return;
        }
        self.pinch = (band < self.at.len()).then_some(Pinch { band, to });
        self.settled = false;
    }

    /// The band fingers hold and where they draw it, none while nothing is pinched.
    pub fn pinched(&self) -> Option<(usize, f64)> {
        self.pinch.map(|p| (p.band, p.to))
    }

    /// The fingers opened: every band lies where they left it until the hand is asked elsewhere, and the opening's place
    /// is given; none where nothing was pinched.
    pub fn let_go(&mut self) -> Option<f64> {
        self.pinch.take()?;
        self.speed.iter_mut().for_each(|s| *s = 0.0);
        self.hand = self.at.first().copied().unwrap_or_default();
        (self.settled, self.left) = (true, true);
        Some(self.hand)
    }

    /// One step of `h` seconds: the hand toward `to`, the fabric pushed along the limb at `pull`, bands `tall` at rest.
    pub fn step(&mut self, knit: &Knit, rest: &[f64], tall: f64, (to, pull): (f64, f64), h: f64) {
        let n = rest.len();
        if n < 2 || !h.is_finite() || h <= 0.0 || self.lies(to) {
            return;
        }
        if let Some(p) = self.pinch {
            return self.drawn(knit, rest, tall, p);
        }
        self.left = false;
        self.hand += (to - self.hand).clamp(-knit.hand * h, knit.hand * h);
        let held = self.hand > rest[0] + HOLD_TOLERANCE;
        let turn = std::f64::consts::TAU * knit.recover;
        self.before.copy_from_slice(&self.at);
        for (i, &worn) in rest.iter().enumerate() {
            let off = self.at[i] - worn;
            let speed = (self.speed[i] + h * (pull - turn * turn * off))
                / (1.0 + 2.0 * knit.damp * turn * h + (turn * h).powi(2));
            let home = !held && off.abs() < STILL && self.speed[i].abs() < SETTLE_SPEED_MPS && pull.abs() < knit.grip;
            self.at[i] = if home { worn } else { self.before[i] + speed * h };
        }
        self.linked(knit, tall, held, rest[n - 1], h);
        if held {
            self.gripped(knit, h);
            self.at[0] = self.at[0].max(self.hand);
        }
        let mut most = 0.0_f64;
        for i in 1..n {
            self.at[i] = self.at[i].max(self.at[i - 1] + knit.pitch);
        }
        for i in 0..n {
            self.speed[i] = (self.at[i] - self.before[i]) / h;
            most = most.max(self.speed[i].abs());
        }
        self.settled = (to - self.hand).abs() < STILL && most < STILL && pull.abs() <= knit.grip;
        if self.settled {
            self.speed.iter_mut().for_each(|s| *s = 0.0);
            if !held {
                self.at.copy_from_slice(rest);
            }
        }
    }

    fn drawn(&mut self, knit: &Knit, rest: &[f64], tall: f64, Pinch { band, to }: Pinch) {
        let off = self.at[band] - rest[band];
        let by = knit.reached(rest, band, to) - self.at[band];
        if by < 0.0 {
            for (at, &worn) in self.at.iter_mut().zip(rest) {
                *at = if *at - worn > off { *at + by } else { worn + (*at - worn) * (1.0 + by / off) };
            }
        } else {
            self.at[band] += by;
            for i in (0..band).rev() {
                self.at[i] = self.at[i].max(self.at[i + 1] - tall * (1.0 + knit.stretch));
            }
            for i in band + 1..self.at.len() {
                self.at[i] = self.at[i].max(self.at[i - 1] + knit.pitch);
            }
        }
        self.hand = self.at[0];
    }

    fn linked(&mut self, knit: &Knit, tall: f64, held: bool, end: f64, h: f64) {
        let n = self.at.len();
        let (most, soft) = (tall * (1.0 + knit.stretch), 1.0 / (std::f64::consts::TAU * knit.link * h).powi(2));
        for _ in 0..SWEEPS {
            if held {
                self.at[0] = self.at[0].max(self.hand);
            }
            for i in 0..n - 1 {
                let gap = self.at[i + 1] - self.at[i];
                let off = match gap {
                    g if g < knit.pitch => g - knit.pitch,
                    g if g > most => g - most,
                    g if g > tall => (g - tall) / (1.0 + soft),
                    _ => 0.0,
                };
                let upper = match i {
                    0 if held && self.at[0] <= self.hand => 0.0,
                    i if i + 2 == n => 1.0,
                    _ => 0.5,
                };
                self.at[i] += off * upper;
                self.at[i + 1] -= off * (1.0 - upper);
            }
            self.at[n - 1] = end;
        }
    }

    fn gripped(&mut self, knit: &Knit, h: f64) {
        for i in 1..self.at.len() - 1 {
            if self.before[i] - self.before[i - 1] < knit.pitch * GRIP_SPACING_RATIO {
                continue;
            }
            let moved = self.at[i] - self.before[i];
            let most = if self.speed[i].abs() < SLIP_SPEED_MPS { knit.grip } else { knit.slip } * h * h;
            self.at[i] = self.before[i] + moved - moved.clamp(-most, most);
        }
    }
}

#[cfg(test)]
#[path = "knit_tests.rs"]
mod tests;
