// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use contour_math::{add, scale};
use tactile_fixtures::{joints, leg, stocking, Made, HAND, THIGH};

use super::*;

trait Asking {
    fn find(&self, under: &Under, asked: Asked) -> Result<Found, Refused>;
    fn surfaces(&self, radius_by: f64, middle: impl Fn(Vec3) -> Vec3) -> Vec<[Vec3; 3]>;
}

impl Asking for Made {
    fn surfaces(&self, radius_by: f64, middle: impl Fn(Vec3) -> Vec3) -> Vec<[Vec3; 3]> {
        let shrunk = |v: u32| {
            let p = self.places[v as usize];
            add(middle(p), scale(sub(p, middle(p)), radius_by))
        };
        self.triangles.iter().map(|t| t.map(shrunk)).collect()
    }

    fn find(&self, under: &Under, asked: Asked) -> Result<Found, Refused> {
        let bones: Vec<Bone> = joints().into_iter().map(|(parent, joint)| Bone { parent, joint, body: true }).collect();
        let slots: Vec<Option<usize>> = (0..bones.len()).map(Some).collect();
        let figure = Figure { bones: &bones, left: [1.0, 0.0, 0.0], metre: 1.0 };
        find(
            &figure,
            &Mesh { places: &self.places, weights: &self.weights, bones: &slots },
            &self.triangles,
            || *under,
            asked,
        )
    }
}

const GAME: Under = Under { surfaces: &[], game: true };
const ROOM: Room = Room { run: 256, palette: 1000 };
const DOWN: Vec3 = [0.0, 0.0, -9.8];

fn left() -> Asked {
    Asked { side: Some(Side::Left), from_end: false }
}

#[test]
fn a_stocking_is_cut_from_its_rim_to_the_ankle_and_its_foot_is_left() {
    let made = stocking(0);
    let found = made.find(&GAME, Asked::default()).unwrap();
    assert!((found.length - 0.7).abs() < 0.002, "from its rim at 0.8 to the ankle at 0.1: {}", found.length);
    let cut = cut(&[&found], 40, ROOM, DOWN).unwrap().remove(0);
    assert_eq!(cut.cut.bands.len(), 70);
    for (v, reads) in made.weights.iter().enumerate() {
        let band = cut.vertices.iter().find(|b| b.0 as usize == v).map(|b| b.1);
        let height = made.places[v][2];
        match v / 24 {
            ..140 => assert!(band.is_some(), "at {height}"),
            156.. => assert!(band.is_none(), "the foot is left whole"),
            _ => (),
        }
        if let Some(band) = band.filter(|_| v / 24 < 140) {
            assert!((f64::from(band) - (0.8 - height) / 0.01).abs() < 1.5, "band {band} at {height}");
            assert!(
                reads
                    .iter()
                    .all(|r| cut.copy(band, cut.cut.worn[0].slots.iter().position(|&s| s == r.0).unwrap()).is_some()),
                "every slot a vertex reads has a copy in its band"
            );
        }
    }
}

#[test]
fn a_piece_off_a_limb_along_one_segment_or_not_round_it_is_refused() {
    let upright = |from: f64, to: f64, radius: f64| -> Vec<(Vec3, f64)> {
        (0..=40).map(|i| ([0.0, 0.0, from + (to - from) * f64::from(i) / 40.0], radius)).collect()
    };
    let shirt = Made::default().tube(&upright(1.35, 0.95, 0.15), &[(1, 0.0), (0, 0.3)], 0.05);
    assert_eq!(shirt.find(&GAME, Asked::default()).unwrap_err(), Refused::NoLimb);
    let mut skirt = Made::default().tube(&upright(1.0, 0.5, 0.2), &[(0, 0.0)], 0.05);
    for (p, w) in skirt.places.iter().zip(&mut skirt.weights) {
        let low = ((1.0 - p[2]) / 0.2).clamp(0.0, 1.0);
        *w = vec![(0, 1.0 - low), (THIGH[usize::from(p[0] < 0.0)], low)];
    }
    for side in [None, Some(Side::Left)] {
        assert!(matches!(
            skirt.find(&GAME, Asked { side, from_end: false }),
            Err(Refused::Pair | Refused::Shared | Refused::NoLimb)
        ));
    }
    let (line, _) = leg(0, 0.8);
    let garter = Made::default().tube(&line[..20], &[(THIGH[0], 0.0)], 0.01);
    assert_eq!(garter.find(&GAME, Asked::default()).unwrap_err(), Refused::OneJoint);
    let mut panel = stocking(0);
    let places = panel.places.clone();
    panel.triangles.retain(|t| t.iter().all(|&v| places[v as usize][1] < 0.0));
    assert_eq!(panel.find(&GAME, Asked::default()).unwrap_err(), Refused::Open);
}

