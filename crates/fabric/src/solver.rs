// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! Implicit steps of the fabric's energy, a point's own three by three solved at a time with its neighbours held (Chen,
//! Liu, Yang and Yuksel, *Vertex Block Descent*, 2024), from the hand down, so that a pull reaches the whole piece in a
//! sweep.

use crate::cuff::Roll;
use crate::Four;
use contour_math::single::{add, dot, norm, scale, sub};

use crate::knit::Knit;
use crate::layers::Layers;
use crate::limb::{Limb, P};
use crate::pinch::Pinch;
use crate::weave::Weave;

// How hard skin and fabric push back, in newtons a square metre for each metre pressed in, and how far skin shears
// before a grip on it is full.
const PUSH: f32 = 1.2e7;
const HOLD: f32 = 2.0e6;
// The first 30 mm of knit keep 40 percent of their length while there
// is room beyond the thickness of the gathered layers.
const CUFF: f32 = 0.03;
const CUFF_SHARE: f32 = 0.4;
const HAND: f32 = 400.0;
const ROLL_NORMAL_STIFFNESS_RATIO: f32 = 0.36;
const SLIP_SPEED_MPS: f32 = 0.002;
const GRAVITY: f32 = 9.81;
// What a knit's own rubbing and the air take of a point's speed, a share a second.
const DRAG: f32 = 25.0;
// A layer is looked for this far off, past what two cross of one another in a step.
const LOOK: f32 = 0.002;
const MEETS: f32 = 0.001;
const FITTED: f32 = 0.02;
// A point sleeps once it has moved slower than this for so many steps, in metres a second, and wakes those beside it
// where it moves faster than the second.
const SLOW: f32 = 0.006;
const WAKES: f32 = 0.03;
const STILL: u8 = 10;
// Fabric left alone takes a firmer hold the longer it lies, as friction at rest does: so many times a second, and after
// so many seconds it lies still.
const SETS: f32 = 8.0;
const SET: f32 = 1.5;
// A sweep that moves no point this far, in metres, is a step's last.
const DONE: f32 = 2e-5;
// A point is solved again in a step only where one its energy reads, or itself, has since moved this far.
const STIRS: f32 = 5e-6;
// With the edge home again hands smooth the rest up the limb, this fast in metres a second and this firmly, in newtons a
// square metre for each metre off, so many times firmer a second, until every point is so near where it was worn, in metres.
const SMOOTH: f32 = 0.8;
const FIRM: f32 = 1.5e6;
const FIRMS: f32 = 60.0;
const HOME: f32 = 5e-4;

/// How much work a frame's step does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effort {
    pub steps: u32,
    pub sweeps: u32,
}

/// What folds stockings to within what is seen of a whole solve, in a few milliseconds a frame.
pub const LIVE: Effort = Effort { steps: 2, sweeps: 10 };

/// A piece of fabric on its limb: where each point is, how fast it moves and where the skin has hold of it.
#[derive(Clone, Debug)]
pub struct Cloth {
    at: Vec<P>,
    speed: Vec<P>,
    before: Vec<P>,
    toward: Vec<P>,
    grip: Vec<P>,
    gripped: Vec<P>,
    ring: Vec<u32>,
    fit: Vec<f32>,
    down: Vec<f32>,
    held: Vec<bool>,
    sweep: Vec<[f32; 2]>,
    gather: f32,
    along: Vec<f32>,
    fixed: Vec<bool>,
    awake: Vec<bool>,
    hand: f32,
    rested: f32,
    layers: Layers,
    down_way: P,
    still: Vec<u8>,
    stirred: Vec<bool>,
    skin: Vec<Skin>,
    order: Vec<usize>,
    pinch: Option<Pinch>,
    hooked: f32,
    reach: f32,
    left: bool,
    local: bool,
    half: bool,
    pub(crate) roll: Option<Roll>,
    pub(crate) soft: bool,
    round: usize,
    // Half-column in the staggered material grid, inherited by split points.
    sector: Vec<u32>,
}

