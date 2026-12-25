// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use contour_math::single::{norm, sub};
use tactile_touch::{PINCH, PINCH_REACH};

use crate::tests::{limb, tube, AROUND, FRAME};
use crate::{Garment, Grain, LIVE, STOCKING};

type P = [f32; 3];

const FINE: Grain = Grain { round: 48, row: 0.005 };
const MIDDLE: usize = 8 * AROUND as usize;
const FAST: f32 = 1.0 / 144.0;

fn garment(places: &[P], triangles: &[[u32; 3]]) -> Garment {
    Garment::new(places, triangles, limb(places, triangles), STOCKING, FINE, [0.0, 0.0, -1.0]).unwrap()
}

fn held(garment: &mut Garment, by: P, frame: f32, seconds: f32) {
    let frames = (seconds / frame).round() as usize;
    for _ in 0..frames {
        garment.drag(by.map(|x| x / frames as f32));
        garment.step(0.0, frame, LIVE);
    }
}

fn still(garment: &mut Garment, frame: f32, seconds: f32) {
    (0..(seconds / frame).round() as usize).for_each(|_| garment.step(0.0, frame, LIVE));
}

fn settled(garment: &mut Garment, travel: f32) -> usize {
    (0..240)
        .take_while(|_| {
            garment.step(travel, FRAME, LIVE);
            garment.moving() > 0
        })
        .count()
}

fn edge(garment: &mut Garment) -> f32 {
    -garment.lies()[..AROUND as usize].iter().map(|one| one.at[2]).sum::<f32>() / AROUND as f32
}

fn drawn(garment: &mut Garment, places: &[P]) -> f32 {
    places[MIDDLE][2] - garment.lies()[MIDDLE].at[2]
}

#[test]
fn fingers_on_the_edge_hook_it_and_roll_it_down_at_any_frame_rate_and_it_stays_where_they_let_go() {
    let (places, triangles) = tube(AROUND);
    let mut rolled = Vec::new();
    for frame in [FRAME, FAST] {
        let mut garment = garment(&places, &triangles);
        assert!(garment.pinch(0, PINCH, PINCH_REACH));
        held(&mut garment, [0.0, 0.0, -0.05], frame, 0.5);
        let down = edge(&mut garment);
        assert!((down - 0.05).abs() < 0.005, "at {frame} the whole edge went with the fingers: {down}");
        rolled.push(down);
        let travel = garment.let_go().unwrap();
        assert!((travel - 0.05).abs() < 1e-3, "{travel}");
        assert!(settled(&mut garment, travel) < 240);
        assert!((edge(&mut garment) - down).abs() < 0.002, "left, it stays");
    }
    assert!((rolled[0] - rolled[1]).abs() < 0.003, "{rolled:?}");
    assert_eq!(garment(&places, &triangles).let_go(), None, "nothing pinched, nothing let go");
}

#[test]
fn fingers_on_the_edge_take_it_no_further_than_the_limb() {
    let (places, triangles) = tube(AROUND);
    let mut garment = garment(&places, &triangles);
    garment.pinch(0, PINCH, PINCH_REACH);
    held(&mut garment, [0.0, 0.0, -0.4], FRAME, 0.5);
    let travel = garment.let_go().unwrap();
    assert!(travel < 0.24 && edge(&mut garment) < 0.24, "{travel}");
    let highest = garment.lies().iter().map(|one| -one.at[2]).fold(f32::MAX, f32::min);
    assert!(highest > travel - 0.01, "the fabric gathers below the fingers, none left above them: {highest} {travel}");
}

#[test]
fn a_garment_already_pulled_is_pinched_below_its_edge_which_stays_where_the_slider_left_it() {
    let (places, triangles) = tube(AROUND);
    let mut garment = garment(&places, &triangles);
    let low = 10 * AROUND as usize;
    (1..=30).for_each(|k| garment.step(0.06 * k as f32 / 30.0, FRAME, LIVE));
    assert!(settled(&mut garment, 0.06) < 240);
    let (was, rested) = (garment.lies()[low].at[2], edge(&mut garment));
    garment.pinch(low, PINCH, PINCH_REACH);
    held(&mut garment, [0.0, 0.0, -0.03], FRAME, 0.5);
    let pinched = was - garment.lies()[low].at[2];
    assert!(pinched > 0.015, "{pinched}");
    let travel = garment.let_go().unwrap();
    assert!((travel - 0.06).abs() < 0.01, "{travel}");
    assert!(settled(&mut garment, travel) < 240);
    assert!((edge(&mut garment) - rested).abs() < 0.005);
}

