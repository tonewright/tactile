// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use std::collections::BTreeMap;

use contour_math::single::{add, cross, dot, norm, scale, sub, unit};
use rayon::prelude::*;
use union_find::UnionFind;

use crate::knit::Knit;
use crate::limb::{Limb, Over, P};
use crate::solver::{Cloth, Effort, Grip, Hand};
use crate::weave::Weave;

// A garment's piece goes round its limb where it is seen at this many of so many angles; a bow or a charm is not.
const SEEN: u32 = 32;
const ROUND: u32 = 24;
const EDGE_SUBDIVISIONS: i32 = 8;
const END_CLEARANCE_M: f32 = 0.005;
const MIN_ROWS: usize = 4;
const MIN_PARALLEL_VERTICES: usize = 1024;
// Fabric moved off its place is laid this far over the skin, in metres, as a flat triangle over a round limb cuts under it.
const LIFT: f32 = 0.0008;
// How far a patch is rounded toward the planes of its corners, flat at nought (Boubekeur and Alexa, *Phong Tessellation*, 2008).
const ROUNDED: f32 = 0.75;

/// How fine the fabric of a [`Garment`] is made: the points round its limb, and how far apart its rows are, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grain {
    pub round: usize,
    pub row: f32,
}

/// Fine enough for a stocking's folds, and coarse enough to step two of them a frame.
pub const FOLDS: Grain = Grain { round: 48, row: 0.0065 };

// Protect against a bad sampling pitch before allocating connectivity and solver history.
// The default one-metre sleeve uses under 8,000 points.
const MAX_POINTS: usize = 262_144;

/// A garment pulled along a limb: an even tube of knit laid where it is worn, simulated, and the garment's own points
/// carried on it.
#[derive(Clone, Debug)]
pub struct Garment {
    round: usize,
    fracture: Option<crate::fracture::History>,
    limb: Limb,
    knit: Knit,
    weave: Weave,
    worn: Cloth,
    cloth: Cloth,
    rides: Vec<Ride>,
    under: Vec<Under>,
    sewn: Vec<Sewn>,
    ways: Vec<[P; 2]>,
    lain: Vec<Lies>,
    mapped: Vec<(P, u32)>,
    dirty: Vec<bool>,
    reach: f32,
}

/// Where a garment lays one of its points, and how it has turned there: a direction's dot with each row is the one it
/// has now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lies {
    pub at: P,
    pub turn: [P; 3],
}

/// A point of the garment: the patch it rides, its place on that and what is left, in the patch's own frame.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ride {
    pub(crate) of: [u32; 3],
    pub(crate) share: [f32; 3],
    pub(crate) under: u32,
    off: P,
    rest: [P; 3],
}

struct Tube {
    edge: Vec<f32>,
    end: f32,
    rows: usize,
}

impl Tube {
    fn round(&self) -> usize {
        self.edge.len()
    }

    fn edge(&self, turn: f32) -> f32 {
        let at = turn.rem_euclid(1.0) * self.round() as f32;
        let k = at as usize % self.round();
        self.edge[k] + (self.edge[(k + 1) % self.round()] - self.edge[k]) * at.fract()
    }

    fn place(&self, row: usize, k: usize) -> (f32, f32) {
        let turn = (k as f32 + 0.5 * (row % 2) as f32) / self.round() as f32;
        let edge = self.edge(turn);
        (edge + (self.end - edge) * row as f32 / (self.rows - 1) as f32, turn)
    }

    fn strip(&self, row: usize, k: usize) -> [[u32; 3]; 2] {
        let n = self.round();
        let at = |row: usize, k: usize| (row * n + k % n) as u32;
        match row % 2 {
            0 => [[at(row, k), at(row + 1, k), at(row, k + 1)], [at(row, k + 1), at(row + 1, k), at(row + 1, k + 1)]],
            _ => [[at(row, k), at(row + 1, k), at(row + 1, k + 1)], [at(row, k), at(row + 1, k + 1), at(row, k + 1)]],
        }
    }

