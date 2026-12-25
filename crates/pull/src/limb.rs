// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use contour_math::{norm, sub, Vec3};

use crate::Bone;

// A limb is at least this share of the figure long, so a chest's or a hip's short chain is none.
const LONG: f64 = 0.2;
// What lies past a limb's end, its foot or its hand, is at most this share of what lies before it: 0.30 on every shipped
// skeleton, where a joint sooner leaves 0.67.
const PAST: f64 = 0.5;
// Two limbs of one trunk end at least this share of the figure apart, each past a joint of its own; a twist lies along the
// limb it turns, and a stray one is a bone alone.
const ASIDE: f64 = 0.04;
// A limb bends: this share of the least length lies past its first joint, where a long helper's bone has nothing.
const BENT: f64 = 0.5;
// A first joint nearer the second than this share of the length after it, as a clavicle's, is not the limb's.
const STUB: f64 = 0.5;

pub(crate) struct Tree<'a> {
    bones: &'a [Bone],
    below: Vec<Vec<usize>>,
    reach: Vec<f64>,
    trunk: Vec<bool>,
    tall: f64,
}

impl<'a> Tree<'a> {
    pub(crate) fn new(bones: &'a [Bone]) -> Tree<'a> {
        let mut below = vec![Vec::new(); bones.len()];
        for (b, bone) in bones.iter().enumerate().filter(|(_, b)| b.body) {
            if let Some(p) = bone.parent {
                below[p].push(b);
            }
        }
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for b in bones.iter().filter(|b| b.body) {
            for k in 0..3 {
                (low[k], high[k]) = (low[k].min(b.joint[k]), high[k].max(b.joint[k]));
            }
        }
        let tall = sub(high, low).into_iter().fold(0.0, f64::max);
        let mut tree = Tree { bones, below, reach: vec![0.0; bones.len()], trunk: vec![false; bones.len()], tall };
        let mut order: Vec<usize> = (0..bones.len()).collect();
        order.sort_by_key(|&b| std::cmp::Reverse(tree.up(b).count()));
        for &b in &order {
            tree.reach[b] = tree.below[b].iter().map(|&c| tree.toward(b, c)).fold(0.0, f64::max);
        }
        for &b in &order {
            let Some(main) = tree.next(b) else { continue };
            let line: Vec<Vec3> = std::iter::once(b).chain(tree.down(main)).map(|x| bones[x].joint).collect();
            let aside = |c: usize| {
                let tip = tree.down(c).last().map_or(bones[c].joint, |t| bones[t].joint);
                line.windows(2)
                    .map(|w| norm(sub(tip, contour_math::on_segment(w[0], w[1], tip))))
                    .fold(f64::INFINITY, f64::min)
            };
            let branch = |&c: &usize| {
                c != main
                    && tree.toward(b, c) >= LONG * tall
                    && tree.reach[c] >= BENT * LONG * tall
                    && aside(c) >= ASIDE * tall
            };
            if tree.toward(b, main) >= LONG * tall && tree.below[b].iter().any(branch) {
                let up: Vec<usize> = tree.up(b).collect();
                up.into_iter().for_each(|a| tree.trunk[a] = true);
            }
        }
        tree
    }

    fn up(&self, b: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(b), |&x| self.bones[x].parent).take(self.bones.len())
    }

    fn apart(&self, a: usize, b: usize) -> f64 {
        norm(sub(self.bones[a].joint, self.bones[b].joint))
    }

    fn toward(&self, b: usize, child: usize) -> f64 {
        self.apart(b, child) + self.reach[child]
    }

    /// The limb bone `b` is on or hangs from, as its first bone below the trunk; none for the trunk, what hangs from it
    /// and a chain too short to be a limb.
    pub(crate) fn limb(&self, b: usize) -> Option<usize> {
        let first = self.up(b).take_while(|&x| !self.trunk[x]).last()?;
        (self.bones[first].body && self.reach[first] >= LONG * self.tall).then_some(first)
    }

    fn next(&self, b: usize) -> Option<usize> {
        self.below[b].iter().copied().max_by(|&x, &y| self.toward(b, x).total_cmp(&self.toward(b, y)))
    }

    fn down(&self, b: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(b), |&x| self.next(x)).take(self.bones.len())
    }

    /// The limb's joints from its first to the one it ends at: the first with no more than [`PAST`] of it left beyond.
    pub(crate) fn path(&self, first: usize) -> Vec<usize> {
        let mut path = vec![first];
        let mut before = 0.0;
        for next in self.down(first).skip(1) {
            before += self.apart(path[path.len() - 1], next);
            path.push(next);
            if self.reach[next] <= PAST * before {
                break;
            }
        }
        while path.len() > 3 && self.apart(path[0], path[1]) < STUB * self.apart(path[1], path[2]) {
            path.remove(0);
        }
        path
    }

    /// The last of `path` that bone `b` is or hangs from.
    pub(crate) fn on(&self, path: &[usize], b: usize) -> Option<usize> {
        self.up(b).find_map(|x| path.iter().position(|&p| p == x))
    }
}

pub(crate) struct Along {
    line: Vec<Vec3>,
    at: Vec<f64>,
}

impl Along {
    pub(crate) fn new(line: Vec<Vec3>) -> Along {
        let mut at = vec![0.0; line.len()];
        for k in 1..line.len() {
            at[k] = at[k - 1] + norm(sub(line[k], line[k - 1]));
        }
        Along { line, at }
    }

    pub(crate) fn long(&self) -> f64 {
        self.at[self.at.len() - 1]
    }

    /// The line's point and way at `s` along it, past either end where `s` is.
    pub(crate) fn place(&self, s: f64) -> (Vec3, Vec3) {
        let k = self.at.iter().rposition(|&a| a <= s).unwrap_or(0).min(self.line.len() - 2);
        let way = contour_math::unit(sub(self.line[k + 1], self.line[k])).unwrap_or([0.0, 0.0, -1.0]);
        (contour_math::add(self.line[k], contour_math::scale(way, s - self.at[k])), way)
    }

    /// How far along the line the point of it nearest `p` is, and how far `p` is from it.
    pub(crate) fn of(&self, p: Vec3) -> (f64, f64) {
        let last = self.line.len() - 2;
        let mut best = (0.0, f64::INFINITY);
        for (k, w) in self.line.windows(2).enumerate() {
            let long = self.at[k + 1] - self.at[k];
            let way = contour_math::scale(sub(w[1], w[0]), 1.0 / long.max(1e-12));
            let mut t = contour_math::dot(sub(p, w[0]), way);
            if k > 0 {
                t = t.max(0.0);
            }
            if k < last {
                t = t.min(long);
            }
            let off = norm(sub(p, contour_math::add(w[0], contour_math::scale(way, t))));
            if off < best.1 {
                best = (self.at[k] + t, off);
            }
        }
        best
    }
}
