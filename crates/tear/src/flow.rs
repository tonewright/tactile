// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use contour_sparse::Cholesky;
use union_find::UnionFind;

use crate::cloth::{cross, dot, length, scale, sub, unit, Cloth, V3};

const LOOSEST: f64 = 1e-3;
const TIGHTEST: f64 = 10.0;
const OUT_AND_UP: f32 = 0.5;
const A_WHOLE_LOOP: f32 = 0.2;
const A_REAL_LOOP: f32 = 0.5;

pub(crate) struct Flow {
    pub rise: Vec<f32>,
    pub wales: Vec<V3>,
    pub edge: Vec<u32>,
    pub part: Vec<u32>,
}

struct Rim {
    a: u32,
    b: u32,
    long: f32,
    out: V3,
}

pub(crate) fn flow(cloth: &Cloth, up: V3) -> Flow {
    let points = cloth.points.len();
    let mut parts = UnionFind::new(points);
    cloth.triangles.iter().for_each(|t| {
        parts.join(t[0] as usize, t[1] as usize);
        parts.join(t[1] as usize, t[2] as usize);
    });
    let of_point: Vec<u32> = parts.roots().into_iter().map(|v| v as u32).collect();
    let rims = rims(cloth);
    let mut pinned = vec![false; points];
    hung(&rims, &of_point, up, cloth, &mut pinned);
    let rise = risen(cloth, &pinned).unwrap_or_else(|| cloth.points.iter().map(|&p| f64::from(dot(p, up))).collect());
    let wales = (0..cloth.triangles.len()).map(|t| slope(cloth, t, &rise)).collect();
    let mut edge: Vec<u32> = rims.iter().flat_map(|r| [r.a, r.b]).collect();
    edge.sort_unstable();
    edge.dedup();
    Flow {
        rise: rise.into_iter().map(|r| r as f32).collect(),
        wales,
        edge,
        part: cloth.triangles.iter().map(|t| of_point[t[0] as usize]).collect(),
    }
}

struct Edge<'a> {
    long: f32,
    height: f32,
    rims: &'a [(u32, usize, &'a Rim)],
}

fn rims(cloth: &Cloth) -> Vec<Rim> {
    let rim = |&(t, i): &(u32, u32)| {
        let (tri, i) = (cloth.triangles[t as usize], i as usize);
        let (a, b) = (tri[i], tri[(i + 1) % 3]);
        let along = sub(cloth.points[b as usize], cloth.points[a as usize]);
        Some(Rim { a, b, long: length(along), out: unit(cross(along, cloth.normals[t as usize]))? })
    };
    cloth.open.iter().filter_map(rim).collect()
}

fn hung(rims: &[Rim], of_point: &[u32], up: V3, cloth: &Cloth, pinned: &mut [bool]) {
    let mut loops = UnionFind::new(of_point.len());
    rims.iter().for_each(|r| loops.join(r.a as usize, r.b as usize));
    let mut by: Vec<(u32, usize, &Rim)> =
        rims.iter().map(|r| (of_point[r.a as usize], loops.root(r.a as usize), r)).collect();
    by.sort_by_key(|&(part, edge, _)| (part, edge));
    for part in by.chunk_by(|a, b| a.0 == b.0) {
        let edges: Vec<Edge> = part
            .chunk_by(|a, b| a.1 == b.1)
            .map(|rims| {
                let long: f32 = rims.iter().map(|(_, _, r)| r.long).sum();
                let high: f32 = rims.iter().map(|(_, _, r)| r.long * dot(cloth.points[r.a as usize], up)).sum();
                Edge { long, height: high / long.max(f32::MIN_POSITIVE), rims }
            })
            .collect();
        let longest = edges.iter().map(|e| e.long).fold(0.0, f32::max);
        let Some(Edge { long, rims, .. }) =
            edges.into_iter().filter(|e| e.long >= longest * A_REAL_LOOP).max_by(|a, b| a.height.total_cmp(&b.height))
        else {
            continue;
        };
        let upward: f32 = rims.iter().filter(|(_, _, r)| dot(r.out, up) > OUT_AND_UP).map(|(_, _, r)| r.long).sum();
        for (_, _, r) in rims.iter().filter(|(_, _, r)| upward < long * A_WHOLE_LOOP || dot(r.out, up) > OUT_AND_UP) {
            pinned[r.a as usize] = true;
            pinned[r.b as usize] = true;
        }
    }
    let mut highest: Vec<Option<u32>> = vec![None; of_point.len()];
    let mut held = vec![false; of_point.len()];
    for v in 0..of_point.len() as u32 {
        let part = of_point[v as usize] as usize;
        held[part] |= pinned[v as usize];
        if highest[part].is_none_or(|h| dot(cloth.points[v as usize], up) > dot(cloth.points[h as usize], up)) {
            highest[part] = Some(v);
        }
    }
    for v in highest.iter().zip(&held).filter(|(_, &held)| !held).filter_map(|(v, _)| *v) {
        pinned[v as usize] = true;
    }
}

fn risen(cloth: &Cloth, pinned: &[bool]) -> Option<Vec<f64>> {
    let mut row = vec![usize::MAX; pinned.len()];
    let mut free = 0;
    for (row, _) in row.iter_mut().zip(pinned).filter(|(_, &pinned)| !pinned) {
        *row = free;
        free += 1;
    }
    let mut lower = Vec::with_capacity(cloth.triangles.len() * 6);
    let mut let_in = vec![[0.0f64; 3]; free];
    for t in 0..cloth.triangles.len() as u32 {
        let tri = cloth.triangles[t as usize];
        let at = cloth.corners(t);
        let third = f64::from(cloth.area(t)) / 3.0;
        for i in 0..3 {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            let (e, f) = (sub(at[j], at[i]), sub(at[k], at[i]));
            let tied = (f64::from(dot(e, f)) / f64::from(length(cross(e, f))).max(1e-9) / 2.0).clamp(LOOSEST, TIGHTEST);
            let (a, b) = (row[tri[j] as usize], row[tri[k] as usize]);
            [a, b].into_iter().filter(|&v| v != usize::MAX).for_each(|v| lower.push((v, v, tied)));
            if a != usize::MAX && b != usize::MAX {
                lower.push((a.max(b), a.min(b), -tied));
            }
            if let Some(heat) = let_in.get_mut(row[tri[i] as usize]) {
                heat[0] += third;
            }
        }
    }
    let solved = Cholesky::factor(free, &lower)?.solve(&let_in);
    Some(row.iter().map(|&r| solved.get(r).map_or(0.0, |s| -s[0])).collect())
}

fn slope(cloth: &Cloth, t: usize, rise: &[f64]) -> V3 {
    let [a, b, c] = cloth.corners(t as u32);
    let [ra, rb, rc] = cloth.triangles[t].map(|v| rise[v as usize]);
    let n = cloth.normals[t];
    let along = |edge: V3, by: f32| scale(cross(n, edge), by);
    let (pb, pc) = (along(sub(a, c), (rb - ra) as f32), along(sub(b, a), (rc - ra) as f32));
    unit([pb[0] + pc[0], pb[1] + pc[1], pb[2] + pc[2]]).unwrap_or([0.0; 3])
}