/// The points a hand holds; for each point, where on the limb the hand's sweep of it starts and how much limb is left past
/// that; and how short the hand gathers fabric, as a share of its length.
#[derive(Clone, Debug)]
pub(crate) struct Hand {
    pub(crate) held: Vec<bool>,
    pub(crate) sweep: Vec<[f32; 2]>,
    pub(crate) gather: f32,
}

/// The skin under a point as a step begins: its height over the skin and its way down the limb, each a plane.
#[derive(Clone, Copy, Debug, Default)]
struct Skin {
    normal: P,
    out: f32,
    way: P,
    down: f32,
    floor: f32,
    rub: f32,
    // These terms stay constant for every sweep of this substep.
    heavy: f32,
    target: f32,
    lift: f32,
    curl: f32,
}

#[derive(Clone, Copy)]
pub(crate) enum Grip {
    Local,
    Gather,
    Roll,
}

type Own = ([f32; 3], [f32; 6]);

fn pushed(own: &mut Own, way: P, by: f32, stiff: f32) {
    for (axis, component) in own.0.iter_mut().zip(way) {
        *axis += component * by;
    }
    stiffened(own, way, stiff);
}

fn stiffened((_, h): &mut Own, way: P, stiff: f32) {
    h[0] += stiff * way[0] * way[0];
    h[1] += stiff * way[0] * way[1];
    h[2] += stiff * way[0] * way[2];
    h[3] += stiff * way[1] * way[1];
    h[4] += stiff * way[1] * way[2];
    h[5] += stiff * way[2] * way[2];
}