#[test]
fn fingers_below_the_edge_draw_only_their_patch_alike_at_any_frame_rate_which_the_knit_pulls_back_as_far_as_friction_lets_it(
) {
    let (places, triangles) = tube(AROUND);
    let mut pulled = Vec::new();
    for frame in [FRAME, FAST] {
        let mut garment = garment(&places, &triangles);
        garment.pinch(MIDDLE, PINCH, PINCH_REACH);
        held(&mut garment, [0.0, 0.0, -0.03], frame, 0.5);
        let pinched = drawn(&mut garment, &places);
        assert!(pinched > 0.015, "the fingers draw their patch: {pinched}");
        assert!(edge(&mut garment).abs() < 0.005, "the edge stays");
        pulled.push(pinched);
        let travel = garment.let_go().unwrap();
        assert!(travel.abs() < 0.005);
        assert!(settled(&mut garment, travel) < 240);
        let left = drawn(&mut garment, &places);
        assert!(left < pinched && left > 0.0, "stretched knit draws it back, but not home: {left}");
    }
    assert!((pulled[0] - pulled[1]).abs() < 0.003, "{pulled:?}");
}

#[test]
fn fingers_held_still_keep_their_hold() {
    let (places, triangles) = tube(AROUND);
    let mut garment = garment(&places, &triangles);
    garment.pinch(MIDDLE, PINCH, PINCH_REACH);
    still(&mut garment, FRAME, 0.5);
    held(&mut garment, [0.0, 0.0, -0.03], FRAME, 0.5);
    assert!(drawn(&mut garment, &places) > 0.015);
}

#[test]
fn a_pull_past_what_the_fingers_hold_slides_under_them_and_they_hold_it_again_where_it_slid_to() {
    let (places, triangles) = tube(AROUND);
    let mut garment = garment(&places, &triangles);
    garment.pinch(MIDDLE, PINCH, PINCH_REACH);
    held(&mut garment, [0.0, 0.0, -1.0], FRAME, 0.5);
    still(&mut garment, FRAME, 0.5);
    let slid = garment.lies()[MIDDLE].at;
    assert!(norm(sub(slid, places[MIDDLE])) < 0.1, "the fabric slides from the fingers rather than following a metre");
    held(&mut garment, [0.0, 0.0, 0.01], FRAME, 0.25);
    let back = garment.lies()[MIDDLE].at[2] - slid[2];
    assert!(back > 0.005, "a move back takes the fabric with it: {back}");
}

#[test]
fn knit_pushed_up_past_where_it_was_worn_is_left_where_friction_holds_it_until_the_slider_moves() {
    let (places, triangles) = tube(AROUND);
    let mut garment = garment(&places, &triangles);
    let near = AROUND as usize;
    garment.pinch(near, PINCH, PINCH_REACH);
    held(&mut garment, [0.0, 0.0, 0.03], FRAME, 0.5);
    let pushed = garment.lies()[near].at[2] - places[near][2];
    assert!(pushed > 0.015, "{pushed}");
    assert_eq!(garment.let_go(), Some(0.0), "an edge pushed up is let go where it was worn");
    assert!(settled(&mut garment, 0.0) < 240);
    let left = garment.lies()[near].at[2] - places[near][2];
    assert!(
        left > 1e-4,
        "the knit draws it back as far as friction lets it, and the slider at home does not wear it again"
    );
}

#[test]
fn moving_the_slider_after_a_grab_brings_the_garment_home() {
    let (places, triangles) = tube(AROUND);
    let mut garment = garment(&places, &triangles);
    garment.pinch(MIDDLE, PINCH, PINCH_REACH);
    held(&mut garment, [0.0, 0.0, -0.03], FRAME, 0.5);
    let edge = garment.let_go().unwrap();
    assert!(settled(&mut garment, edge) < 240);
    (1..=20).for_each(|k| garment.step(edge + 0.02 * k as f32 / 20.0, FRAME, LIVE));
    (1..=20).for_each(|k| garment.step((edge + 0.02) * (1.0 - k as f32 / 20.0), FRAME, LIVE));
    assert!(settled(&mut garment, 0.0) < 240);
    let off = garment.lies().iter().zip(&places).map(|(one, p)| norm(sub(one.at, *p))).fold(0.0, f32::max);
    assert!(off < 1e-5, "{off}");
}