    fn under(&self, mine: &[&Over], turn: f32, of: [u32; 3]) -> Under {
        let from = |t: f32| (t - turn + 0.5).rem_euclid(1.0) - 0.5;
        let (row, col) = (
            (self.end - self.edge.iter().sum::<f32>() / self.round() as f32) / (self.rows - 1) as f32,
            1.0 / self.round() as f32,
        );
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        for on in mine {
            let at = [on.down, from(on.turn)];
            (0..2).for_each(|a| (low[a], high[a]) = (low[a].min(at[a]), high[a].max(at[a])));
        }
        let mut under: Vec<u32> = (0..self.rows * self.round())
            .filter(|&v| {
                let (down, t) = self.place(v / self.round(), v % self.round());
                (low[0] - row..=high[0] + row).contains(&down) && (low[1] - col..=high[1] + col).contains(&from(t))
            })
            .map(|v| v as u32)
            .collect();
        under.extend(of);
        (of, under)
    }

    /// The patch over `down` and `turn`, and each corner's share.
    fn on(&self, down: f32, turn: f32) -> ([u32; 3], [f32; 3]) {
        let n = self.round() as f32;
        let edge = self.edge(turn);
        let high =
            ((down - edge) / (self.end - edge) * (self.rows - 1) as f32).clamp(0.0, (self.rows - 1) as f32 - 1e-3);
        let (row, k) = (high as usize, (turn * n) as usize);
        let least = |share: &[f32; 3]| share[0].min(share[1]).min(share[2]);
        let found = [k + self.round() - 1, k, k + 1].into_iter().flat_map(|k| self.strip(row, k)).map(|of| {
            let flat = of.map(|v| {
                let (r, k) = (v as usize / self.round(), v as usize % self.round());
                let x = k as f32 + 0.5 * (r % 2) as f32 - turn * n;
                [x - n * (x / n).round(), r as f32 - high]
            });
            let turns = |a: [f32; 2], b: [f32; 2]| a[0] * b[1] - a[1] * b[0];
            let all = turns(
                [flat[1][0] - flat[0][0], flat[1][1] - flat[0][1]],
                [flat[2][0] - flat[0][0], flat[2][1] - flat[0][1]],
            );
            (of, [turns(flat[1], flat[2]) / all, turns(flat[2], flat[0]) / all, turns(flat[0], flat[1]) / all])
        });
        found.max_by(|a, b| least(&a.1).total_cmp(&least(&b.1))).unwrap_or(([0; 3], [1.0, 0.0, 0.0]))
    }
}

fn lifted((limb, weave, cloth): (&Limb, &Weave, &Cloth), at: P, one: &Ride) -> P {
    let v = one.of[0] as usize;
    if cloth.at()[v] == weave.worn[v] {
        return at;
    }
    let moved = norm(sub(cloth.at()[v], weave.worn[v]));
    let on = limb.over(at, cloth.ring(v));
    let lift = LIFT * (moved / LIFT).min(1.0) * (-on.out.max(0.0) / LIFT).exp();
    add(at, scale(on.normal, lift))
}

/// The fabric's way out and way along at each of its points, its patches' summed, so it turns smoothly from one to the
/// next.
fn ways(weave: &Weave, at: &[P], ways: &mut Vec<[P; 2]>) {
    ways.clear();
    ways.resize(at.len(), [[0.0; 3]; 2]);
    for patch in &weave.patches {
        let t = patch.of.map(|v| at[v as usize]);
        let out = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let along = std::array::from_fn(|a| (0..3).map(|c| t[c][a] * patch.along[c]).sum::<f32>() * patch.area);
        for v in patch.of {
            let way = &mut ways[v as usize];
            *way = [add(way[0], out), add(way[1], along)];
        }
    }
}

type Under = ([u32; 3], Vec<u32>);
type Sewn = ([P; 3], P);

fn upright((limb, cloth): (&Limb, &Cloth), at: &[P], (of, under): &Under) -> Sewn {
    let anchor = scale(of.iter().fold([0.0; 3], |sum, &v| add(sum, at[v as usize])), 1.0 / 3.0);
    let on = limb.over(anchor, cloth.ring(of[0] as usize));
    let along = unit(sub(on.way, scale(on.normal, dot(on.way, on.normal)))).unwrap_or(on.way);
    let most = under.iter().map(|&v| dot(sub(at[v as usize], anchor), on.normal)).fold(0.0, f32::max);
    ([on.normal, along, cross(on.normal, along)], add(anchor, scale(on.normal, most)))
}

