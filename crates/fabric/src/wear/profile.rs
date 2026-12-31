// SPDX-License-Identifier: GPL-3.0-or-later

//! Cross sections of the authored shell, in metres. Intersect edges at the
//! section plane so widely spaced rows and doubled UV seams give the same cut.
use super::{WearError, P};
use std::f32::consts::TAU;

const RAYS: usize = 64;
const PITCH: f32 = 0.006;
pub(super) const MIN_RADIUS: f32 = 0.003;
pub(super) const HEIGHT_M: std::ops::RangeInclusive<f32> = 0.05..=1.5;
const MAX_CUTS: usize = 1_000_000;
type XY = [f32; 2];
type Segment = [XY; 2];

pub(super) struct Profile {
    pub top: f32,
    pub length: f32,
    pub span: f32,
    rings: Vec<Section>,
    skin: Vec<Section>,
}

#[derive(Clone)]
struct Section {
    centre: XY,
    radius: [f32; RAYS],
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn cross(a: XY, b: XY) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

impl Section {
    fn cut(lines: &[Segment], rays: &[XY; RAYS]) -> Option<Self> {
        let mut low = [f32::INFINITY; 2];
        let mut high = [f32::NEG_INFINITY; 2];
        for p in lines.iter().flatten() {
            for j in 0..2 {
                low[j] = low[j].min(p[j]);
                high[j] = high[j].max(p[j]);
            }
        }
        let centre = std::array::from_fn(|k| (low[k] + high[k]) * 0.5);
        let mut radius = [0f32; RAYS];
        for &[a, b] in lines {
            let origin = [a[0] - centre[0], a[1] - centre[1]];
            let edge = [b[0] - a[0], b[1] - a[1]];
            for (r, &ray) in radius.iter_mut().zip(rays) {
                let area = cross(ray, edge);
                if area.abs() < f32::EPSILON {
                    continue;
                }
                let t = cross(origin, ray) / area;
                if (-1e-5..=1.00001).contains(&t) {
                    *r = r.max(cross(origin, edge) / area);
                }
            }
        }
        // Reject disconnected sides and thin strips. Leave open notches at
        // the cuff to the first complete section below them.
        let valid = |k: usize| radius[k] >= MIN_RADIUS;
        if (0..RAYS).filter(|&k| valid(k)).count() < RAYS * 7 / 8 {
            return None;
        }
        let mut filled = radius;
        for (k, r) in filled.iter_mut().enumerate().filter(|(k, _)| !valid(*k)) {
            let l = (1..RAYS).find(|d| valid((k + RAYS - d) % RAYS))?;
            let h = (1..RAYS).find(|d| valid((k + d) % RAYS))?;
            *r = mix(radius[(k + RAYS - l) % RAYS], radius[(k + h) % RAYS], l as f32 / (l + h) as f32);
        }
        Some(Self { centre, radius: filled })
    }