fn dotted(a: &[Four; 3], b: &[Four; 3]) -> Four {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn turned(force: &mut [Four; 3], h: &mut [Four; 6], way: &[Four; 3], by: Four, stiff: Four) {
    let [x, y, z] = way.map(|way| stiff * way);
    for a in 0..3 {
        force[a] = force[a] + by * way[a];
    }
    let more = [x * way[0], x * way[1], x * way[2], y * way[1], y * way[2], z * way[2]];
    h.iter_mut().zip(more).for_each(|(h, more)| *h = *h + more);
}

fn solved((f, h): &Own) -> P {
    let [a, b, c, d, e, i] = *h;
    let (p, q, r) = (d * i - e * e, c * e - b * i, b * e - c * d);
    let det = a * p + b * q + c * r;
    if det.abs() < 1e-20 {
        return [0.0; 3];
    }
    let (s, t, u) = (a * i - c * c, b * c - a * e, a * d - b * b);
    [p * f[0] + q * f[1] + r * f[2], q * f[0] + s * f[1] + t * f[2], r * f[0] + t * f[1] + u * f[2]].map(|x| x / det)
}

impl Cloth {
    /// `weave` worn and at rest on `limb`, held and swept by `hand`, its points from `fixed` on never moving, gravity down
    /// `down`.
    pub fn new(weave: &Weave, limb: &Limb, knit: &Knit, (hand, fixed): (Hand, usize), down: P) -> Cloth {
        let n = weave.worn.len();
        let round = hand.held.iter().take_while(|&&v| v).count();
        let mut cloth = Cloth {
            at: weave.worn.clone(),
            speed: vec![[0.0; 3]; n],
            before: weave.worn.clone(),
            toward: weave.worn.clone(),
            grip: weave.worn.clone(),
            gripped: Vec::new(),
            ring: vec![0; n],
            fit: vec![0.0; n],
            down: vec![0.0; n],
            round,
            sector: (0..n).map(|v| (2 * (v % round) + ((v / round) & 1)) as u32).collect(),
            soft: false,
            held: hand.held,
            sweep: hand.sweep,
            gather: hand.gather,
            along: Vec::new(),
            fixed: (0..n).map(|v| v >= fixed).collect(),
            awake: vec![false; n],
            hand: 0.0,
            rested: 0.0,
            layers: Layers::default(),
            down_way: down,
            still: vec![STILL; n],
            stirred: vec![true; n],
            skin: vec![Skin::default(); n],
            order: Vec::new(),
            pinch: None,
            hooked: 0.0,
            reach: 0.0,
            left: false,
            local: false,
            half: false,
            roll: None,
        };
        let mut hint = 0;
        for v in 0..n {
            let on = limb.over(cloth.at[v], hint);
            hint = on.ring;
            (cloth.ring[v], cloth.down[v]) = (on.ring, on.down);
            let mut own = ([0.0; 3], [0.0; 6]);
            cloth.pulled(weave, knit, v, &mut own);
            let area = weave.area[v].max(1e-9);
            let inward = -dot(own.0, on.normal);
            cloth.fit[v] = on.out + inward.max(0.0) / (PUSH * area);
            let aside = add(own.0, scale(on.normal, inward));
            let most = knit.grip * inward.max(0.0);
            let by = norm(aside).min(most) / norm(aside).max(1e-12);
            cloth.grip[v] = sub(cloth.at[v], scale(aside, by / (HOLD * area)));
        }
        cloth.gripped = cloth.grip.clone();
        cloth.along = cloth.down.clone();
        cloth
    }

    pub(crate) fn held_points(&self) -> impl Iterator<Item = usize> + '_ {
        self.pinch.iter().flat_map(Pinch::points)
    }

    pub(crate) fn split(&mut self, v: usize, keep_new: bool, wake: &[usize]) {
        // Inherit velocities and contact state. The two new masses add up to the old one.
        macro_rules! copy_point {
            ($($field:ident),*) => { $(self.$field.push(self.$field[v]);)* };
        }
        copy_point!(
            at, speed, before, toward, grip, gripped, ring, fit, down, held, sweep, along, fixed, awake, still,
            stirred, skin, sector
        );
        if let Some(pinch) = &mut self.pinch {
            pinch.split(v, keep_new);
        }
        for &i in wake {
            self.still[i] = 0;
            self.awake[i] = !self.fixed[i];
        }
        self.layers.forget();
        if let Some(roll) = &mut self.roll {
            roll.split();
        }
        self.rested = 0.;
    }

    /// Where each point is.
    pub fn at(&self) -> &[P] {
        &self.at
    }

    /// The limb's ring a point is over.
    pub fn ring(&self, point: usize) -> u32 {
        self.ring[point]
    }

    pub(crate) fn contacts(&self) -> usize {
        self.layers.pairs.iter().filter(|pair| pair.on).count()
    }

    /// How many points move.
    pub fn moving(&self) -> usize {
        self.awake.iter().filter(|a| **a).count()
    }

    /// Fingers taking the fabric worn within `reach` of `centre`, holding `holds` newtons of it; ones that take its
    /// edge carry it no further than `most` down the limb. Whether they took any.
    pub fn pinch(
        &mut self,
        (weave, limb): (&Weave, &Limb),
        (centre, patch): (P, Option<[u32; 3]>),
        (reach, holds, knit): (f32, f32, &Knit),
        most: f32,
        mode: Grip,
    ) -> bool {
        if !centre.iter().all(|x| x.is_finite()) {
            return false;
        }
        let Some(mut pinch) = Pinch::new(
            (&weave.worn, &self.at, &self.held),
            centre,
            (reach, holds, knit.thick),
            limb,
            patch.map(|of| (&weave.near, of)),
        ) else {
            return false;
        };
        if matches!(mode, Grip::Roll) {
            // A second grip can land on the outside wrap while the original
            // rim is buried. Unturned material still needs to reach the rim.
            let wrapped = !pinch.hooks
                && self.roll.as_ref().is_some_and(|roll| {
                    pinch.points().any(|v| self.down[v] - self.sweep[v][0] < roll.feed(self.sector[v]))
                });
            if !pinch.hooks && !wrapped {
                return false;
            }
            let roll =
                self.roll.get_or_insert_with(|| Roll::new(&weave.worn[..self.round], knit, self.soft, self.at.len()));
            let contact = pinch.points().filter(|&v| wrapped || self.held[v]).map(|v| self.sector[v]);
            self.hand = roll.grip(contact, holds);
            pinch.hooks = true;
            pinch.start_roll();
            self.left = false;
        } else if matches!(mode, Grip::Gather) {
            self.roll = None;
        }
        self.half = false;
        self.local = matches!(mode, Grip::Local);
        if self.local {
            pinch.friction(knit.grip, knit.slip);
            pinch.hooks = false;
        }
        // The moving roll front wakes new rows as it reaches them.
        // Only a slider-linked gather needs the whole preload at once.
        if self.local || self.roll.is_some() {
            pinch.points().for_each(|v| {
                self.still[v] = 0;
                for &near in weave.near.at(v) {
                    self.still[near as usize] = 0;
                }
            });
        } else {
            self.still.fill(0);
        }
        self.pinch = Some(pinch);
        (self.hooked, self.reach) = (self.hand, most);
        self.rested = 0.0;
        true
    }

    pub fn slip(&self) -> Option<f32> {
        self.pinch.as_ref().map(Pinch::slip)
    }

    /// The fingertip moved by `by` since the last step.
    pub fn drag(&mut self, by: P) {
        if let Some(pinch) = &mut self.pinch {
            pinch.drag(by);
            // Preserve the sleep counter between halves of a continuous drag.
            // A new impulse must still wake any point that went to sleep.
            for v in pinch.points() {
                if !self.half || self.still[v] >= STILL {
                    self.still[v] = 0;
                }
            }
            self.rested = 0.0;
        }
    }

    /// The fingers opened, the fabric left where it lies and the hand on its edge where the edge now is: that place,
    /// down the limb from where it was worn, none where nothing was pinched.
    pub fn let_go(&mut self, limb: &Limb) -> Option<f32> {
        let pinch = self.pinch.take()?;
        self.left = true;
        self.half = false;
        // A patch can sleep under a stationary fingertip. Removing that constraint
        // changes its force balance even when the opening has not moved.
        self.rested = 0.0;
        pinch.points().for_each(|v| self.still[v] = 0);
        if pinch.hooks {
            if let Some(roll) = &self.roll {
                for (v, s) in self.still.iter_mut().enumerate() {
                    if roll.wake(self.sector[v], self.down[v] - self.sweep[v][0]) {
                        *s = 0;
                    }
                }
                if self.hand <= HOME {
                    self.left = false;
                    self.roll = None;
                    self.hand = 0.;
                }
            }
            return Some(self.hand);
        }
        let held: Vec<usize> = (0..self.at.len()).filter(|&v| self.held[v]).collect();
        let down = held.iter().map(|&v| limb.over(self.at[v], self.ring[v]).down - self.down[v]).sum::<f32>();
        self.hand = (down / held.len().max(1) as f32).clamp(0.0, self.reach.max(0.0));
        Some(self.hand)
    }

    fn homing(&self) -> bool {
        self.hand == 0.0 && !self.left && self.pinch.is_none()
    }

    fn hand_holds(&self) -> bool {
        self.pinch.as_ref().map_or(!(self.left && self.local), |pinch| pinch.hooks)
    }

    /// `seconds` on, the hand `travel` down the limb from where the fabric was worn.
    pub fn step(
        &mut self,
        (weave, limb, knit): (&Weave, &Limb, &Knit),
        travel: f32,
        seconds: f32,
        effort: Effort,
        fixed: bool,
    ) -> f32 {
        let by = self.pinch.as_mut().map_or([0.0; 3], |p| p.going(effort.steps));
        let travel = match &self.pinch {
            Some(pinch) if pinch.hooks => (self.hooked + pinch.travel(limb, by)).clamp(0.0, self.reach.max(0.0)),
            Some(_) => self.hand,
            None => travel,
        };
        if travel != self.hand {
            if self.pinch.is_none() {
                self.roll = None;
            }
            self.left = false;
        }
        if travel == 0.0 && self.homing() && self.worn(weave) {
            return 0.;
        }
        // The fitted local grip was calibrated with two substeps per
        // damping and damage sample. Keep that material clock even when
        // presenting each substep. Each new pinch starts a fresh pair.
        let paired = fixed && self.local && (self.pinch.is_some() || self.left);
        let second = paired && self.half;
        self.half = paired && !second;
        // A drag resets rested even between the two ticks.
        let rest = if !paired {
            seconds
        } else if second && self.rested > 0. {
            0.
        } else {
            2. * seconds
        };
        let damage = if !paired {
            seconds
        } else if second {
            2. * seconds
        } else {
            0.
        };
        if !second && self.pinch.is_none() && travel == self.hand && self.rested >= SET {
            self.stilled();
            return 0.;
        }
        let h = seconds / effort.steps as f32;
        let was = self.hand;
        self.rested = if travel == was { (self.rested + rest).min(SET) } else { 0.0 };
        if travel != was && self.roll.is_none() {
            for v in 0..self.at.len() {
                let wake = travel > was && self.along[v] < self.swept(v, travel) + knit.thick;
                if self.held[v] || wake {
                    self.still[v] = 0;
                }
            }
        }
        for k in 1..=effort.steps {
            self.hand = was + (travel - was) * k as f32 / effort.steps as f32;
            if self.homing() {
                self.still.fill(0);
            }
            if let Some(pinch) = &mut self.pinch {
                pinch.moved(limb, scale(by, 1.0 / effort.steps as f32), &self.ring);
            }
            self.substep(weave, limb, knit, h, effort.sweeps);
            if self.local || k == effort.steps {
                if let Some(pinch) = &mut self.pinch {
                    pinch.slid(&self.at, &self.awake);
                }
            }
        }
        damage
    }

    /// Whether it is worn again, each point then where it was made.
    fn worn(&mut self, weave: &Weave) -> bool {
        let home = self.rested >= SET || self.at.iter().zip(&weave.worn).all(|(a, b)| norm(sub(*a, *b)) < HOME);
        if home && self.still.iter().any(|s| *s < STILL) {
            self.at.copy_from_slice(&weave.worn);
            self.grip.copy_from_slice(&self.gripped);
            self.along.copy_from_slice(&self.down);
            self.layers.forget();
            self.stilled();
        }
        home
    }

    fn stilled(&mut self) {
        self.speed.fill([0.0; 3]);
        self.still.fill(STILL);
        self.awake.fill(false);
    }

    fn predict(&mut self, weave: &Weave, limb: &Limb, knit: &Knit, h: f32) {
        let n = self.at.len();
        for v in 0..n {
            self.awake[v] = self.still[v] < STILL && !self.fixed[v] && weave.area[v] > 0.0;
        }
        match self.homing() {
            true => self.layers.forget(),
            false => self.layers.find(weave, &self.at, (knit.thick + LOOK, knit.thick + MEETS), &self.awake),
        }
        self.before.copy_from_slice(&self.at);
        let hand = self.hand_holds() && self.roll.is_none();
        for v in (0..n).filter(|&v| self.awake[v]) {
            let on = limb.over(self.at[v], self.ring[v]);
            let rub = match ((self.held[v] && hand) || self.homing(), norm(self.speed[v]) > SLIP_SPEED_MPS) {
                (true, _) => 0.0,
                (_, false) => knit.grip,
                (_, true) => knit.slip,
            };
            let floor = self.fit[v] * (1.0 - (on.down - self.down[v]).abs() / FITTED).max(0.0);
            self.ring[v] = on.ring;
            let down = on.down - dot(on.way, self.at[v]);
            let mut target = if hand { self.swept(v, self.hand) - down } else { 0. };
            let (mut lift, mut curl) = (0., 0.);
            let dent = self.roll.as_ref().map_or(0., |roll| crate::Indent::at(&roll.indent, on.turn, on.down));
            if let Some(roll) = self.roll.as_ref().filter(|_| !self.left && !self.local) {
                let edge = self.sweep[v][0];
                let depth = (self.down[v] - edge).max(0.);
                let (along, height, k) = roll.guide(roll.feed(self.sector[v]), depth).unwrap_or((depth, 0., 0.));
                target = edge + along - down;
                lift = height - dent - on.out + dot(on.normal, self.at[v]);
                curl = k;
                if let Some(p) = &mut self.pinch {
                    if let Some(j) = p.of(v) {
                        let shift =
                            add(scale(on.way, edge + along - on.down), scale(on.normal, height - dent - on.out));
                        p.turn(j, add(self.at[v], shift));
                    }
                }
            }
            self.skin[v] = Skin {
                normal: on.normal,
                out: on.out - dot(on.normal, self.at[v]),
                way: on.way,
                down,
                heavy: weave.mass[v].max(1e-9) / (h * h),
                target,
                lift,
                curl,
                floor: floor - dent,
                rub,
            };
            self.toward[v] = add(self.at[v], scale(add(self.speed[v], scale(self.down_way, GRAVITY * h)), h));
            self.at[v] = add(self.at[v], scale(self.speed[v], h));
        }
    }

    fn substep(&mut self, weave: &Weave, limb: &Limb, knit: &Knit, h: f32, sweeps: u32) {
        if let Some(roll) = self.roll.as_mut().filter(|_| !self.left && !self.local) {
            roll.advance(self.hand, h, self.reach);
            for (v, still) in self.still.iter_mut().enumerate() {
                if roll.wake(self.sector[v], self.down[v] - self.sweep[v][0]) {
                    *still = 0;
                }
            }
        }
        self.predict(weave, limb, knit, h);
        let n = self.at.len();
        let mut awake = std::mem::take(&mut self.order);
        awake.clear();
        match &self.pinch {
            Some(pinch) => awake.extend(pinch.order.iter().filter(|&&v| self.awake[v])),
            None => awake.extend((0..n).filter(|&v| self.awake[v])),
        }
        self.stirred.fill(true);
        for _ in 0..sweeps {
            let mut most = 0.0f32;
            for &v in &awake {
                if !std::mem::take(&mut self.stirred[v]) {
                    continue;
                }
                let p = self.solve(weave, knit, v, h);
                let off = sub(p, self.at[v]);
                let gone = dot(off, off);
                most = most.max(gone);
                self.at[v] = p;
                if gone > STIRS * STIRS {
                    weave.bends.at(v).iter().for_each(|&(o, _)| self.stirred[o as usize] = true);
                    for touch in self.layers.at(v) {
                        touch.of.iter().for_each(|&o| self.stirred[o as usize] = true);
                    }
                }
            }
            if most < DONE * DONE {
                break;
            }
        }
        self.order = awake;
        for pair in self.layers.pairs.iter_mut().filter(|pair| pair.on) {
            let of = weave.patches[pair.patch as usize].of.map(|v| self.at[v as usize]);
            let on = self.at[pair.point as usize];
            let apart: P = std::array::from_fn(|i| on[i] - (0..3).map(|c| pair.share[c] * of[c][i]).sum::<f32>());
            let deep = (knit.thick - dot(apart, pair.normal)).clamp(0.0, 2.0 * knit.thick);
            let off = sub(apart, pair.was);
            let aside = add(pair.shear, sub(off, scale(pair.normal, dot(off, pair.normal))));
            pair.shear = scale(aside, (knit.layer * PUSH * deep / HOLD / norm(aside).max(1e-12)).min(1.0));
        }
        self.still.iter_mut().for_each(|still| *still = still.saturating_add(1).min(STILL));
        let set = 1.0 + SETS * self.rested;
        for v in (0..n).filter(|&v| self.awake[v]) {
            let gone = sub(self.at[v], self.before[v]);
            self.speed[v] = scale(gone, (1.0 / h) / (1.0 + DRAG * set * h));
            let Skin { normal, out, floor, rub, way, down, .. } = self.skin[v];
            self.along[v] = down + dot(way, self.at[v]);
            let press = PUSH * (floor - out - dot(normal, self.at[v])).max(0.0);
            if let Some(roll) = &mut self.roll {
                roll.press(v, self.sector[v], self.down[v] - self.sweep[v][0], press * weave.area[v]);
            }
            let off = sub(self.at[v], self.grip[v]);
            let aside = sub(off, scale(normal, dot(off, normal)));
            let (long, most) = (norm(aside), rub * press / HOLD);
            self.grip[v] = sub(self.at[v], scale(aside, (most / long.max(1e-12)).min(1.0)));
            if norm(gone) > SLOW * set * h {
                self.still[v] = 0;
            }
            if norm(gone) > WAKES * set * h {
                weave.near.at(v).iter().for_each(|&o| self.still[o as usize] = 0);
                for touch in self.layers.at(v) {
                    touch.of.iter().for_each(|&o| self.still[o as usize] = 0);
                }
            }
        }
        if let Some(roll) = &mut self.roll {
            roll.compress(&self.sweep, h);
        }
        for v in (0..n).filter(|&v| self.still[v] == STILL) {
            self.speed[v] = [0.0; 3];
        }
    }

    fn swept(&self, v: usize, hand: f32) -> f32 {
        let [edge, room] = self.sweep[v];
        let tight = ((room - hand) / room.max(1e-6)).clamp(0.0, self.gather);
        // The reinforced cuff folds less tightly than the rest of the knit.
        // Leave it room to stay upright above the gathered layers.
        let depth = self.down[v] - edge;
        let cuff = depth.clamp(0., CUFF) * (CUFF_SHARE - tight).max(0.0);
        (edge + hand + depth * tight + cuff.min((room - hand - room * tight).max(0.))).min(edge + room)
    }

    fn pulled(&self, weave: &Weave, knit: &Knit, v: usize, own: &mut Own) {
        let x = self.at[v];
        let (mut force, mut stiff) = ([Four::ZERO; 3], [Four::ZERO; 6]);
        for fan in weave.fans.at(v) {
            let off = fan.others.map(|of| {
                let [p, q, r, s] = of.map(|o| &self.at[o as usize]);
                std::array::from_fn::<Four, 3, _>(|a| Four::of([p[a], q[a], r[a], s[a]]) - Four::all(x[a]))
            });
            let way = |by: &[Four; 3]| std::array::from_fn::<Four, 3, _>(|a| off[0][a] * by[1] + off[1][a] * by[2]);
            let (round, along) = (way(&fan.round), way(&fan.along));
            for (way, by, knitted) in [(&round, fan.round[0], knit.round), (&along, fan.along[0], knit.along)] {
                let long = dotted(way, way).sqrt().max(Four::all(1e-6));
                let (each, off) = (Four::all(1.0) / long, long - Four::all(1.0));
                let past = off.max(Four::ZERO);
                let more = Four::all(knit.stiffens) * past * past;
                let pull = (Four::all(knitted) * off + more * past) * each;
                let across = pull.max(Four::ZERO);
                let by_area = fan.area * by;
                let wide = by_area * by;
                let grows = Four::all(knitted) + Four::all(3.0) * more;
                turned(&mut force, &mut stiff, way, Four::ZERO - by_area * pull, wide * (grows - across) * each * each);
                for at in [0, 3, 5] {
                    stiff[at] = stiff[at] + wide * across;
                }
            }
            let shears = fan.area * Four::all(knit.shear);
            let turns = std::array::from_fn(|a| along[a] * fan.round[0] + round[a] * fan.along[0]);
            turned(&mut force, &mut stiff, &turns, Four::ZERO - shears * dotted(&round, &along), shears);
        }
        own.0.iter_mut().zip(force).for_each(|(own, all)| *own += all.sum());
        own.1.iter_mut().zip(stiff).for_each(|(own, all)| *own += all.sum());
        let bends = weave.bends.at(v);
        let mut bent = [0.0; 3];
        for &(o, by) in bends {
            bent = add(bent, scale(self.at[o as usize], by));
        }
        own.0 = sub(own.0, bent);
        for at in [0, 3, 5] {
            own.1[at] += bends[0].1;
        }
    }

    fn solve(&self, weave: &Weave, knit: &Knit, v: usize, h: f32) -> P {
        let x = self.at[v];
        let heavy = self.skin[v].heavy;
        let mut own = (scale(sub(self.toward[v], x), heavy), [heavy, 0.0, 0.0, heavy, 0.0, heavy]);
        self.pulled(weave, knit, v, &mut own);
        let (on, area) = (&self.skin[v], weave.area[v]);
        if self.homing() {
            let firm = FIRM * area * (1.0 + FIRMS * self.rested);
            let off = sub(weave.worn[v], self.before[v]);
            let to = add(self.before[v], scale(off, (SMOOTH * h / norm(off).max(1e-9)).min(1.0)));
            let by = scale(sub(to, x), firm);
            own.0 = add(own.0, by);
            for at in [0, 3, 5] {
                own.1[at] += firm;
            }
        }
        if let Some((by, stiff)) = self.pinch.as_ref().and_then(|pinch| pinch.of(v).map(|j| pinch.held(j, x))) {
            own.0 = add(own.0, by);
            for at in [0, 3, 5] {
                own.1[at] += stiff;
            }
        } else if self.roll.is_some() {
            if on.curl > 0. {
                pushed(&mut own, on.way, on.curl * (on.target - dot(on.way, x)), on.curl);
                let pressure = ROLL_NORMAL_STIFFNESS_RATIO * on.curl;
                pushed(&mut own, on.normal, pressure * (on.lift - dot(on.normal, x)), pressure);
            }
        } else if self.hand_holds() {
            let short = on.target - dot(on.way, x);
            if self.held[v] || short > 0. && self.hand > 0. {
                pushed(&mut own, on.way, HAND * short, HAND);
            }
        }
        let deep = on.floor - on.out - dot(on.normal, x);
        if deep > 0.0 {
            pushed(&mut own, on.normal, PUSH * area * deep, PUSH * area);
            let off = sub(x, self.grip[v]);
            let aside = sub(off, scale(on.normal, dot(off, on.normal)));
            let most = on.rub * PUSH * area * deep;
            rubbed(&mut own, on.normal, aside, (HOLD * area).min(most / norm(aside).max(1e-9)), 1.0);
        }
        for touch in self.layers.at(v) {
            let [a, b, c, on] = touch.of.map(|v| self.at[v as usize]);
            let [s, t, u] = touch.share;
            let apart: P = std::array::from_fn(|i| on[i] - s * a[i] - t * b[i] - u * c[i]);
            let deep = (knit.thick - dot(apart, touch.normal)).min(2.0 * knit.thick);
            if deep <= 0.0 {
                continue;
            }
            let (by, wide) = (touch.by, touch.wide);
            pushed(&mut own, touch.normal, PUSH * wide * deep * by, PUSH * wide * by * by);
            let off = sub(apart, touch.was);
            let aside = add(touch.shear, sub(off, scale(touch.normal, dot(off, touch.normal))));
            rubbed(
                &mut own,
                touch.normal,
                aside,
                (HOLD * wide).min(knit.layer * PUSH * wide * deep / norm(aside).max(1e-9)),
                by,
            );
        }
        add(x, solved(&own))
    }
}

fn rubbed(own: &mut Own, normal: P, aside: P, stiff: f32, by: f32) {
    own.0 = sub(own.0, scale(aside, stiff * by));
    let stiff = stiff * by * by;
    stiffened(own, normal, -stiff);
    for at in [0, 3, 5] {
        own.1[at] += stiff;
    }
}