#[test]
fn releasing_a_stationary_side_pinch_wakes_the_patch() {
    let (places, triangles) = tube(AROUND);
    let mut garment = garment(&places, &triangles);
    assert!(garment.pinch(MIDDLE, PINCH, PINCH_REACH));
    held(&mut garment, [0.05, 0., 0.], FRAME, 0.75);
    still(&mut garment, FRAME, 2.);
    let lifted = garment.lies()[MIDDLE].at[0] - places[MIDDLE][0];
    assert!(lifted > 0.01);
    let travel = garment.let_go().unwrap();
    assert!(settled(&mut garment, travel) < 240);
    let left = garment.lies()[MIDDLE].at[0] - places[MIDDLE][0];
    assert!(left.abs() < lifted * 0.25, "lifted {lifted}, left {left}");
}

#[test]
fn a_local_cuff_pinch_pulls_nearby_knit_without_driving_the_opposite_edge() {
    let (places, triangles) = tube(AROUND);
    let far = AROUND as usize / 2;
    for frame in [FRAME, FAST] {
        let mut g = garment(&places, &triangles);
        assert!(g.pinch_local(0, PINCH, PINCH_REACH));
        held(&mut g, [0.012, 0., -0.05], frame, 0.5);
        let at = g.lies();
        let drop = -at[0].at[2];
        let back = -at[far].at[2];
        assert!(drop > 0.02 && back.abs() < drop * 0.4, "{drop} vs {back}");
        let travel = g.let_go().unwrap();
        assert!(travel < drop * 0.6, "{travel}");
        assert!(settled(&mut g, travel) < 240);
        let at = g.lies();
        assert!(at.iter().all(|p| p.at.iter().all(|x| x.is_finite())));
        assert!(at[far].at[2].abs() < 0.012);
        // An explicit slider edit takes control of the opening again.
        for i in 1..=30 {
            g.step(travel + 0.03 * i as f32 / 30., frame, LIVE);
        }
        assert!(settled(&mut g, travel + 0.03) < 240);
        assert!((edge(&mut g) - travel - 0.03).abs() < 0.005);
    }
}

#[test]
fn rapid_pulls_slide_more_at_lower_pressure_and_reversal_recaptures_the_patch() {
    let (places, triangles) = tube(AROUND);
    let sweep = |force, frame| {
        let mut g = garment(&places, &triangles);
        assert!(g.pinch_local(MIDDLE, force, PINCH_REACH));
        assert_eq!(g.slip(), Some(0.));
        held(&mut g, [0., 0., -0.15], frame, 0.12);
        let slip = g.slip().unwrap();
        let drop = drawn(&mut g, &places);
        still(&mut g, frame, 0.25);
        let at = drawn(&mut g, &places);
        held(&mut g, [0., 0., 0.008], frame, 0.16);
        let backed = at - drawn(&mut g, &places);
        assert!(g.slip().unwrap() >= slip);
        g.let_go();
        assert_eq!(g.slip(), None);
        (slip, drop, backed)
    };
    for frame in [FRAME, FAST] {
        let weak = sweep(2., frame);
        let strong = sweep(18., frame);

        assert!(weak.0 > strong.0 && weak.1 < strong.1);
        assert!(weak.2 > 0.003 && strong.2 > 0.003);
    }
}

#[test]
fn an_unloaded_pinch_does_not_wake_the_entire_tube() {
    let (places, triangles) = tube(AROUND);
    let mut g = garment(&places, &triangles);
    assert!(g.pinch_local(MIDDLE, PINCH, PINCH_REACH));
    g.step(0., FRAME, LIVE);
    assert!(g.moving() < 100);
}

#[test]
fn different_knits_have_distinct_responses_to_the_same_finger() {
    let (places, triangles) = tube(AROUND);
    let lifts = [crate::LACE, crate::SHEER, crate::FISHNET].map(|knit| {
        let mut g = Garment::new(&places, &triangles, limb(&places, &triangles), knit, FINE, [0., 0., -1.]).unwrap();
        assert!(g.pinch_local(MIDDLE, PINCH, PINCH_REACH));
        held(&mut g, [0.05, 0., 0.], FRAME, 0.4);
        let lift = g.lies()[MIDDLE].at[0] - places[MIDDLE][0];
        let travel = g.let_go().unwrap();
        assert!(settled(&mut g, travel) < 240);
        assert!(g.lies().iter().all(|p| p.at.iter().all(|x| x.is_finite())));
        lift
    });

    assert!(lifts.iter().all(|&x| x > 0.005 && x < 0.055));
    assert!(lifts[2] > lifts[1] && lifts[1] > lifts[0], "{lifts:?}");
}