impl Ride {
    fn frame(&self, ways: &[[P; 2]], sewn: &[Sewn]) -> [P; 3] {
        if self.under > 0 {
            return sewn[self.under as usize].0;
        }
        let mixed =
            |way: usize| (0..3).fold([0.0; 3], |sum, c| add(sum, scale(ways[self.of[c] as usize][way], self.share[c])));
        let out = unit(mixed(0)).unwrap_or([0.0, 0.0, 1.0]);
        let along = mixed(1);
        let along = unit(sub(along, scale(out, dot(along, out))))
            .or_else(|| unit(cross(out, [1.0, 0.0, 0.0])))
            .unwrap_or([0.0, 1.0, 0.0]);
        [out, along, cross(out, along)]
    }

    fn place(&self, at: &[P], ways: &[[P; 2]], sewn: &[Sewn]) -> P {
        if self.under > 0 {
            return sewn[self.under as usize].1;
        }
        let of = self.of.map(|v| v as usize);
        let flat = (0..3).fold([0.0; 3], |sum, c| add(sum, scale(at[of[c]], self.share[c])));
        (0..3).fold(flat, |sum, c| {
            let out = unit(ways[of[c]][0]).unwrap_or_default();
            sub(sum, scale(out, ROUNDED * self.share[c] * dot(sub(flat, at[of[c]]), out)))
        })
    }
}

fn pieces(points: usize, triangles: &[[u32; 3]]) -> Vec<u32> {
    let mut piece = UnionFind::new(points);
    for [a, b, c] in triangles.iter().map(|t| t.map(|v| v as usize)) {
        piece.join(a, b);
        piece.join(a, c);
    }
    piece.roots().into_iter().map(|root| root as u32).collect()
}

