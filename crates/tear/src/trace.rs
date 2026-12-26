// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::cloth::{add, cross, dot, length, scale, sub, unit, Cloth, NONE, V3};
use crate::flow::Flow;

const APART: f32 = 3.0;
const SMOOTHED: usize = 12;
const STEPS: usize = 1 << 16;
const AHEAD: f32 = 1e-5;
const ON_EDGE: f32 = 1e-4;
const AT_CORNER: f32 = 0.05;
const FAN: usize = 32;
const ALONG_EDGE: f32 = 0.5;
const INWARD: f32 = 1e-3;

pub(crate) struct Line {
    pub points: Vec<V3>,
    pub normals: Vec<V3>,
    pub alongs: Vec<f32>,
    pub stopped: (Option<f32>, Option<f32>),
}

pub(crate) fn line(
    cloth: &Cloth,
    flow: &Flow,
    start: (u32, V3),
    (up, above): (f32, f32),
    (down, below): (f32, f32),
) -> Line {
    let way = |climbs: f32, reach: f32, least: f32| {
        let (mut path, ran) = traced(cloth, flow, start, climbs, reach + least);
        if ran.is_some_and(|ran| ran < least) {
            straightened(&mut path, climbs, least - ran.unwrap_or(0.0));
        }
        (sampled(&path), ran)
    };
    let ((upward, up), (downward, down)) = (way(1.0, up, above), way(-1.0, down, below));
    let below = downward.len() - 1;
    let mut line: Vec<(V3, V3)> = downward.into_iter().rev().chain(upward.into_iter().skip(1)).collect();
    for _ in 0..SMOOTHED {
        let was = line.clone();
        for i in 1..was.len().saturating_sub(1) {
            let mixed =
                |k: fn(&(V3, V3)) -> V3| scale(add(add(k(&was[i - 1]), k(&was[i + 1])), scale(k(&was[i]), 2.0)), 0.25);
            line[i] = (mixed(|s| s.0), mixed(|s| s.1));
        }
    }
    let mut alongs = vec![0.0f32; line.len()];
    for i in below + 1..line.len() {
        alongs[i] = alongs[i - 1] + length(sub(line[i].0, line[i - 1].0));
    }
    for i in (0..below).rev() {
        alongs[i] = alongs[i + 1] - length(sub(line[i].0, line[i + 1].0));
    }
    let (points, normals) = line.into_iter().unzip();
    Line { points, normals, alongs, stopped: (up, down) }
}

fn straightened(path: &mut Vec<(V3, V3)>, climbs: f32, by: f32) {
    let (end, normal) = path[path.len() - 1];
    let ran = path.iter().rev().find_map(|p| unit(sub(end, p.0)));
    let across = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].map(|axis| cross(normal, axis));
    let level = if dot(across[0], across[0]) > dot(across[1], across[1]) { across[0] } else { across[1] };
    if let Some(ahead) = ran.or_else(|| unit(scale(level, climbs))) {
        path.push((add(end, scale(ahead, by)), normal));
    }
}

fn sampled(path: &[(V3, V3)]) -> Vec<(V3, V3)> {
    let mut out = vec![path[0]];
    let mut next = APART;
    for w in path.windows(2) {
        let long = length(sub(w[1].0, w[0].0));
        while next <= long {
            out.push((add(w[0].0, scale(sub(w[1].0, w[0].0), next / long)), w[0].1));
            next += APART;
        }
        next -= long;
    }
    if next < APART - ON_EDGE {
        out.extend(path.last().copied());
    }
    out
}

fn wale(flow: &Flow, t: u32, climbs: f32) -> Option<V3> {
    unit(scale(flow.wales[t as usize], climbs))
}