    fn reach(&self, turn: f32) -> f32 {
        let at = turn * RAYS as f32;
        let i = at as usize % RAYS;
        mix(self.radius[i], self.radius[(i + 1) % RAYS], at.fract())
    }
}

fn slice(points: &[P], faces: &[[u32; 3]], top: f32, length: f32, rows: usize) -> Result<Vec<Vec<Segment>>, WearError> {
    let pitch = length / rows as f32;
    let mut cuts = vec![Vec::new(); rows];
    let mut count = 0;
    for face in faces {
        let p = face.map(|i| points[i as usize]);
        let bands = p.map(|q| (((top - q[2]) / pitch) as usize).min(rows));
        let start = *bands.iter().min().unwrap();
        let end = *bands.iter().max().unwrap();
        for (row, lines) in cuts.iter_mut().enumerate().take(end + 1).skip(start) {
            let z = top - (row as f32 + 0.5) * pitch;
            let mut hits = (0..3).filter_map(|k| {
                let (a, b) = (p[k], p[(k + 1) % 3]);
                if (a[2] > z) == (b[2] > z) {
                    return None;
                }
                let t = (z - a[2]) / (b[2] - a[2]);
                Some([mix(a[0], b[0], t), mix(a[1], b[1], t)])
            });
            if let (Some(a), Some(b)) = (hits.next(), hits.next()) {
                count += 1;
                if count > MAX_CUTS {
                    return Err(WearError::Budget);
                }
                lines.push([a, b]);
            }
        }
    }
    Ok(cuts)
}

impl Profile {
    pub fn new(points: &[P], faces: &[[u32; 3]]) -> Result<Self, WearError> {
        if points.is_empty()
            || points.iter().flatten().any(|v| !v.is_finite())
            || faces.iter().flatten().any(|&v| v as usize >= points.len())
        {
            return Err(WearError::Geometry);
        }
        let top = points.iter().map(|p| p[2]).fold(f32::NEG_INFINITY, f32::max);
        let bottom = points.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
        let length = top - bottom;
        if !HEIGHT_M.contains(&length) {
            return Err(WearError::NotTube);
        }
        let rows = (length / PITCH).ceil() as usize;
        let cuts = slice(points, faces, top, length, rows)?;
        let rays = std::array::from_fn(|i| {
            let (s, c) = (TAU * i as f32 / RAYS as f32).sin_cos();
            [c, s]
        });
        let sections: Vec<_> = cuts.iter().map(|lines| Section::cut(lines, &rays)).collect();
        let first = sections.iter().position(Option::is_some).ok_or(WearError::NotTube)?;
        if first > rows / 4 || sections.iter().flatten().count() < rows * 2 / 3 {
            return Err(WearError::NotTube);
        }
        let mut previous = sections[first].clone().unwrap();
        let rings = sections
            .into_iter()
            .map(|s| {
                if let Some(s) = s {
                    previous = s
                };
                previous.clone()
            })
            .collect();
        // A single width for the binding keeps seams and trim on the same
        // field. Use the upper tail of triangle heights, excluding outliers.
        let mut spans: Vec<_> = faces
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| points[i as usize][2]);
                a.max(b).max(c) - a.min(b).min(c)
            })
            .collect();
        let rank = spans.len() * 95 / 100;
        let span = (*spans.select_nth_unstable_by(rank, f32::total_cmp).1).clamp(0.004, 0.025);
        Ok(Self { top, length, rings, skin: Vec::new(), span })
    }

    // A garment may cover only one limb of a complete body. Cast from
    // its centreline and take the first intersection on each ray. Reject
    // open or remote sections instead of picking up the opposite leg.
    pub fn support(&mut self, points: &[P], faces: &[[u32; 3]]) -> Result<usize, WearError> {
        if points.is_empty()
            || faces.is_empty()
            || points.iter().flatten().any(|v| !v.is_finite())
            || faces.iter().flatten().any(|&v| v as usize >= points.len())
        {
            return Err(WearError::Geometry);
        }
        let cuts = slice(points, faces, self.top, self.length, self.rings.len())?;
        let mut skin = self.rings.clone();
        let rays: [XY; RAYS] = std::array::from_fn(|i| {
            let (s, c) = (TAU * i as f32 / RAYS as f32).sin_cos();
            [c, s]
        });
        let mut covered = 0;
        for (ring, lines) in skin.iter_mut().zip(cuts) {
            let mut nearest = [f32::INFINITY; RAYS];
            for [a, b] in lines {
                let origin = [a[0] - ring.centre[0], a[1] - ring.centre[1]];
                let edge = [b[0] - a[0], b[1] - a[1]];
                for (r, &ray) in nearest.iter_mut().zip(&rays) {
                    let det = cross(ray, edge);
                    if det.abs() < f32::EPSILON {
                        continue;
                    }
                    let t = cross(origin, ray) / det;
                    let hit = cross(origin, edge) / det;
                    if (-1e-5..=1.00001).contains(&t) && hit > MIN_RADIUS {
                        *r = r.min(hit)
                    }
                }
            }
            // Require almost a full circumference within 12 mm of the shell.
            const FIT_GAP: f32 = 0.012;
            let good = |i: usize| (nearest[i] - ring.radius[i]).abs() <= FIT_GAP;
            if (0..RAYS).filter(|&i| good(i)).count() >= RAYS * 7 / 8 {
                covered += 1;
                ring.radius = std::array::from_fn(|i| if good(i) { nearest[i] } else { ring.radius[i] });
            }
        }
        // Ignore small accessories crossing a handful of cuts.
        if covered * 2 < skin.len() {
            return Err(WearError::NotTube);
        }
        if self.body_bound() {
            return Err(WearError::Ambiguous);
        }
        self.skin = skin;
        Ok(covered)
    }

    pub fn floor(&self, depth: f32) -> Sample<'_> {
        self.interpolate(depth, if self.skin.is_empty() { &self.rings } else { &self.skin })
    }
    pub fn body_bound(&self) -> bool {
        !self.skin.is_empty()
    }
    pub fn sample(&self, depth: f32) -> Sample<'_> {
        self.interpolate(depth, &self.rings)
    }
    fn interpolate<'a>(&self, depth: f32, rings: &'a [Section]) -> Sample<'a> {
        let row = (depth / self.length * rings.len() as f32 - 0.5).clamp(0., (rings.len() - 1) as f32);
        let lo = row as usize;
        let hi = (lo + 1).min(rings.len() - 1);
        let (a, b, t) = (&rings[lo], &rings[hi], row.fract());
        Sample { centre: std::array::from_fn(|i| mix(a.centre[i], b.centre[i], t)), a, b, t }
    }
}

pub(super) struct Sample<'a> {
    pub centre: XY,
    a: &'a Section,
    b: &'a Section,
    t: f32,
}
impl Sample<'_> {
    pub fn mean(&self) -> f32 {
        mix(self.a.radius.iter().sum::<f32>(), self.b.radius.iter().sum::<f32>(), self.t) / RAYS as f32
    }
    pub fn reach(&self, turn: f32) -> f32 {
        mix(self.a.reach(turn), self.b.reach(turn), self.t)
    }
}