impl Garment {
    /// The garment of `triangles` as it is worn at `places` on `limb`, of `knit` and so fine, gravity down `down`; none
    /// where no piece of it goes round the limb. Invalid indices, nonfinite geometry, an unusable
    /// pitch or a grid over 262,144 points also return None.
    pub fn new(places: &[P], triangles: &[[u32; 3]], limb: Limb, knit: Knit, grain: Grain, down: P) -> Option<Garment> {
        if !knit.valid()
            || grain.round < 3
            || grain.round > MAX_POINTS / MIN_ROWS
            || !grain.row.is_finite()
            || grain.row <= 0.
            || !places.iter().flatten().chain(&down).all(|x| x.is_finite())
            || triangles.iter().flatten().any(|&v| v as usize >= places.len())
        {
            return None;
        }
        let mut hint = 0;
        let over: Vec<_> = places
            .iter()
            .map(|&p| {
                let on = limb.over(p, hint);
                hint = on.ring;
                on
            })
            .collect();
        let piece = pieces(places.len(), triangles);
        let mut round = BTreeMap::<u32, u32>::new();
        for (on, piece) in over.iter().zip(&piece) {
            *round.entry(*piece).or_default() |= 1 << ((on.turn * SEEN as f32) as u32).min(SEEN - 1);
        }
        let whole = |v: usize| round[&piece[v]].count_ones() >= ROUND;
        let mut edge = vec![f32::MAX; grain.round];
        for t in triangles.iter().filter(|t| whole(t[0] as usize)) {
            for k in 0..3 {
                let (a, b) = (&over[t[k] as usize], &over[t[(k + 1) % 3] as usize]);
                let turns = b.turn - a.turn - (b.turn - a.turn).round();
                for s in 0..=EDGE_SUBDIVISIONS {
                    let s = s as f32 / EDGE_SUBDIVISIONS as f32;
                    let at = ((a.turn + turns * s).rem_euclid(1.0) * grain.round as f32).round() as usize % grain.round;
                    edge[at] = edge[at].min(a.down + (b.down - a.down) * s);
                }
            }
        }
        let known: Vec<f32> = edge.iter().copied().filter(|e| *e < f32::MAX).collect();
        // Limit gap filling so a few samples cannot define most of the rim.
        if known.len() * 4 < grain.round * 3 {
            return None;
        }
        let n = grain.round;
        let edge: Vec<f32> = (0..n)
            .map(|k| (0..n).map(|d| edge[(k + d) % n]).find(|e| *e < f32::MAX).unwrap_or_default().max(0.0))
            .collect();
        let edge: Vec<f32> =
            (0..n).map(|k| (0.5 * edge[k] + 0.25 * (edge[(k + 1) % n] + edge[(k + n - 1) % n])).min(edge[k])).collect();
        let end = limb.long() - END_CLEARANCE_M;
        let rows = ((end - edge.iter().sum::<f32>() / n as f32) / grain.row).ceil().max(MIN_ROWS as f32) as usize;
        let reach = end - edge.iter().fold(0.0, |a: f32, b| a.max(*b)) - grain.row;
        if rows.checked_mul(n)? > MAX_POINTS || !reach.is_finite() || reach <= 0.0 {
            return None;
        }
        let tube = Tube { edge, end, rows };
        let worn: Vec<P> =
            (0..rows * n).map(|v| tube.place(v / n, v % n)).map(|(down, turn)| limb.skin(down, turn)).collect();
        let patches: Vec<[u32; 3]> = (0..rows - 1)
            .flat_map(|row| (0..n).map(move |k| (row, k)))
            .flat_map(|(row, k)| tube.strip(row, k))
            .collect();
        let weave = Weave::new(worn, &patches, &limb, &knit);
        let mut out = Vec::new();
        ways(&weave, &weave.worn, &mut out);
        let mut nearest: BTreeMap<u32, usize> = BTreeMap::new();
        for v in (0..places.len()).filter(|&v| !whole(v)) {
            let near = nearest.entry(piece[v]).or_insert(v);
            if over[v].out < over[*near].out {
                *near = v;
            }
        }
        let mut mine = BTreeMap::<u32, Vec<&Over>>::new();
        (0..places.len())
            .filter(|&v| nearest.contains_key(&piece[v]))
            .for_each(|v| mine.entry(piece[v]).or_default().push(&over[v]));
        let mut under = vec![([0; 3], Vec::new())];
        let mut riding = BTreeMap::new();
        for (&one, &near) in &nearest {
            let (of, _) = tube.on(over[near].down, over[near].turn);
            riding.insert(one, under.len() as u32);
            under.push(tube.under(&mine[&one], over[near].turn, of));
        }
        let sweep = (0..rows * n)
            .map(|v| tube.place(v / n, v % n).1)
            .map(|turn| [tube.edge(turn), tube.end - tube.edge(turn)])
            .collect();
        let hand =
            Hand { held: (0..rows * n).map(|v| v < n).collect(), sweep, gather: (knit.thick / grain.row).min(1.0) };
        let cloth = Cloth::new(&weave, &limb, &knit, (hand, (rows - 1) * n), down);
        let sewn: Vec<Sewn> = under.iter().map(|under| upright((&limb, &cloth), &weave.worn, under)).collect();
        let rides = (0..places.len()).map(|v| {
            let on = &over[nearest.get(&piece[v]).copied().unwrap_or(v)];
            let (of, share) = tube.on(on.down, on.turn);
            let mut ride = Ride {
                of,
                share,
                under: riding.get(&piece[v]).copied().unwrap_or(0),
                off: [0.0; 3],
                rest: [[0.0; 3]; 3],
            };
            ride.rest = ride.frame(&out, &sewn);
            let off = sub(places[v], ride.place(&weave.worn, &out, &sewn));
            ride.off = ride.rest.map(|axis| dot(axis, off));
            ride
        });
        let rides = rides.collect();
        Some(Garment {
            round: n,
            fracture: None,
            limb,
            knit,
            weave,
            worn: cloth.clone(),
            cloth,
            rides,
            under,
            sewn,
            ways: out,
            lain: Vec::new(),
            mapped: Vec::new(),
            dirty: Vec::new(),
            reach,
        })
    }

