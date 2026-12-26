// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! Numerical interchange for a colored parallel sweep. No graphics API here.
use super::*;

type Row = [f32; 4];
fn row([x, y, z]: P, w: f32) -> Row {
    [x, y, z, w]
}

/// Starts in a concatenated batch, measured in records, not bytes.
#[derive(Clone, Copy, Default)]
pub struct Offsets {
    pub points: u32,
    pub vertices: u32,
    pub faces: u32,
    pub bends: u32,
    pub contacts: u32,
}

/// Packed input for preview/solve.wgsl. Position records include sleeping
/// neighbors. Only awake vertices have dynamic rows (eight vec4 per row).
/// Bends and faces (three vec4 per record) are local and topology-dependent.
/// Contacts have five vec4 per record. Upload each color in order across
/// the batch, then repeat for each sweep. Groups store counts, not offsets.
#[derive(Default)]
pub struct Buffers {
    pub material: [[f32; 4]; 3],
    pub positions: Vec<Row>,
    pub vertices: Vec<Row>,
    pub faces: Vec<Row>,
    pub bends: Vec<[f32; 2]>,
    pub contacts: Vec<Row>,
    pub order: Vec<u32>,
    pub groups: Vec<u32>,
    ranges: Vec<[u32; 4]>,
    colors: Vec<usize>,
    used: Vec<usize>,
    cursor: Vec<usize>,
    ids: Vec<usize>,
    pub(crate) previous: (Vec<P>, Vec<u32>),
}

const DT: f32 = 1. / 120.;

impl Buffers {
    // Precompute face and bend rows in the original triangle order. A
    // split adds exactly one point and repair restores the original count.
    fn topology(&mut self, w: &Weave) {
        let n = w.worn.len();
        if self.ranges.len() == n {
            return;
        }
        self.ranges.clear();
        self.faces.clear();
        self.bends.clear();
        self.cursor.clear();
        self.cursor.resize(n, 0);
        for p in &w.patches {
            for &v in &p.of {
                self.cursor[v as usize] += 1;
            }
        }
        let mut start = 0;
        for (v, at) in self.cursor.iter_mut().enumerate() {
            let end = start + *at;
            *at = start;
            let bend = self.bends.len();
            self.bends.extend(w.bends.at(v).iter().map(|&(u, by)| [u as f32, by]));
            self.ranges.push([start as u32, end as u32, bend as u32, self.bends.len() as u32]);
            start = end;
        }
        self.faces.resize(3 * start, [0.; 4]);
        for p in &w.patches {
            for (i, &v) in p.of.iter().enumerate() {
                let [a, b] = [(i + 1) % 3, (i + 2) % 3];
                let j = 3 * self.cursor[v as usize];
                self.faces[j] = [p.of[a] as f32, p.of[b] as f32, p.area, 0.];
                self.faces[j + 1] = [p.round[i], p.round[a], p.round[b], 0.];
                self.faces[j + 2] = [p.along[i], p.along[a], p.along[b], 0.];
                self.cursor[v as usize] += 1;
            }
        }
    }

    fn pack(&mut self, sim: &Cloth, w: &Weave, k: &Knit, base: Offsets) {
        self.topology(w);
        self.material = [
            [k.round, k.along, k.stiffens, k.shear],
            [k.thick, k.layer, PUSH, HOLD],
            [HAND, LIVE.sweeps as f32, 0., 0.],
        ];
        self.positions.clear();
        self.positions.extend(sim.at.iter().map(|&x| row(x, 0.)));
        self.vertices.clear();
        self.contacts.clear();
        self.groups.clear();
        self.ids.clear();
        let n = sim.at.len();
        self.colors.resize(n, usize::MAX);
        self.colors.fill(usize::MAX);
        self.used.resize(n + 1, usize::MAX);
        self.used.fill(usize::MAX);
        let holds = sim.hand_holds();
        let home = sim.homing();
        for index in 0..n {
            let v = sim.pinch.as_ref().map_or(index, |p| p.order[index]);
            if !sim.awake[v] {
                continue;
            }
            // Adjacency and bend rows are symmetric. Layers lists each
            // contact on all four participants. Mark previously assigned
            // colors with this vertex's ID, avoiding per-point allocation.
            let mut forbid = |u: u32| {
                let color = self.colors[u as usize];
                if color != usize::MAX {
                    self.used[color] = v;
                }
            };
            for &u in w.near.at(v) {
                forbid(u);
            }
            for &(u, _) in w.bends.at(v) {
                forbid(u);
            }
            let contact = base.contacts + self.contacts.len() as u32 / 5;
            for t in sim.layers.at(v) {
                t.of.into_iter().for_each(&mut forbid);
                self.contacts.extend([
                    t.of.map(|x| x as f32),
                    row(t.share, t.by),
                    row(t.normal, t.wide),
                    row(t.was, 0.),
                    row(t.shear, 0.),
                ]);
            }
            let color = self.used.iter().position(|&id| id != v).unwrap();
            if color == self.groups.len() {
                self.groups.push(0);
            }
            self.groups[color] += 1;
            self.colors[v] = color;
            self.ids.push(v);
            let skin = sim.skin[v];
            let (mut to, stiff, limit) =
                sim.pinch.as_ref().and_then(|p| p.of(v).map(|i| p.constraint(i))).unwrap_or(([0.; 3], 0., 0.));
            let hand = if !holds {
                0.
            } else if sim.held[v] {
                2.
            } else if sim.hand > 0. {
                1.
            } else {
                0.
            };
            let mut firm = 0.;
            if home {
                firm = FIRM * w.area[v] * (1. + FIRMS * sim.rested);
                let before = sim.before[v];
                let off = sub(w.worn[v], before);
                to = add(before, scale(off, (SMOOTH * DT / norm(off).max(1e-9)).min(1.)));
            }
            let [a, b, c, d] = self.ranges[v];
            self.vertices.extend([
                [(a + base.faces) as f32, (b + base.faces) as f32, (c + base.bends) as f32, (d + base.bends) as f32],
                [contact as f32, (base.contacts + self.contacts.len() as u32 / 5) as f32, hand, w.area[v]],
                row(sim.toward[v], skin.heavy),
                row(skin.normal, skin.floor - skin.out),
                row(sim.grip[v], skin.rub),
                row(skin.way, skin.target),
                row(to, stiff),
                [limit, (v as u32 + base.points) as f32, base.points as f32, firm],
            ]);
        }
        self.cursor.clear();
        let mut start = 0;
        for &count in &self.groups {
            self.cursor.push(start);
            start += count as usize;
        }
        self.order.resize(start, 0);
        for (id, &v) in self.ids.iter().enumerate() {
            let cursor = &mut self.cursor[self.colors[v]];
            self.order[*cursor] = base.vertices + id as u32;
            *cursor += 1;
        }
    }

