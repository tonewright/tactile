// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use contour_math::single::{cross, dot, norm};

/// Rows that take a place to the screen's clip space, a row a coordinate and the fourth the place's own: the clip of `p`
/// is `p.x * rows[0] + p.y * rows[1] + p.z * rows[2] + rows[3]`.
pub type Clip = [[f32; 4]; 4];

type P = [f32; 3];

// A limb seen at a tenth of the rate it is seen across is within six degrees of pointing at the camera, where its place
// cannot be read from the screen.
const END_ON: f32 = 0.1;

fn clip_of(rows: &Clip, p: P) -> [f32; 4] {
    std::array::from_fn(|k| p[0] * rows[0][k] + p[1] * rows[1][k] + p[2] * rows[2][k] + rows[3][k])
}

fn turned(rows: &Clip, way: P) -> [f32; 4] {
    std::array::from_fn(|k| way[0] * rows[0][k] + way[1] * rows[1][k] + way[2] * rows[2][k])
}

fn screen(c: [f32; 4]) -> [f32; 2] {
    [(c[0] / c[3] + 1.0) * 0.5, (1.0 - c[1] / c[3]) * 0.5]
}

/// Where `p` lies on screen, or `None` behind the camera.
pub fn on_screen(rows: &Clip, p: P) -> Option<[f32; 2]> {
    let c = clip_of(rows, p);
    (c[3] > 0.0).then(|| screen(c))
}

/// Where a point at `at` goes when the pointer over it moves by `moved`: the place as deep from the camera whose clip
/// lies under the pointer, so it moves in the plane facing the camera. `None` behind the camera or past its edge.
pub fn carried(rows: &Clip, at: P, moved: [f32; 2]) -> Option<P> {
    let c = clip_of(rows, at);
    if c[3] <= 0.0 {
        return None;
    }
    let [x, y] = screen(c);
    let (nx, ny) = (2.0 * (x + moved[0]) - 1.0, 1.0 - 2.0 * (y + moved[1]));
    let column = |k: usize| [rows[0][k], rows[1][k], rows[2][k]];
    let a = [column(0), column(1), column(3)];
    let b = [nx * c[3] - rows[3][0], ny * c[3] - rows[3][1], c[3] - rows[3][3]];
    solved(a, b)
}

fn solved(a: [P; 3], b: P) -> Option<P> {
    let (r0, r1, r2) = (cross(a[1], a[2]), cross(a[2], a[0]), cross(a[0], a[1]));
    let det = dot(a[0], r0);
    if det.abs() < f32::EPSILON * dot(a[0], a[0]).max(f32::MIN_POSITIVE) {
        return None;
    }
    Some(std::array::from_fn(|i| (b[0] * r0[i] + b[1] * r1[i] + b[2] * r2[i]) / det))
}

/// How far along `way` a point at `at` goes for the pointer's move `moved`: the least squares fit of its move on screen,
/// damped so a limb that points at the camera moves nothing rather than leaping.
pub fn along(rows: &Clip, at: P, way: P, moved: [f32; 2]) -> f32 {
    let c = clip_of(rows, at);
    if c[3] <= 0.0 {
        return 0.0;
    }
    let rate = |way: P| {
        let t = turned(rows, way);
        let w = 2.0 * c[3] * c[3];
        [(t[0] * c[3] - c[0] * t[3]) / w, -(t[1] * c[3] - c[1] * t[3]) / w]
    };
    let j = rate(way);
    let deep = [rows[0][3], rows[1][3], rows[2][3]];
    let side = across(deep, way);
    let long = norm(way);
    let seen = rate(side.map(|x| x * long));
    let damp = END_ON * END_ON * (seen[0] * seen[0] + seen[1] * seen[1]);
    (j[0] * moved[0] + j[1] * moved[1]) / (j[0] * j[0] + j[1] * j[1] + damp).max(f32::MIN_POSITIVE)
}

fn across(deep: P, way: P) -> P {
    let mut side = cross(deep, way);
    if norm(side) < 1e-6 * norm(deep) * norm(way) {
        side = cross(deep, [1.0, 0.0, 0.0]);
        if norm(side) < 1e-6 * norm(deep) {
            side = cross(deep, [0.0, 1.0, 0.0]);
        }
    }
    let l = norm(side).max(f32::MIN_POSITIVE);
    side.map(|x| x / l)
}