    /// Enable load-driven rupture on local pinches. Configure before taking hold.
    /// Returns false for invalid values or an unsupported grid.
    pub fn enable_fracture(&mut self, limits: crate::Fracture) -> bool {
        if self.fracture.is_some() || self.slip().is_some() {
            return false;
        }
        self.fracture = crate::fracture::History::new(&self.weave, &self.rides, self.round, limits);
        self.fracture.is_some()
    }

    /// Ordered connectivity edits since the last reset. Use the new entries to open the display mesh.
    pub fn splits(&self) -> &[crate::Split] {
        self.fracture.as_ref().map_or(&[], |h| &h.splits)
    }

    /// Separation in metres between the two independent points of a split.
    pub fn opening(&self, index: usize) -> Option<f32> {
        self.fracture.as_ref()?.opening(self.cloth.at(), index)
    }

    /// Worn again, and still. Repairs any split.
    pub fn again(&mut self) {
        if let Some(history) = &mut self.fracture {
            history.repair(&mut self.weave, &mut self.rides, &self.limb, &self.knit);
            self.mapped.clear();
        }
        self.cloth.clone_from(&self.worn);
    }

    /// Advance exactly one 120 Hz tick. Give this call only this tick's hand
    /// displacement. At 60 Hz issue two ticks, mapping once after both.
    /// This keeps grip, slip and fracture independent of presentation cadence.
    pub fn tick(&mut self, travel: f32) {
        self.advance(travel, 1.0 / 120.0, Effort { steps: 1, ..crate::LIVE }, true);
    }

    /// `seconds` on, the hand `travel` metres down the limb from where the garment was worn.
    /// Invalid durations and empty effort leave pending input intact.
    pub fn step(&mut self, travel: f32, seconds: f32, effort: Effort) {
        self.advance(travel, seconds, effort, false);
    }

    fn advance(&mut self, travel: f32, seconds: f32, effort: Effort, fixed: bool) {
        if seconds <= 0. || !seconds.is_finite() || !travel.is_finite() || effort.steps == 0 || effort.sweeps == 0 {
            return;
        }
        let sample = self.cloth.step((&self.weave, &self.limb, &self.knit), travel, seconds, effort, fixed);
        if sample == 0. {
            return;
        }
        if let Some(history) = &mut self.fracture {
            if let Some(v) =
                history.advance(&mut self.weave, &mut self.cloth, &mut self.rides, (&self.limb, &self.knit), sample)
            {
                // Both banks changed connectivity even before they move.
                if let Some(key) = self.mapped.get_mut(v) {
                    key.1 = u32::MAX;
                }
            }
        }
    }

    /// Fingers taking the fabric round its own point `place` with a press of `force` newtons, `reach` metres about it:
    /// they hold twice what the knit's friction on skin gives of that press. Whether they took any.
    pub fn pinch(&mut self, place: usize, force: f32, reach: f32) -> bool {
        self.take(place, force, reach, Grip::Gather)
    }

    /// Pinch only a fingertip-sized patch, even at the opening. The rest of the
    /// cuff follows through knit tension and contact. After release the reported
    /// travel is the mean edge position. Keep that value to leave the edge free.
    pub fn pinch_local(&mut self, place: usize, force: f32, reach: f32) -> bool {
        self.take(place, force, reach, Grip::Local)
    }

    /// Enable a compliant support for future rolls. Leave this off when the host
    /// cannot deform the supporting mesh. The setting persists across repairs.
    pub fn set_compression(&mut self, enabled: bool) {
        self.cloth.soft = enabled;
        self.worn.soft = enabled;
    }

    /// Bind one finite rest point on the support before transferring the garment
    /// to a worker. Returns (turn, distance down in metres, outward normal).
    /// Cache these coordinates for [crate::Indent::at] across poses.
    pub fn support_location(&self, point: P) -> (f32, f32, P) {
        let on = self.limb.over(point, 0);
        (on.turn, on.down, on.normal)
    }

    /// The current support profile for [crate::Indent::at]. An empty profile means rigid.
    pub fn compression(&self) -> &[crate::Indent] {
        self.cloth.roll.as_ref().map_or(&[], |r| &r.indent)
    }

    /// Guide the opening into an outward roll. Reach the rim or an existing wrap.
    /// Drag down the limb to wind, or back up to unwind.
    pub fn roll_cuff(&mut self, place: usize, force: f32, reach: f32) -> bool {
        self.take(place, force, reach, Grip::Roll)
    }

