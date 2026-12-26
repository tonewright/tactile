// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use contour_math::single::{add, norm, scale, sub};

use crate::limb::{Limb, P};

// Below what it holds a pinch gives no more than this share of the knit's thickness, so the fingers keep what they take.
const GIVES: f32 = 0.1;

#[derive(Clone, Debug)]
pub(crate) struct Pinch {
    of: Vec<u32>,
    index: Vec<u32>,
    most: Vec<f32>,
    // Each contact can slip while the others still hold. Keep this sparse.
    sliding: Vec<bool>,
    kinetic: f32,
    total: f32,
    lost: f32,
    off: Vec<P>,
    to: Vec<P>,
    finger: P,
    ring: u32,
    firm: f32,
    from: f32,
    going: P,
    pub(crate) hooks: bool,
    rolling: bool,
    pub(crate) order: Vec<usize>,
}

impl Pinch {
    pub(crate) fn new(
        (worn, at, edge): (&[P], &[P], &[bool]),
        centre: P,
        (reach, holds, thick): (f32, f32, f32),
        limb: &Limb,
        connected: Option<(&crate::weave::Rows<u32>, [u32; 3])>,
    ) -> Option<Pinch> {
        let weight = |v: usize| (1.0 - (norm(sub(worn[v], centre)) / reach).powi(2)).max(0.0).powi(2);
        // The two lips have coincident rest coordinates. Only take contacts
        // reachable from the picked patch inside this fingertip.
        let of: Vec<u32> = if let Some((near, seeds)) = connected {
            let mut seen = vec![false; worn.len()];
            let mut stack = seeds.to_vec();
            let mut reached = Vec::new();
            while let Some(v) = stack.pop() {
                if std::mem::replace(&mut seen[v as usize], true) || weight(v as usize) <= 0. {
                    continue;
                }
                reached.push(v);
                stack.extend_from_slice(near.at(v as usize));
            }
            reached.sort_unstable();
            reached
        } else {
            (0..worn.len()).filter(|&v| weight(v) > 0.0).map(|v| v as u32).collect()
        };
        let all: f32 = of.iter().map(|&v| weight(v as usize)).sum();
        if !(all > 0.0 && holds > 0.0 && thick > 0.0) {
            return None;
        }
        let finger = of.iter().fold([0.0; 3], |sum, &v| add(sum, scale(at[v as usize], weight(v as usize) / all)));
        let most = of.iter().map(|&v| holds * weight(v as usize) / all).collect();
        let to: Vec<P> = of.iter().map(|&v| at[v as usize]).collect();
        let off = to.iter().map(|&p| sub(p, finger)).collect();
        let mut order: Vec<usize> = (0..worn.len()).collect();
        order.sort_by(|&a, &b| norm(sub(worn[a], centre)).total_cmp(&norm(sub(worn[b], centre))));
        let hooks = of.iter().any(|&v| edge[v as usize]);
        let on = limb.over(finger, limb.over(centre, 0).ring);
        // Each sweep asks for the index of every awake point. Build the inverse once per grab.
        let mut index = vec![u32::MAX; worn.len()];
        for (i, &v) in of.iter().enumerate() {
            index[v as usize] = i as u32;
        }
        Some(Pinch {
            sliding: vec![false; of.len()],
            kinetic: 1.,
            total: holds,
            lost: 0.,
            of,
            index,
            most,
            off,
            to,
            finger,
            ring: on.ring,
            firm: 1.0 / (GIVES * thick),
            from: on.down,
            going: [0.0; 3],
            hooks,
            rolling: false,
            order,
        })
    }

    // A separating point leaves one side held. Its other side can retract freely.
    pub(crate) fn split(&mut self, v: usize, keep_new: bool) {
        let new = self.index.len();
        self.order.push(new);
        self.index.push(u32::MAX);
        if keep_new {
            if let Some(i) = self.of(v) {
                self.of[i] = new as u32;
                self.index.swap(v, new);
            }
        }
    }

    pub(crate) fn points(&self) -> impl Iterator<Item = usize> + '_ {
        self.of.iter().map(|&v| v as usize)
    }

    pub(crate) fn of(&self, v: usize) -> Option<usize> {
        let index = self.index[v];
        (index != u32::MAX).then_some(index as usize)
    }

    pub(crate) fn friction(&mut self, grip: f32, slip: f32) {
        self.kinetic = (slip / grip).clamp(0., 1.);
    }

    pub(crate) fn slip(&self) -> f32 {
        self.lost
    }

    pub(crate) fn start_roll(&mut self) {
        // The turning grip supplies a target for each strand. Preserve
        // only accumulated slip relative to those moving targets.
        self.rolling = true;
        self.off.fill([0.; 3]);
    }

    pub(crate) fn turn(&mut self, j: usize, target: P) {
        self.to[j] = add(target, self.off[j]);
    }

    pub(crate) fn held(&self, j: usize, x: P) -> (P, f32) {
        let off = sub(self.to[j], x);
        let limit = if self.sliding[j] { self.most[j] * self.kinetic } else { self.most[j] };
        let stiff = (self.most[j] * self.firm).min(limit / norm(off).max(1e-12));
        (scale(off, stiff), stiff)
    }

    pub(crate) fn drag(&mut self, by: P) {
        if by.iter().all(|x| x.is_finite()) {
            self.going = add(self.going, by);
        }
    }

    pub(crate) fn going(&mut self, steps: u32) -> P {
        // A coalesced pointer event can span several turns. Feed at
        // most a fraction of a turn per 120 Hz tick to preserve contact.
        if self.rolling {
            let limit = steps as f32 * 0.004;
            let distance = norm(self.going);
            if distance > limit {
                let step = scale(self.going, limit / distance);
                self.going = sub(self.going, step);
                return step;
            }
        }
        std::mem::take(&mut self.going)
    }

    pub(crate) fn travel(&self, limb: &Limb, by: P) -> f32 {
        limb.over(add(self.finger, by), self.ring).down - self.from
    }

    pub(crate) fn moved(&mut self, limb: &Limb, by: P, rings: &[u32]) {
        self.finger = add(self.finger, by);
        self.ring = limb.over(self.finger, self.ring).ring;
        if self.rolling {
            return;
        }
        for (j, &v) in self.of.iter().enumerate() {
            let to = add(self.finger, self.off[j]);
            let on = limb.over(to, rings[v as usize]);
            self.to[j] = add(to, scale(on.normal, (-on.out).max(0.0)));
        }
    }

    pub(crate) fn slid(&mut self, at: &[P], awake: &[bool]) {
        for (j, &v) in self.of.iter().enumerate().filter(|(_, &v)| awake[v as usize]) {
            let off = sub(at[v as usize], self.to[j]);
            let distance = norm(off);
            // Yield at the static force limit and recover the static grip once
            // the relative displacement falls inside the sliding limit.
            let threshold = if self.sliding[j] { self.kinetic } else { 1. };
            self.sliding[j] = distance > threshold / self.firm;
            if self.sliding[j] {
                let past = distance - self.kinetic / self.firm;
                self.lost += past * (self.most[j] / self.total);
                let by = scale(off, past / distance);
                self.off[j] = add(self.off[j], by);
                self.to[j] = add(self.to[j], by);
            }
        }
    }
}

#[cfg(test)]
#[path = "pinch_tests.rs"]
mod tests;
