// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use super::*;
use crate::{
    tests::{limb, tube, AROUND, FRAME},
    Direction, Fracture, FOLDS, LIVE, STOCKING,
};

const MID: usize = 8 * AROUND as usize;

fn sample(grain: Grain) -> Garment {
    let (p, t) = tube(AROUND);
    Garment::new(&p, &t, limb(&p, &t), STOCKING, grain, [0., 0., -1.]).unwrap()
}

fn pull(g: &mut Garment, force: f32, by: P) {
    assert!(g.pinch_local(MID, force, 0.015));
    for _ in 0..45 {
        let n = g.splits().len();
        g.drag(by);
        g.step(0., FRAME, LIVE);
        assert!(g.splits().len() <= n + 1);
    }
}

fn release(g: &mut Garment) {
    let before = g.splits().to_vec();
    let at = g.let_go().unwrap();
    for _ in 0..110 {
        g.step(at, FRAME, LIVE);
    }
    assert_eq!(before, g.splits());
    assert_eq!(g.moving(), 0);
}

#[test]
fn rupture_is_opt_in_and_sliding_dissipates_a_long_pull() {
    let mut g = sample(FOLDS);
    assert!(!g.enable_fracture(Fracture { round: f32::NAN, ..Default::default() }));
    assert!(!g.enable_fracture(Fracture { delay: 0., ..Default::default() }));
    pull(&mut g, 35., [0.002, 0., 0.]);
    assert!(g.splits().is_empty());
    assert!(!g.enable_fracture(Default::default()));
    g.again();
    assert!(g.enable_fracture(Default::default()));
    pull(&mut g, 3., [0.002, 0., 0.]);
    assert!(g.slip().unwrap() > 0.05);
    assert!(g.splits().is_empty());
    g.again();
    pull(&mut g, 35., [0.00006, 0., 0.]);
    assert!(g.splits().is_empty());
    g.again();
    assert!(g.pinch(MID, 35., 0.015));
    for _ in 0..45 {
        g.drag([0.002, 0., 0.]);
        g.step(0., FRAME, LIVE);
    }
    assert!(g.splits().is_empty());
}

fn check_fit(g: &mut Garment) {
    let w = &g.weave;
    let triangles: Vec<_> = w.patches.iter().map(|p| p.of).collect();
    let reference = Weave::new(w.worn.clone(), &triangles, &g.limb, &g.knit);
    for v in 0..w.worn.len() {
        assert_eq!(w.mass[v], reference.mass[v]);
        assert_eq!(w.near.at(v), reference.near.at(v));
        assert_eq!(w.bends.at(v), reference.bends.at(v));
        for (f, r) in w.fans.at(v).iter().zip(reference.fans.at(v)) {
            assert_eq!(f.others, r.others);
        }
    }
    let mut fresh = g.clone();
    fresh.mapped.clear();
    assert_eq!(g.lies(), fresh.lies());
    assert!(g.lies().iter().all(|p| p.at.iter().all(|v| v.is_finite())));
}

#[test]
fn both_directions_conserve_mass_and_rebuild_only_local_rows() {
    for d in [Direction::Wale, Direction::Course] {
        let mut g = sample(Grain { round: 32, row: 0.009 });
        let mass = g.weave.mass.iter().sum::<f32>();
        let limits = match d {
            Direction::Wale => Fracture { round: 18., along: 1e6, ..Default::default() },
            Direction::Course => Fracture { round: 1e6, along: 18., ..Default::default() },
        };
        assert!(g.enable_fracture(limits));
        let base = g.weave.worn.len();
        let delta = match d {
            Direction::Wale => [0., 0.002, 0.],
            Direction::Course => [0., 0., -0.002],
        };
        pull(&mut g, 35., delta);
        let count = g.splits().len();
        assert!((2..=10).contains(&count), "{d:?} {count}");
        assert_eq!(g.weave.worn.len(), base + count);
        assert!((mass - g.weave.mass.iter().sum::<f32>()).abs() < 1e-7);
        for (i, s) in g.splits().iter().enumerate() {
            assert_eq!(s.direction, d);
            let v = s.point as usize;
            assert_eq!(g.weave.worn[v], g.weave.worn[base + i]);
            assert!(!g.weave.near.at(v).contains(&((base + i) as u32)));
            assert!(!g.weave.bends.at(v).iter().any(|&(o, _)| o as usize == base + i));
            for (j, bank) in s.banks.iter().enumerate() {
                for &ride in bank {
                    assert!(g.rides[ride as usize].of.contains(&(if j == 0 { v } else { base + i } as u32)));
                }
            }
        }
        check_fit(&mut g);
        release(&mut g);
        check_fit(&mut g);
    }
}

