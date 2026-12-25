// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use std::f32::consts::TAU;

use contour_math::single::{add, cross, dot, norm, scale, sub};

use super::*;

type P = [f32; 3];

const REACH: f32 = 0.05;
const LONG: f32 = 0.24;
pub(crate) const AROUND: u32 = 24;
const COARSE: Grain = Grain { round: 24, row: 0.01 };
pub(crate) const FRAME: f32 = 1.0 / 60.0;

pub(crate) fn limb(worn: &[P], triangles: &[[u32; 3]]) -> Limb {
    let ring = |k: u8| Ring {
        centre: [0.0, 0.0, -0.06 * f32::from(k)],
        across: [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0]],
        reach: vec![REACH; 16],
    };
    Limb::new((0..5).map(ring).collect(), triangles.iter().map(|t| t.map(|v| worn[v as usize]))).unwrap()
}

pub(crate) fn tube(around: u32) -> (Vec<P>, Vec<[u32; 3]>) {
    let place = |row: u32, k: u32| {
        let (sin, cos) = (TAU * k as f32 / AROUND as f32).sin_cos();
        [REACH * cos, REACH * sin, -LONG * row as f32 / 16.0]
    };
    let places = (0..=16).flat_map(|row| (0..AROUND).map(move |k| place(row, k))).collect();
    let at = |row: u32, k: u32| row * AROUND + k % AROUND;
    let quad = |row: u32, k: u32| {
        [[at(row, k), at(row + 1, k), at(row, k + 1)], [at(row, k + 1), at(row + 1, k), at(row + 1, k + 1)]]
    };
    (places, (0..16).flat_map(|row| (0..around).flat_map(move |k| quad(row, k))).collect())
}

pub(crate) fn garment(places: &[P], triangles: &[[u32; 3]]) -> Option<Garment> {
    Garment::new(places, triangles, limb(places, triangles), STOCKING, COARSE, [0.0, 0.0, -1.0])
}

fn furthest(garment: &mut Garment, places: &[P]) -> f32 {
    garment.lies().iter().zip(places).map(|(one, place)| norm(sub(one.at, *place))).fold(0.0, f32::max)
}

#[test]
fn a_garment_folds_over_itself_as_its_edge_is_pulled_comes_to_rest_and_is_worn_again_as_it_was_once_the_edge_is_home() {
    let (places, triangles) = tube(AROUND);
    let mut garment = garment(&places, &triangles).unwrap();
    garment.step(0.0, FRAME, LIVE);
    assert!(garment.moving() == 0 && furthest(&mut garment, &places) < 1e-5, "untouched, it lies where it is worn");

    let pulled = |garment: &mut Garment, from: f32, to: f32| {
        (1..=30).for_each(|k| garment.step(from + (to - from) * k as f32 / 30.0, FRAME, LIVE))
    };
    let rest = |garment: &mut Garment, at: f32| {
        (0..180)
            .take_while(|_| {
                garment.step(at, FRAME, LIVE);
                garment.moving() > 0
            })
            .count()
    };
    pulled(&mut garment, 0.0, 0.1);
    assert!(rest(&mut garment, 0.1) < 180, "a still hand lets it come to rest");
    let lies = garment.lies();
    let out = |p: P| p[0].hypot(p[1]) - REACH;
    let edge = lies[..AROUND as usize].iter().map(|one| -one.at[2]).sum::<f32>() / AROUND as f32;
    assert!((edge - 0.1).abs() < 0.01, "its edge is in the hand, {edge}");
    let (least, most) = lies
        .iter()
        .map(|one| out(one.at))
        .fold((f32::MAX, f32::MIN), |(least, most), out| (least.min(out), most.max(out)));
    assert!(
        least > -1e-3 && most > STOCKING.thick,
        "no point goes under the skin, and one layer lies on another: {least} {most}"
    );
    assert!(garment.strain() < 0.8, "it folds rather than stretches, {}", garment.strain());

    pulled(&mut garment, 0.1, 0.0);
    assert!(rest(&mut garment, 0.0) < 180);
    assert!(furthest(&mut garment, &places) < 1e-5);

    pulled(&mut garment, 0.0, 0.05);
    garment.again();
    assert!(garment.moving() == 0 && furthest(&mut garment, &places) < 1e-5);
}

#[test]
fn a_garment_pulled_all_the_way_gathers_below_the_hand_with_its_edge_outside_out() {
    let (mut places, triangles) = tube(AROUND);
    gathered(&places, &triangles);
    // Exercise the same contact constraints with a differently rounded rest mesh.
    for (i, p) in places.iter_mut().enumerate() {
        let angle = TAU * (i as u32 % AROUND) as f32 / AROUND as f32;
        let (sin, cos) = f64::from(angle).sin_cos();
        p[0] = REACH * cos as f32;
        p[1] = REACH * sin as f32;
    }
    gathered(&places, &triangles);
}

