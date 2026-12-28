// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::{OFF_AN_EDGE, OTHER_SIDE, TRIES};

pub(crate) const NONE: u32 = u32::MAX;
const POINT_GRAIN: f32 = 1e-3;

pub(crate) type V3 = [f32; 3];

pub(crate) use contour_math::single::{add, cross, dot, norm as length, scale, sub, unit};

pub(crate) struct Cloth {
    pub points: Vec<V3>,
    pub uvs: Vec<[[f32; 2]; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub next: Vec<[u32; 3]>,
    pub open: Vec<(u32, u32)>,
    pub normals: Vec<V3>,
}

pub(crate) struct Near {
    pub triangle: u32,
    pub point: V3,
    pub away: f32,
}

impl Cloth {
    pub(crate) fn of(positions: &[V3], uvs: &[[f32; 2]], triangles: &[[u32; 3]], mm: f32) -> Cloth {
        let mut cloth = Cloth {
            points: Vec::new(),
            uvs: Vec::new(),
            triangles: Vec::new(),
            next: Vec::new(),
            open: Vec::new(),
            normals: Vec::new(),
        };
        let readable = |v: u32| {
            uvs.get(v as usize).is_some_and(|uv| uv.iter().all(|x| x.is_finite()))
                && positions.get(v as usize).is_some_and(|p| scale(*p, mm).iter().all(|x| x.is_finite()))
        };
        let mut renamed = vec![NONE; positions.len()];
        let mut met: Vec<u32> = Vec::new();
        for &v in triangles.iter().flat_map(|t| t.iter().take_while(|&&v| readable(v))) {
            if renamed[v as usize] == NONE {
                renamed[v as usize] = met.len() as u32;
                met.push(v);
            }
        }
        let keys: Vec<[i64; 3]> =
            met.iter().map(|&v| scale(positions[v as usize], mm).map(|x| (x / POINT_GRAIN).round() as i64)).collect();
        let mut order: Vec<u32> = (0..met.len() as u32).collect();
        order.sort_unstable_by_key(|&i| (keys[i as usize], i));
        let mut first = vec![0u32; met.len()];
        for (i, &at) in order.iter().enumerate() {
            first[at as usize] = if i > 0 && keys[order[i - 1] as usize] == keys[at as usize] {
                first[order[i - 1] as usize]
            } else {
                at
            };
        }
        let mut point = vec![NONE; met.len()];
        for (i, &v) in met.iter().enumerate() {
            if first[i] as usize == i {
                point[i] = cloth.points.len() as u32;
                cloth.points.push(scale(positions[v as usize], mm));
            }
            renamed[v as usize] = point[first[i] as usize];
        }
        for triangle in triangles {
            if !triangle.iter().all(|&v| readable(v)) {
                continue;
            }
            let [a, b, c] = triangle.map(|v| renamed[v as usize]);
            if a == b || b == c || a == c {
                continue;
            }
            let [pa, pb, pc] = [a, b, c].map(|v| cloth.points[v as usize]);
            let Some(normal) = unit(cross(sub(pb, pa), sub(pc, pa))) else { continue };
            cloth.triangles.push([a, b, c]);
            cloth.uvs.push(triangle.map(|v| uvs[v as usize]));
            cloth.normals.push(normal);
        }
        if cloth.linked() {
            cloth.once();
            cloth.linked();
        }
        cloth
    }

    fn once(&mut self) {
        let mut met = std::collections::HashSet::new();
        let kept: Vec<bool> = (0..self.triangles.len())
            .map(|t| {
                let mut corners: [_; 3] =
                    std::array::from_fn(|k| (self.triangles[t][k], self.uvs[t][k].map(f32::to_bits)));
                corners.sort_unstable();
                met.insert(corners)
            })
            .collect();
        let mut at = kept.iter();
        self.triangles.retain(|_| *at.next().unwrap());
        at = kept.iter();
        self.uvs.retain(|_| *at.next().unwrap());
        at = kept.iter();
        self.normals.retain(|_| *at.next().unwrap());
    }