#[test]
fn a_split_opens_recoils_survives_release_and_resets_at_both_resolutions() {
    for grain in [Grain { round: 32, row: 0.009 }, FOLDS] {
        let mut g = sample(grain);
        let worn = g.lies().to_vec();
        assert!(g.enable_fracture(Default::default()));
        pull(&mut g, 35., [0.002, 0., 0.]);
        let gap = |g: &Garment| (0..g.splits().len()).map(|i| g.opening(i).unwrap()).fold(0., f32::max);
        assert!(gap(&g) > 0.01);
        let open = gap(&g);
        let cuts = g.splits().to_vec();
        release(&mut g);
        assert!(gap(&g) > 0.0005 && gap(&g) < open);
        let base = g.weave.worn.len() - cuts.len();
        let v = cuts.iter().flat_map(|s| s.banks.iter().flatten()).next().unwrap();
        assert!(g.pinch_local(*v as usize, 15., 0.015));
        let held = g.cloth.held_points().collect::<Vec<_>>();
        for (i, s) in cuts.iter().enumerate() {
            assert!(!held.contains(&(s.point as usize)) || !held.contains(&(base + i)));
        }
        g.again();
        assert_eq!(g.lies(), worn);
        assert_eq!(g.opening(0), None);
        pull(&mut g, 35., [0.002, 0., 0.]);
        assert_eq!(g.splits(), cuts);
    }
}

#[test]
fn repeated_pulls_at_new_sites_keep_stable_ids_and_consistent_neighborhoods() {
    let mut g = sample(Grain { round: 32, row: 0.009 });
    assert!(g.enable_fracture(Default::default()));
    let mut previous = Vec::new();
    for col in [0, 6, 12, 18, 1, 7] {
        let angle = std::f32::consts::TAU * col as f32 / AROUND as f32;
        let (y, x) = angle.sin_cos();
        assert!(g.pinch_local(MID + col, 35., 0.015));
        for _ in 0..45 {
            g.drag([0.002 * x, 0.002 * y, 0.]);
            g.step(0., FRAME, LIVE);
            g.lies();
        }
        let count = g.splits().len();
        assert!(count >= previous.len() && count - previous.len() <= 10 && count <= 64);
        assert!(g.splits().starts_with(&previous));
        previous = g.splits().to_vec();
        check_fit(&mut g);
        release(&mut g);
    }
    assert!(previous.len() > 10);
}

#[cfg(feature = "compute")]
#[test]
fn rejected_compute_finishes_the_same_tick_and_keeps_cuts_and_pose_together() {
    let mut reference = sample(Grain { round: 32, row: 0.009 });
    assert!(reference.enable_fracture(Default::default()));
    assert!(reference.pinch_local(MID, 35., 0.015));
    let mut external = Compute::new(reference.clone());
    let base = crate::Offsets { points: 90, vertices: 15, faces: 44, bends: 9, contacts: 2 };
    for i in 0..90 {
        let by = [0.001, 0., 0.];
        reference.drag(by);
        external.ready().unwrap().drag(by);
        let b = external.prepare(0., base).unwrap();
        assert_eq!(b.groups.iter().sum::<u32>() as usize, b.order.len());
        let mut order = b.order.clone();
        order.sort_unstable();
        assert!(order.iter().copied().eq(base.vertices..base.vertices + order.len() as u32));
        assert!(b.vertices.chunks_exact(8).all(|v| v[7][2] == base.points as f32));
        assert!(external.ready().is_none());
        assert!(external.prepare(0., base).is_none());
        assert_eq!(external.lies_serial(), reference.lies_serial());
        for v in external.output().unwrap() {
            v[2] = f32::NAN;
        }
        assert!(!external.complete(i % 2 == 0));
        assert!(!external.complete(true));
        reference.tick(0.);
        assert_eq!(external.splits(), reference.splits());
        assert_eq!(external.ready().unwrap().slip(), reference.slip());
        assert_eq!(external.lies_serial(), reference.lies_serial());
    }
    assert!(!reference.splits().is_empty());
}
