// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;

const TALL: f64 = 0.010;
const STEP: f64 = 1.0 / 240.0;

fn rest() -> Vec<f64> {
    (0..70).map(|i| 0.005 + TALL * i as f64).collect()
}

fn run(chain: &mut Chain, to: f64, pull: f64, h: f64, seconds: f64, mut each: impl FnMut(&Chain)) {
    let rest = rest();
    for _ in 0..(seconds / h).round() as usize {
        chain.step(&KNIT, &rest, TALL, (to, pull), h);
        each(chain);
    }
}

#[test]
fn a_pull_gathers_the_fabric_ahead_of_the_opening_and_leaves_the_rest_worn() {
    let rest = rest();
    let mut chain = Chain::worn(&rest);
    run(&mut chain, 0.25, 0.0, STEP, 1.5, |c| {
        assert!(c.places().windows(2).all(|w| w[1] - w[0] >= KNIT.pitch - 1e-9), "bands never pass one another");
    });
    let at = chain.places();
    assert!(chain.settled());
    assert!((at[0] - 0.25).abs() < 1e-3, "the opening is where the hand holds it: {}", at[0]);
    assert!((at[10] - at[0] - 10.0 * KNIT.pitch).abs() < 1e-3, "the fabric it met lies at the pitch");
    assert_eq!(at[45..], rest[45..], "the fabric past the gather has not moved");

    let mut stood = Chain::worn(&rest);
    stood.settle(&KNIT, &rest, 0.25);
    let off = stood.places().iter().zip(at).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
    assert!(off < 0.5 * TALL, "standing it there at once is where pulling it there ends: {off}");
}

#[test]
fn a_release_passes_home_and_settles_worn_at_any_step() {
    let rest = rest();
    for h in [STEP, 1.0 / 120.0, 1.0 / 40.0] {
        let mut chain = Chain::worn(&rest);
        run(&mut chain, 0.3, 0.0, h, 1.0, |_| ());
        let mut least = f64::MAX;
        run(&mut chain, rest[0], 0.0, h, 1.5, |c| least = least.min(c.places()[0]));
        assert!(least > rest[0] - 0.03, "at {h} it stays near the limb's top: {least}");
        assert!(h > STEP || least < rest[0] - 0.005, "it springs past home: {least}");
        assert_eq!(chain.places(), rest, "at {h} every band is exactly where it is worn");
        assert!(chain.settled());
    }
}

#[test]
fn a_push_under_the_grip_wakes_nothing_and_one_past_it_shifts_the_fabric_under_a_held_opening() {
    let rest = rest();
    let mut chain = Chain::worn(&rest);
    run(&mut chain, 0.2, 0.0, STEP, 1.5, |_| ());
    assert!(!chain.wakes(&KNIT, 0.2, KNIT.grip * 0.9));
    assert!(chain.wakes(&KNIT, 0.2, KNIT.grip * 1.1));
    let held = chain.clone();
    run(&mut chain, 0.2, 40.0, STEP, 0.1, |_| ());
    let moved = |i: usize| chain.places()[i] - held.places()[i];
    assert_eq!(moved(0), 0.0, "the hand holds the opening still");
    assert!((20..60).any(|i| moved(i) > 0.005), "the fabric below it shifts");
}

fn drawn(chain: &mut Chain, band: usize, to: f64) {
    chain.pinch(band, to);
    chain.step(&KNIT, &rest(), TALL, (rest()[0], 0.0), STEP);
}