    pub(crate) fn prepare(
        &mut self,
        c: &mut Cloth,
        w: &Weave,
        l: &Limb,
        k: &Knit,
        travel: f32,
        offsets: Offsets,
    ) -> Option<f32> {
        let (target, by, damage) = c.begin(travel, DT, true, (w, l, k))?;
        c.move_hand(l, c.hand + (target - c.hand), by);
        self.previous.0.clone_from(&c.at);
        self.previous.1.clone_from(&c.ring);
        c.predict(w, l, k, DT);
        self.pack(c, w, k, offsets);
        Some(damage)
    }

    pub(crate) fn complete(&self, c: &mut Cloth, w: &Weave, k: &Knit, accept: bool) -> bool {
        // Validate the entire update before committing a single vertex.
        let valid = accept
            && self.ids.iter().all(|&v| {
                let [x, y, z, _] = self.positions[v];
                let delta = sub([x, y, z], c.at[v]);
                dot(delta, delta) < 0.25
            });
        if valid {
            for &v in &self.ids {
                let [x, y, z, _] = self.positions[v];
                c.at[v] = [x, y, z];
            }
        } else {
            c.relax(w, k, DT, LIVE.sweeps);
        }
        c.finish(w, k, DT);
        if let Some(p) = &mut c.pinch {
            p.slid(&c.at, &c.awake);
        }
        valid
    }
}

/// Frozen comparison of one held substep with both CPU sweep orders.
#[cfg(feature = "compute-probe")]
pub struct System {
    pub material: Vec<Row>,
    pub start: Vec<Row>,
    pub vertices: Vec<Row>,
    pub faces: Vec<Row>,
    pub bends: Vec<[f32; 2]>,
    pub contacts: Vec<Row>,
    pub order: Vec<u32>,
    pub groups: Vec<u32>,
    pub colored: Vec<Row>,
    pub production: Vec<Row>,
}

#[cfg(feature = "compute-probe")]
impl System {
    pub(crate) fn capture(c: &Cloth, w: &Weave, limb: &Limb, k: &Knit) -> Self {
        let mut serial = c.clone();
        serial.substep(w, limb, k, DT, LIVE.sweeps);
        let mut sim = c.clone();
        sim.predict(w, limb, k, DT);
        let mut out = Buffers::default();
        out.pack(&sim, w, k, Offsets::default());
        let positions = |s: &Cloth| s.at.iter().map(|&x| row(x, 0.)).collect();
        let order: Vec<_> = out.order.iter().map(|&i| out.ids[i as usize] as u32).collect();
        let mut vertices = vec![[0.; 4]; 8 * c.at.len()];
        for (i, &v) in out.ids.iter().enumerate() {
            vertices[8 * v..8 * v + 8].copy_from_slice(&out.vertices[8 * i..8 * i + 8]);
        }
        for _ in 0..LIVE.sweeps {
            for &v in &order {
                let v = v as usize;
                sim.at[v] = sim.solve(w, k, v, DT);
            }
        }
        Self {
            material: out.material.to_vec(),
            start: out.positions,
            vertices,
            faces: out.faces,
            bends: out.bends,
            contacts: out.contacts,
            order,
            groups: out.groups,
            colored: positions(&sim),
            production: positions(&serial),
        }
    }
}