fn gathered(places: &[P], triangles: &[[u32; 3]]) {
    let mut garment = garment(places, triangles).unwrap();
    let far = 0.18;
    (1..=60).for_each(|k| garment.step(far * k as f32 / 60.0, FRAME, LIVE));
    (0..180)
        .take_while(|_| {
            garment.step(far, FRAME, LIVE);
            garment.moving() > 0
        })
        .count();
    let lies: Vec<P> = garment.lies().iter().map(|one| one.at).collect();
    let highest = lies.iter().map(|p| -p[2]).fold(f32::MAX, f32::min);
    assert!(highest > far - 0.005, "nothing is left above the hand, {highest}");
    let facing = |at: &[P], t: &[u32; 3]| {
        cross(sub(at[t[1] as usize], at[t[0] as usize]), sub(at[t[2] as usize], at[t[0] as usize]))
    };
    let edge = &triangles[..4 * AROUND as usize];
    let turned = edge.iter().filter(|t| dot(facing(places, t), facing(&lies, t)) < 0.0).count();
    assert!(turned * 20 < edge.len(), "its edge is not turned over the fabric below, {turned} of {}", edge.len());
    let long = |at: &[P], a: u32, b: u32| norm(sub(at[a as usize], at[b as usize]));
    let most = triangles
        .iter()
        .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
        .map(|(a, b)| long(&lies, a, b) / long(places, a, b))
        .fold(0.0, f32::max);
    assert!(most < 1.25, "it gathers rather than stretches, {most}");
}

#[test]
fn a_bow_sewn_on_a_garment_keeps_its_shape_and_stands_upright_outside_the_fabric_under_it_as_that_folds() {
    let (mut places, mut triangles) = tube(AROUND);
    let first = places.len() as u32;
    let bow = [[REACH + 0.002, 0.0, -0.02], [REACH + 0.02, 0.01, -0.03], [REACH + 0.02, -0.01, -0.03]];
    places.extend(bow);
    triangles.push([first, first + 1, first + 2]);
    let mut garment = garment(&places, &triangles).unwrap();
    (1..=60).for_each(|k| garment.step(0.18 * k as f32 / 60.0, FRAME, LIVE));
    let lies: Vec<P> = garment.lies().iter().map(|one| one.at).collect();
    let now = &lies[first as usize..];
    assert!(norm(sub(now[0], bow[0])) > 0.1, "it goes with the fabric");
    for (a, b) in [(0, 1), (1, 2), (2, 0)] {
        let (was, now) = (norm(sub(bow[a], bow[b])), norm(sub(now[a], now[b])));
        assert!((was - now).abs() < 1e-3, "{was} {now}");
    }
    let out = |p: &[P]| sub(scale(add(p[1], p[2]), 0.5), p[0]);
    let upright = dot(out(&bow), out(now)) / (norm(out(&bow)) * norm(out(now)));
    assert!(upright > 0.95, "it stands as it was sewn, {upright}");
    let reach = |p: P| p[0].hypot(p[1]);
    let under: Vec<f32> =
        lies[..first as usize].iter().filter(|p| norm(sub(**p, now[0])) < 0.015).map(|p| reach(*p)).collect();
    let most = under.iter().copied().fold(0.0, f32::max);
    assert!(
        !under.is_empty() && reach(now[0]) >= most - STOCKING.thick,
        "it lies on the outside of the fabric under it, {} {most}",
        reach(now[0])
    );
}

#[test]
fn what_goes_round_no_limb_is_no_garment() {
    let (places, triangles) = tube(AROUND / 2);
    assert!(garment(&places, &triangles).is_none());
}

#[test]
fn a_layer_is_found_past_the_edge_of_a_stretched_patch_and_no_further() {
    let patch = [[0.05, 0.0, 0.0], [0.05, 0.4, 0.0], [0.05, 0.0, -0.4]];
    let past = |by: f32, down: f32| [0.051, 0.4 * by, -0.4 * down];
    let worn: Vec<P> = patch.into_iter().chain([past(-0.1, 0.5), past(-0.1, 0.625), past(-0.225, 0.5)]).collect();
    let triangles = [[0, 1, 2], [3, 4, 5]];
    let weave = weave::Weave::new(worn.clone(), &triangles, &limb(&worn, &triangles), &STOCKING);
    let mut layers = layers::Layers::default();
    layers.find(&weave, &worn, (0.003, 0.002), &[true; 6]);
    let over: Vec<u32> = layers.pairs.iter().filter(|pair| pair.patch == 0).map(|pair| pair.point).collect();
    assert_eq!(over, [3, 4]);
}

#[test]
fn invalid_inputs_are_rejected_before_sampling_or_consuming_a_drag() {
    assert!(Limb::new(Vec::new(), std::iter::empty()).is_none());
    let (p, t) = tube(AROUND);
    let build = |knit, grain| Garment::new(&p, &t, limb(&p, &t), knit, grain, [0., 0., -1.]);
    assert!(build(Knit { thick: -0.01, ..STOCKING }, COARSE).is_none());
    assert!(build(STOCKING, Grain { row: 1e-30, ..COARSE }).is_none());
    let mut g = build(STOCKING, COARSE).unwrap();
    assert!(g.pinch(0, 10., 0.015));
    g.drag([0., 0., -0.01]);
    for dt in [0., -1., f32::NAN] {
        g.step(0., dt, LIVE);
    }
    g.step(0., FRAME, Effort { steps: 0, ..LIVE });
    g.step(0., FRAME, LIVE);
    assert!((g.let_go().unwrap() - 0.01).abs() < 0.001);
}

#[test]
fn section_conversion_scales_positions_and_radii_only() {
    let section = tactile_cut::Section {
        centre: [10., 20., 30.],
        across: [[1., 0., 0.], [0., 1., 0.]],
        reach: [5.; tactile_cut::SIDES],
        skin: Default::default(),
    };
    let ring = Ring::from_section(&section, 100.);
    assert_eq!(ring.centre, [0.1, 0.2, 0.3]);
    assert_eq!(ring.across[0], [1., 0., 0.]);
    assert_eq!(ring.reach[0], 0.05);
}