#[test]
fn fingers_drag_the_knit_above_them_once_it_is_taut_and_gather_what_lies_ahead_at_any_speed() {
    let rest = rest();
    let mut chain = Chain::worn(&rest);
    drawn(&mut chain, 20, rest[20] + 0.15);
    let at = chain.places();
    assert_eq!(at[20], rest[20] + 0.15, "the fingers hold their band in the step they move");
    assert!(
        at[..21].windows(2).all(|w| w[1] - w[0] <= TALL * (1.0 + KNIT.stretch) + 1e-9),
        "the knit it drags is no longer than it stretches"
    );
    assert!(
        (at[0] - rest[0] - (0.15 - 20.0 * TALL * KNIT.stretch)).abs() < 1e-9,
        "so the opening is dragged down: {}",
        at[0]
    );
    assert!((at[21] - at[20] - KNIT.pitch).abs() < 1e-9, "what lies ahead gathers");
    assert_eq!(at[60..], rest[60..], "what the gather has not met is worn");
    assert!(chain.wakes(&KNIT, rest[0], 0.0) && !chain.settled());
}

#[test]
fn fabric_fingers_let_go_lies_as_they_left_it_until_its_slider_moves() {
    let rest = rest();
    let mut chain = Chain::worn(&rest);
    drawn(&mut chain, 20, rest[20] + 0.15);
    let lay = chain.places().to_vec();
    for dt in [0., -1., f64::NAN] {
        let before = chain.clone();
        chain.step(&KNIT, &rest, TALL, (0.0, 0.0), dt);
        assert_eq!(chain, before);
    }
    chain.settle(&KNIT, &rest, rest[0]);
    assert_eq!(chain.places(), lay, "a gap in its frames gathers nothing the fingers hold");
    let left = chain.let_go().unwrap();
    assert_eq!(left, lay[0]);
    assert_eq!(chain.let_go(), None, "nothing pinched, nothing let go");
    assert!(chain.settled() && !chain.wakes(&KNIT, left, 3.0 * KNIT.grip), "a step of the leg leaves it");
    chain.step(&KNIT, &rest, TALL, (left, 3.0 * KNIT.grip), STEP);
    assert_eq!(chain.places(), lay);
    chain.settle(&KNIT, &rest, left);
    assert_eq!(chain.places(), lay, "nor does a gap in its frames gather it");
    drawn(&mut chain, 22, lay[22]);
    assert_eq!(chain.places(), lay, "fingers taking it again elsewhere move nothing");
    chain.let_go();
    assert!(chain.wakes(&KNIT, left + 0.05, 0.0));
    run(&mut chain, left + 0.05, 0.0, STEP, 1.5, |_| ());
    assert!(
        (chain.places()[10] - chain.places()[0] - 10.0 * KNIT.pitch).abs() < 1e-3,
        "its slider gathers it under the opening"
    );
}

#[test]
fn fabric_drawn_back_up_goes_no_faster_than_the_fingers_and_is_worn_once_they_bring_it_home() {
    let rest = rest();
    let mut chain = Chain::worn(&rest);
    drawn(&mut chain, 0, 0.25);
    let mut before = chain.places().to_vec();
    for k in (0..=24).rev() {
        drawn(&mut chain, 0, rest[0] + 0.01 * k as f64);
        let by = before[0] - chain.places()[0];
        assert!(chain.places().iter().zip(&before).all(|(now, was)| (-1e-12..=by + 1e-12).contains(&(was - now))));
        assert!(chain.places().windows(2).all(|w| w[1] - w[0] >= KNIT.pitch - 1e-9));
        before = chain.places().to_vec();
    }
    assert_eq!(chain.places(), rest);

    drawn(&mut chain, 20, rest[20] + 0.15);
    let lay = chain.places().to_vec();
    for dt in [0., -1., f64::NAN] {
        let before = chain.clone();
        chain.step(&KNIT, &rest, TALL, (0.0, 0.0), dt);
        assert_eq!(chain, before);
    }
    let up = lay[10] - rest[10];
    drawn(&mut chain, 10, rest[10]);
    let at = chain.places();
    assert_eq!(at[..=10], rest[..=10], "what lay no further out than the band held is home with it");
    assert!((lay[20] - at[20] - up).abs() < 1e-12, "what lay further out came as far as the fingers went");
}