#[test]
fn a_pair_in_one_piece_takes_a_side_and_one_surface_over_both_is_refused() {
    let (line, bones) = leg(1, 0.8);
    let mut pair = stocking(0).tube(&line, &bones, 0.03);
    assert_eq!(pair.find(&GAME, Asked::default()).unwrap_err(), Refused::Pair);
    let found = pair.find(&GAME, left()).unwrap();
    assert!(found.placed.iter().all(|p| pair.places[p.0 as usize][0] > 0.0));
    assert_eq!(
        stocking(0).find(&GAME, Asked { side: Some(Side::Right), from_end: false }).unwrap_err(),
        Refused::NoSide
    );
    let half = pair.places.len() as u32 / 2;
    pair.triangles.push([0, 1, half]);
    assert_eq!(pair.find(&GAME, left()).unwrap_err(), Refused::Shared);
}

#[test]
fn a_section_is_the_skin_under_the_piece_and_a_piece_over_nothing_is_refused() {
    let made = stocking(0);
    let middle = |p: Vec3| [0.1, 0.0, p[2]];
    assert_eq!(made.find(&Under::default(), Asked::default()).unwrap_err(), Refused::Bare);
    let skin = made.surfaces(0.9, middle);
    let found = made.find(&Under { surfaces: &[&skin], game: false }, Asked::default()).unwrap();
    let wide = |found: &Found| found.sections[60].reach.iter().sum::<f64>() / 16.0;
    assert!((wide(&found) - 0.045).abs() < 5e-4, "{}", wide(&found));
    assert!((wide(&made.find(&GAME, Asked::default()).unwrap()) - 0.05).abs() < 5e-4);
    let coat = made.surfaces(1.3, middle);
    assert_eq!(
        made.find(&Under { surfaces: &[&coat], game: false }, Asked::default()).unwrap_err(),
        Refused::Bare,
        "what lies over it is no skin"
    );
}

#[test]
fn a_glove_ends_at_the_wrist_and_a_sleeve_rolls_up_from_it() {
    let line: Vec<(Vec3, f64)> = (0..=86).map(|i| ([0.3 + 0.005 * f64::from(i), 0.0, 1.4], 0.04)).collect();
    let glove = Made::default().tube(&line, &[(HAND - 2, 0.0), (HAND - 1, 0.15), (HAND, 0.4)], 0.02);
    let down = glove.find(&GAME, Asked::default()).unwrap();
    assert!((down.length - 0.4).abs() < 0.002, "from 0.3 to the wrist at 0.7: {}", down.length);
    let up = glove.find(&GAME, Asked { side: None, from_end: true }).unwrap();
    let first = up.placed.iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    assert!(glove.places[first.0 as usize][0] > 0.7, "it rolls from the hand");
}

#[test]
fn bands_grow_taller_until_every_pull_fits_and_are_refused_where_none_does() {
    let pulls = [stocking(0), stocking(1)].map(|m| m.find(&GAME, Asked::default()).unwrap());
    let pulls = pulls.each_ref();
    let free = cut(&pulls, 40, ROOM, DOWN).unwrap();
    let copies = |b: &Banded| b.cut.bands.iter().map(|b| b.bones.len()).sum::<usize>();
    assert_eq!(free[1].cut.first, 40 + copies(&free[0]));
    let tight = cut(&pulls, 40, Room { run: 256, palette: 60 }, DOWN).unwrap();
    assert!(tight.iter().map(copies).sum::<usize>() <= 60);
    assert_eq!(tight[0].cut.tall, tight[1].cut.tall);
    assert!(tight[0].cut.tall > free[0].cut.tall);
    assert!(matches!(cut(&pulls, 40, Room { run: 256, palette: 4 }, DOWN), Err(Refused::Room { has: 4, .. })));
}

#[test]
fn a_slanted_rim_has_the_same_fit_on_every_bake() {
    let mut m = stocking(0);
    for p in &mut m.places {
        p[2] += 0.1 * p[1];
    }
    let baseline = m.find(&GAME, Asked::default()).unwrap();
    for _ in 0..4 {
        let fit = m.find(&GAME, Asked::default()).unwrap();
        assert_eq!(fit.length.to_bits(), baseline.length.to_bits());
        assert_eq!(fit.sections, baseline.sections);
    }
}