fn traced(
    cloth: &Cloth,
    flow: &Flow,
    (start, from): (u32, V3),
    climbs: f32,
    reach: f32,
) -> (Vec<(V3, V3)>, Option<f32>) {
    let mut points = vec![(from, cloth.normals[start as usize])];
    let [a, b, c] = cloth.corners(start);
    let middle = scale(add(a, add(b, c)), 1.0 / 3.0);
    let inside = add(from, scale(sub(middle, from), INWARD));
    let (mut t, mut p, mut left, mut entered) = (start, inside, reach, usize::MAX);
    for _ in 0..STEPS {
        if left <= 0.0 {
            return (points, None);
        }
        let Some(d) = wale(flow, t, climbs) else { break };
        let n = cloth.normals[t as usize];
        let corners = cloth.corners(t);
        let mut exit: Option<(f32, usize)> = None;
        for i in (0..3).filter(|&i| i != entered) {
            let (e0, e1) = (corners[i], corners[(i + 1) % 3]);
            let e = sub(e1, e0);
            let w = sub(e0, p);
            let across = dot(cross(d, e), n);
            if across.abs() < 1e-12 {
                continue;
            }
            let s = dot(cross(w, e), n) / across;
            let u = dot(cross(w, d), n) / across;
            if s > AHEAD && (-ON_EDGE..=1.0 + ON_EDGE).contains(&u) && exit.is_none_or(|(best, _)| s < best) {
                exit = Some((s, i));
            }
        }
        let Some((s, i)) = exit else {
            match unstuck(cloth, flow, (t, p, entered), climbs) {
                Some(Onward::Into(f, corner)) if f != t => (t, p, entered) = (f, corner, usize::MAX),
                Some(Onward::Along(f, to)) => {
                    let long = length(sub(to, p));
                    if long >= left {
                        points.push((add(p, scale(sub(to, p), left / long)), n));
                        return (points, None);
                    }
                    (t, p, entered, left) = (f, to, usize::MAX, left - long);
                    points.push((p, n));
                }
                _ => break,
            }
            continue;
        };
        if s >= left {
            points.push((add(p, scale(d, left)), n));
            return (points, None);
        }
        p = add(p, scale(d, s));
        left -= s;
        points.push((p, n));
        let next = cloth.next[t as usize][i];
        if next == NONE {
            break;
        }
        let edge = [cloth.triangles[t as usize][i], cloth.triangles[t as usize][(i + 1) % 3]];
        let tri = cloth.triangles[next as usize];
        entered = (0..3)
            .find(|&j| [tri[(j + 1) % 3], tri[j]] == edge || [tri[j], tri[(j + 1) % 3]] == edge)
            .unwrap_or(usize::MAX);
        t = next;
    }
    (points, Some(reach - left))
}

enum Onward {
    Into(u32, V3),
    Along(u32, V3),
}

fn unstuck(cloth: &Cloth, flow: &Flow, (t, p, entered): (u32, V3, usize), climbs: f32) -> Option<Onward> {
    let corners = cloth.corners(t);
    if let Some(k) = (0..3).find(|&k| length(sub(corners[k], p)) <= AT_CORNER) {
        return fan(cloth, flow, t, (cloth.triangles[t as usize][k], corners[k]), climbs);
    }
    let ends = (entered < 3).then(|| [entered, (entered + 1) % 3])?;
    let height = |k: usize| climbs * flow.rise[cloth.triangles[t as usize][k] as usize];
    let to = if height(ends[1]) >= height(ends[0]) { ends[1] } else { ends[0] };
    Some(Onward::Along(t, corners[to]))
}

fn fan(cloth: &Cloth, flow: &Flow, t: u32, (vertex, at): (u32, V3), climbs: f32) -> Option<Onward> {
    let (mut seen, mut ahead) = (Vec::new(), vec![t]);
    let mut best: Option<(f32, u32, V3)> = None;
    while let Some(f) = ahead.pop() {
        if seen.contains(&f) || seen.len() >= FAN {
            continue;
        }
        seen.push(f);
        let Some(k) = cloth.triangles[f as usize].iter().position(|&v| v == vertex) else { continue };
        let corners = cloth.corners(f);
        let (e1, e2) = (sub(corners[(k + 1) % 3], corners[k]), sub(corners[(k + 2) % 3], corners[k]));
        let n = cloth.normals[f as usize];
        if let Some(d) = wale(flow, f, climbs) {
            if dot(cross(e1, d), n) >= 0.0 && dot(cross(d, e2), n) >= 0.0 {
                return Some(Onward::Into(f, at));
            }
            for (e, to) in [(e1, corners[(k + 1) % 3]), (e2, corners[(k + 2) % 3])] {
                let along = unit(e).map_or(-1.0, |e| dot(e, d));
                if along >= ALONG_EDGE && best.is_none_or(|(most, ..)| along > most) {
                    best = Some((along, f, to));
                }
            }
        }
        ahead.extend([k, (k + 2) % 3].map(|i| cloth.next[f as usize][i]).into_iter().filter(|&next| next != NONE));
    }
    best.map(|(_, f, to)| Onward::Along(f, to))
}
