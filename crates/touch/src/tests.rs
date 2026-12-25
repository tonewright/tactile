// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use crate::{along, carried, on_screen, Clip};

fn camera(from: f32) -> Clip {
    let focal = 1.0 / (25.0_f32.to_radians()).tan();
    let aspect = 16.0 / 9.0;
    [[focal / aspect, 0.0, 0.0, 0.0], [0.0, focal, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], [0.0, 0.0, 0.1, from]]
}

fn depth(rows: &Clip, p: [f32; 3]) -> f32 {
    p[0] * rows[0][3] + p[1] * rows[1][3] + p[2] * rows[2][3] + rows[3][3]
}

#[test]
fn a_carried_point_lands_under_the_pointer_as_deep_from_the_camera() {
    let rows = camera(2.5);
    let at = [0.1, -0.2, 0.3];
    let before = on_screen(&rows, at).unwrap();
    let moved = [0.07, -0.04];
    let to = carried(&rows, at, moved).unwrap();
    let after = on_screen(&rows, to).unwrap();
    assert!((after[0] - before[0] - moved[0]).abs() < 1e-5 && (after[1] - before[1] - moved[1]).abs() < 1e-5);
    assert!((depth(&rows, to) - depth(&rows, at)).abs() < 1e-5);
    assert!(carried(&rows, [0.0, 0.0, -3.0], moved).is_none());
}

#[test]
fn a_limb_across_the_screen_follows_the_pointer_and_one_end_on_moves_nothing() {
    let rows = camera(2.5);
    let at = [0.0, 0.0, 0.0];
    let down = [0.0, -1.0, 0.0];
    let ahead = on_screen(&rows, [0.0, -0.01, 0.0]).unwrap();
    let start = on_screen(&rows, at).unwrap();
    let moved = [0.0, (ahead[1] - start[1]) * 5.0];
    let t = along(&rows, at, down, moved);
    assert!((t - 0.05).abs() < 0.05 * 0.02, "{t}");
    let end_on = along(&rows, at, [0.0, 0.0, 1.0], [0.0, 0.1]);
    assert!(end_on.abs() < 1e-3, "{end_on}");
}