    fn take(&mut self, place: usize, force: f32, reach: f32, mode: Grip) -> bool {
        if !reach.is_finite() || !force.is_finite() || reach <= 0. || force <= 0. {
            return false;
        }
        let Some(one) = self.rides.get(place) else { return false };
        let centre = (0..3).fold([0.0; 3], |sum, c| add(sum, scale(self.weave.worn[one.of[c] as usize], one.share[c])));
        let holds = 2.0 * self.knit.grip * force;
        let taken = self.cloth.pinch(
            (&self.weave, &self.limb),
            (centre, (!self.splits().is_empty()).then_some(one.of)),
            (reach, holds, &self.knit),
            self.reach,
            mode,
        );
        if taken {
            if let Some(history) = &mut self.fracture {
                history.begin(&self.weave, &self.cloth, one, matches!(mode, Grip::Local));
            }
        }
        taken
    }

    /// Cumulative slip in metres under the current fingertip, weighted by
    /// contact pressure. Returns None while no patch is held.
    pub fn slip(&self) -> Option<f32> {
        self.cloth.slip()
    }

    /// The fingertip moved by `by` since the last step, in the limb's space.
    pub fn drag(&mut self, by: [f32; 3]) {
        self.cloth.drag(by);
    }

    /// The fingers opened: where the garment's edge now is, as a hand's travel down the limb, none where nothing was
    /// pinched.
    pub fn let_go(&mut self) -> Option<f32> {
        if let Some(history) = &mut self.fracture {
            history.release();
        }
        self.cloth.let_go(&self.limb)
    }

    /// Number of active point-triangle contacts in the most recent layer search.
    pub fn contacts(&self) -> usize {
        self.cloth.contacts()
    }

    /// How many points of its fabric move.
    pub fn moving(&self) -> usize {
        self.cloth.moving()
    }

    /// Where each of its own points is, and how it has turned.
    pub fn lies(&mut self) -> &[Lies] {
        self.map_pose(true)
    }

    /// Map on the calling thread only. For a simulation worker sharing a
    /// machine with a game, this avoids enlisting the global Rayon pool.
    pub fn lies_serial(&mut self) -> &[Lies] {
        self.map_pose(false)
    }

    fn map_pose(&mut self, parallel: bool) -> &[Lies] {
        let Garment { limb, weave, cloth, rides, under, sewn, ways: out, lain, mapped, dirty, .. } = self;
        let at = cloth.at();
        // Compare with the last *displayed* pose. There can be arbitrarily
        // many steps (or a reset) between two calls. A moved corner also
        // changes the normal and material direction at its one-ring neighbors.
        let first = mapped.is_empty();
        dirty.resize(at.len(), true);
        dirty.fill(first);
        mapped.resize(at.len(), ([0.; 3], u32::MAX));
        let mut changed = first;
        for (i, &point) in at.iter().enumerate() {
            let key = (point, cloth.ring(i));
            if !first && key != mapped[i] {
                changed = true;
                dirty[i] = true;
                for &adjacent in weave.near.at(i) {
                    dirty[adjacent as usize] = true;
                }
            }
            mapped[i] = key;
        }
        if !changed {
            return lain;
        }
        ways(weave, at, out);
        sewn.iter_mut().zip(under.iter()).for_each(|(sewn, under)| *sewn = upright((limb, cloth), at, under));
        let (out, sewn) = (&*out, &*sewn);
        lain.resize(rides.len(), Lies { at: [0.0; 3], turn: [[0.0; 3]; 3] });
        let map = |(lies, one): (&mut Lies, &Ride)| {
            // Sewn details can depend on distant folds in the same footprint.
            if one.under == 0 && one.of.iter().all(|&v| !dirty[v as usize]) {
                return;
            }
            let now = one.frame(out, sewn);
            let off = (0..3).fold([0.0; 3], |sum, c| add(sum, scale(now[c], one.off[c])));
            let turn =
                std::array::from_fn(|a| std::array::from_fn(|b| (0..3).map(|c| now[c][a] * one.rest[c][b]).sum()));
            *lies = Lies { at: lifted((limb, weave, cloth), add(one.place(at, out, sewn), off), one), turn };
        };
        if parallel {
            lain.par_iter_mut().zip(rides.par_iter()).with_min_len(MIN_PARALLEL_VERTICES).for_each(map);
        } else {
            lain.iter_mut().zip(rides.iter()).for_each(map);
        }
        lain
    }

