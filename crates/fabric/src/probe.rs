// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! A frozen held substep for comparing parallel vertex block descent with
//! the production sweep. No graphics API or capture code in normal builds.
use super::*;

type Row = [f32; 4];
fn row([x, y, z]: P, w: f32) -> Row {
    [x, y, z, w]
}

/// Numerical inputs and two references for one 120 Hz solve. The rows
/// follow the structures in preview/solve.wgsl. All lengths are metres.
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

impl System {
    pub(crate) fn capture(c: &Cloth, w: &Weave, limb: &Limb, k: &Knit) -> Self {
        assert!(c.pinch.is_some(), "capture during a hold");
        let h = 1. / 120.;
        let mut serial = c.clone();
        serial.substep(w, limb, k, h, LIVE.sweeps);
        let mut sim = c.clone();
        sim.predict(w, limb, k, h);
        let positions = |s: &Cloth| s.at.iter().map(|&x| row(x, 0.)).collect();
        let mut out = Self {
            material: vec![
                [k.round, k.along, k.stiffens, k.shear],
                [k.thick, k.layer, PUSH, HOLD],
                [HAND, LIVE.sweeps as f32, 0., 0.],
            ],
            start: positions(&sim),
            production: positions(&serial),
            colored: vec![],
            vertices: vec![],
            faces: vec![],
            bends: vec![],
            contacts: vec![],
            order: vec![],
            groups: vec![],
        };
        let n = sim.at.len();
        let mut incident = vec![vec![]; n];
        for patch in &w.patches {
            for (i, &v) in patch.of.iter().enumerate() {
                incident[v as usize].push((patch, i));
            }
        }
        // A vertex reads every bend neighbor, both other corners and
        // all four members of every contact. Include reverse edges even
        // if the input rows are asymmetric. Fixed points never write.
        let mut graph = vec![vec![]; n];
        for (v, triangles) in incident.iter().enumerate() {
            let mut link = |u: u32| {
                let u = u as usize;
                if v != u && sim.awake[v] && sim.awake[u] {
                    graph[v].push(u);
                    graph[u].push(v);
                }
            };
            let face = out.faces.len() / 3;
            let bend = out.bends.len();
            let contact = out.contacts.len() / 5;
            for &(p, i) in triangles {
                let [a, b] = [(i + 1) % 3, (i + 2) % 3];
                link(p.of[a]);
                link(p.of[b]);
                out.faces.extend([
                    [p.of[a] as f32, p.of[b] as f32, p.area, 0.],
                    [p.round[i], p.round[a], p.round[b], 0.],
                    [p.along[i], p.along[a], p.along[b], 0.],
                ]);
            }
            for &(u, by) in w.bends.at(v) {
                link(u);
                out.bends.push([u as f32, by]);
            }
            for t in sim.layers.at(v) {
                t.of.into_iter().for_each(&mut link);
                out.contacts.extend([
                    t.of.map(|x| x as f32),
                    row(t.share, t.by),
                    row(t.normal, t.wide),
                    row(t.was, 0.),
                    row(t.shear, 0.),
                ]);
            }
            let skin = sim.skin[v];
            let (to, stiff, limit) =
                sim.pinch.as_ref().and_then(|p| p.of(v).map(|i| p.constraint(i))).unwrap_or(([0.; 3], 0., 0.));
            let hand = if !sim.hand_holds() {
                0.
            } else if sim.held[v] {
                2.
            } else if sim.hand > 0. {
                1.
            } else {
                0.
            };
            out.vertices.extend([
                [face as f32, (out.faces.len() / 3) as f32, bend as f32, out.bends.len() as f32],
                [contact as f32, (out.contacts.len() / 5) as f32, hand, w.area[v]],
                row(sim.toward[v], skin.heavy),
                row(skin.normal, skin.floor - skin.out),
                row(sim.grip[v], skin.rub),
                row(skin.way, skin.target),
                row(to, stiff),
                [limit, 0., 0., 0.],
            ]);
        }
        let mut colors = vec![usize::MAX; n];
        let mut groups: Vec<Vec<u32>> = vec![];
        for &v in &sim.pinch.as_ref().unwrap().order {
            if !sim.awake[v] {
                continue;
            }
            let color = (0..=groups.len()).find(|&i| graph[v].iter().all(|&u| colors[u] != i)).unwrap();
            colors[v] = color;
            if color == groups.len() {
                groups.push(vec![]);
            }
            groups[color].push(v as u32);
        }
        for group in groups {
            out.groups.push(group.len() as u32);
            out.order.extend(group);
        }
        for _ in 0..LIVE.sweeps {
            for &v in &out.order {
                let v = v as usize;
                sim.at[v] = sim.solve(w, k, v, h);
            }
        }
        out.colored = positions(&sim);
        out
    }
}