    fn linked(&mut self) -> bool {
        let mut edges: Vec<(u64, u32, u32)> = Vec::with_capacity(self.triangles.len() * 3);
        for (t, tri) in self.triangles.iter().enumerate() {
            for i in 0..3 {
                let (a, b) = (tri[i], tri[(i + 1) % 3]);
                edges.push(((u64::from(a.min(b)) << 32) | u64::from(a.max(b)), t as u32, i as u32));
            }
        }
        edges.sort_unstable();
        let mut crowded = false;
        self.next = vec![[NONE; 3]; self.triangles.len()];
        self.open.clear();
        for group in edges.chunk_by(|a, b| a.0 == b.0) {
            match group {
                [(_, t, i)] => self.open.push((*t, *i)),
                [(_, t, i), (_, u, j)] => {
                    self.next[*t as usize][*i as usize] = *u;
                    self.next[*u as usize][*j as usize] = *t;
                }
                _ => crowded = true,
            }
        }
        crowded
    }

    pub(crate) fn corners(&self, t: u32) -> [V3; 3] {
        self.triangles[t as usize].map(|v| self.points[v as usize])
    }

    pub(crate) fn nearest(&self, to: V3) -> Option<Near> {
        let mut best: Option<Near> = None;
        for t in 0..self.triangles.len() as u32 {
            let point = closest_on_triangle(to, self.corners(t));
            let away = length(sub(point, to));
            if best.as_ref().is_none_or(|b| away < b.away) {
                best = Some(Near { triangle: t, point, away });
            }
        }
        best
    }

    pub(crate) fn area(&self, t: u32) -> f32 {
        let [a, b, c] = self.corners(t);
        length(cross(sub(b, a), sub(c, a))) / 2.0
    }

    pub(crate) fn uv_area(&self, t: u32) -> f32 {
        let [a, b, c] = self.uvs[t as usize];
        ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() / 2.0
    }

    pub(crate) fn scattered(&self, count: u32, seed: u32, edge: &[u32]) -> Vec<(u32, V3)> {
        let mut total = 0.0f64;
        let running: Vec<f64> = (0..self.triangles.len() as u32)
            .map(|t| {
                total += f64::from(self.area(t));
                total
            })
            .collect();
        if total <= 0.0 {
            return Vec::new();
        }
        let mut rng = Draws(u64::from(seed).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0xd1b5_4a32_d192_ed03);
        let mut one = || {
            let pick = rng.next() * total;
            let t = running.partition_point(|&r| r < pick).min(running.len() - 1) as u32;
            let (mut r1, mut r2) = (rng.next() as f32, rng.next() as f32);
            if r1 + r2 > 1.0 {
                (r1, r2) = (1.0 - r1, 1.0 - r2);
            }
            let [a, b, c] = self.corners(t);
            (t, add(a, add(scale(sub(b, a), r1), scale(sub(c, a), r2))))
        };
        let mut placed: Vec<(u32, V3)> = Vec::new();
        for _ in 0..count {
            let mut best: Option<(f32, (u32, V3))> = None;
            for _ in 0..TRIES {
                let (t, p) = one();
                let near = |to: V3| length(sub(to, p));
                let off = edge.iter().map(|&v| near(self.points[v as usize])).fold(OFF_AN_EDGE, f32::min);
                let turned =
                    |other: u32| (1.0 - dot(self.normals[t as usize], self.normals[other as usize])) * OTHER_SIDE;
                let apart = placed.iter().map(|&(o, q)| near(q) + turned(o)).fold(f32::MAX, f32::min);
                let score = if off < OFF_AN_EDGE { off - OFF_AN_EDGE } else { apart };
                if best.is_none_or(|(most, _)| score > most) {
                    best = Some((score, (t, p)));
                }
            }
            placed.extend(best.map(|(_, one)| one));
        }
        placed
    }
}

// Keep the SplitMix64 sequence stable so a saved seed reproduces the same scatter.
struct Draws(u64);

impl Draws {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

pub(crate) fn closest_on_triangle(p: V3, [a, b, c]: [V3; 3]) -> V3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return add(a, scale(ab, d1 / (d1 - d3)));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return add(a, scale(ac, d2 / (d2 - d6)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return add(b, scale(sub(c, b), (d4 - d3) / ((d4 - d3) + (d5 - d6))));
    }
    let denom = 1.0 / (va + vb + vc);
    add(a, add(scale(ab, vb * denom), scale(ac, vc * denom)))
}