    /// The most its fabric is stretched, round and along, as a share of its length off the limb.
    pub fn strain(&self) -> f32 {
        let at = self.cloth.at();
        let way = |of: [u32; 3], by: [f32; 3]| {
            norm(std::array::from_fn(|a| (0..3).map(|c| at[of[c] as usize][a] * by[c]).sum()))
        };
        self.weave.patches.iter().flat_map(|p| [way(p.of, p.round), way(p.of, p.along)]).fold(0.0, f32::max) - 1.0
    }
}

#[test]
fn sparse_mapping_matches_a_fresh_projection_including_after_reset() {
    use crate::tests::{garment, tube, AROUND, FRAME};
    let (places, triangles) = tube(AROUND);
    let mut g = garment(&places, &triangles).unwrap();
    let check = |g: &mut Garment| {
        let mut fresh = g.clone();
        fresh.mapped.clear();
        fresh.lain.clear();
        assert_eq!(g.lies_serial(), fresh.lies());
        assert_eq!(g.lies(), fresh.lies());
    };
    check(&mut g);
    assert!(g.pinch_local(8 * AROUND as usize, 10., 0.015));
    for frame in 0..30 {
        g.drag([0.001, 0., -0.0004]);
        g.step(0., FRAME, crate::LIVE);
        if frame % 4 == 0 {
            check(&mut g);
        }
    }
    let travel = g.let_go().unwrap();
    for _ in 0..18 {
        g.step(travel, FRAME, crate::LIVE);
    }
    check(&mut g);
    g.again();
    check(&mut g);
    for _ in 0..8 {
        g.step(0.06, FRAME, crate::LIVE);
    }
    check(&mut g);
}

#[cfg(test)]
#[path = "fracture_tests.rs"]
mod fracture_tests;

#[test]
fn guided_roll_turns_the_rim_outwards_and_settles() {
    use crate::tests::{limb, tube, AROUND};
    let (places, triangles) = tube(AROUND);
    for grain in [Grain { round: 32, row: 0.009 }, FOLDS] {
        let mut g =
            Garment::new(&places, &triangles, limb(&places, &triangles), crate::LACE, grain, [0., 0., -1.]).unwrap();
        assert!(g.enable_fracture(Default::default()));
        assert!(!g.roll_cuff(8 * AROUND as usize, 15., 0.015));
        assert!(g.roll_cuff(0, 15., 0.015));
        let profile = |g: &Garment| {
            g.cloth
                .at()
                .chunks_exact(grain.round)
                .take((0.115 / grain.row) as usize)
                .map(|row| g.limb.over(row[0], 0))
                .collect::<Vec<_>>()
        };
        for i in 0..90 {
            g.drag([0., 0., -0.00135]);
            g.tick(0.);
            if i == 19 {
                let raised = profile(&g);
                // The original edge has turned over the next two rows.
                assert!(raised[0].out > 0.003);
                assert!(raised[0].down > raised[2].down + 0.006);
            }
        }
        let held = profile(&g);
        // Trace the material along a single wale through two turns.
        let peaks = held.windows(3).filter(|r| r[1].down > r[0].down && r[1].down > r[2].down).count();
        assert!(peaks >= 2 && g.contacts() > 0);
        assert!(g.strain() < 0.85);
        let mut back = g.clone();
        let travel = g.let_go().unwrap();
        for _ in 0..210 {
            g.tick(travel);
        }
        let released = profile(&g);
        assert_eq!(g.moving(), 0);
        assert!(released[0].down > 0.08 && released[0].out < held[0].out);
        assert!(released.windows(2).any(|p| p[0].down > p[1].down + 0.002));
        assert!(g.splits().is_empty());
        for _ in 0..90 {
            back.drag([0., 0., 0.00135]);
            back.tick(0.);
        }
        assert!(profile(&back)[0].down.abs() < 0.003);
        let travel = back.let_go().unwrap();
        assert_eq!(travel, 0.);
        for _ in 0..210 {
            back.tick(travel);
        }
        assert_eq!(back.cloth.at(), back.weave.worn);
    }
}

#[test]
fn the_turn_starts_at_the_hand_and_builds_a_smaller_ridge_in_sheer_knit() {
    use crate::tests::{limb, tube, AROUND};
    let (places, triangles) = tube(AROUND);
    let measure = |knit| {
        let mut g = Garment::new(&places, &triangles, limb(&places, &triangles), knit, FOLDS, [0., 0., -1.]).unwrap();
        assert!(g.roll_cuff(0, 15., 0.015));
        let height = |g: &Garment| {
            g.cloth.at().chunks_exact(FOLDS.round).take(19).map(|row| g.limb.over(row[0], 0).out).fold(0., f32::max)
        };
        let mut first = 0.;
        for tick in 1..=90 {
            g.drag([0., 0., -0.00135]);
            g.tick(0.);
            if tick == 16 {
                let edge = |i| g.limb.over(g.cloth.at()[i], 0).down;
                assert!(edge(0) > edge(FOLDS.round / 2) + 0.004);
            }
            if tick == 30 {
                first = height(&g);
            }
        }
        let last = height(&g);
        assert!(last > first);
        last
    };
    assert!(measure(crate::SHEER) < measure(crate::LACE));
}

#[test]
fn compression_follows_the_local_roll_and_persists_at_rest() {
    use crate::tests::{limb, tube, AROUND};
    let (places, triangles) = tube(AROUND);
    for grain in [Grain { round: 32, row: 0.009 }, FOLDS] {
        let mut g =
            Garment::new(&places, &triangles, limb(&places, &triangles), crate::LACE, grain, [0., 0., -1.]).unwrap();
        g.set_compression(true);
        assert!(g.roll_cuff(0, 15., 0.015));
        for i in 1..=90 {
            g.drag([0., 0., -0.00135]);
            g.tick(0.);
            let profile = g.compression();
            assert_eq!(profile.len(), grain.round);
            assert!(profile.iter().all(|s| (0.0..=0.0045).contains(&s.depth)));
            let far = grain.round / 2;
            if i == 12 {
                assert!(profile[0].depth > 0.0001);
                assert!(profile[0].down > profile[far / 2].down);
                assert_eq!(profile[far].depth, 0.);
                assert!(g.limb.over(g.cloth.at()[far], 0).down < 0.003);
            }
            if i == 90 {
                assert!(profile[far].down > 0.05 && profile[far].down + 0.01 < profile[0].down);
                assert!(profile[far].depth > 0.001);
                assert!(g.strain() < 0.85);
            }
        }
        let t = g.let_go().unwrap();
        for _ in 0..210 {
            g.tick(t);
        }
        assert_eq!(g.moving(), 0);
        let sample = g.compression()[0];
        let (turn, down, normal) = g.support_location([0.05, 0., -sample.down]);
        assert!((down - sample.down).abs() < 0.0001 && normal[0] > 0.99);
        assert!(crate::Indent::at(g.compression(), turn, down) > 0.001);
        assert!(sample.depth > 0.001);
        assert_eq!(crate::Indent::at(g.compression(), 1., sample.down), sample.depth);
        assert_eq!(crate::Indent::at(g.compression(), 0., sample.down + 0.06), 0.);
        assert!(crate::Indent::at(g.compression(), 0., sample.down - 0.03) < 0.);
        // Catch an outer wrap, then unwind it from the same material column.
        assert!(!g.roll_cuff(12 * AROUND as usize, 15., 0.015));
        assert!(g.roll_cuff(4 * AROUND as usize, 15., 0.015));
        for _ in 0..100 {
            g.drag([0., 0., 0.00135]);
            g.tick(t);
        }
        assert_eq!(g.let_go(), Some(0.));
        assert!(g.compression().is_empty());
        g.again();
        assert!(g.roll_cuff(0, 15., 0.015));
        assert_eq!(g.compression()[0].depth, 0.);
        g.again();
        assert!(g.compression().is_empty());
    }
}
