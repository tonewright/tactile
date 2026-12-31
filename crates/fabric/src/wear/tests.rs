use super::*;
use crate::STOCKING;

fn tube() -> (Vec<P>, Vec<[u32; 3]>) {
    let mut points = vec![];
    let mut faces = vec![];
    for row in 0..=32 {
        let d = row as f32 * 0.015;
        for i in 0..32 {
            let (s, c) = (TAU * i as f32 / 32.).sin_cos();
            points.push([d * 0.04 + (0.075 - d * 0.06) * c, (0.08 - d * 0.04) * s, -d]);
            if row != 0 {
                let a = (row - 1) * 32 + i;
                let b = (row - 1) * 32 + (i + 1) % 32;
                faces.extend([[a, a + 32, b], [b, a + 32, b + 32]]);
            }
        }
    }
    (points, faces)
}

#[test]
fn travel_preserves_order_contact_and_trim_registration() {
    let (points, faces) = tube();
    let fit = WearFit::new(&points, &faces).unwrap();
    let trim = fit.trim(&points[..96]).unwrap();
    for mm in [0, 1, 20, 80, 200] {
        let travel = mm as f32 / 1000.;
        let pose = fit.pose(travel, STOCKING).unwrap();
        assert_eq!(pose.points[..96], trim.pose(travel, STOCKING).unwrap().points);
        for (i, p) in pose.points.iter().enumerate() {
            let depth = -p.at[2];
            if i < 32 {
                assert!((depth - travel).abs() < 1e-6);
            }
            if i >= 32 {
                assert!(pose.points[i - 32].at[2] > p.at[2]);
            }
            if mm == 0 || i >= 32 * 27 {
                assert_eq!(p.at, points[i]);
            }
            let radius = ((p.at[0] - depth * 0.04) / (0.075 - depth * 0.06)).hypot(p.at[1] / (0.08 - depth * 0.04));
            assert!((0.999..1.12).contains(&radius), "{mm} {i} {radius}");
            for row in p.turn {
                assert!((row.iter().map(|x| x * x).sum::<f32>() - 1.).abs() < 1e-5);
            }
        }
    }
}

#[test]
fn reject_invalid_indices_non_tubes_and_distant_details() {
    let (points, faces) = tube();
    assert!(matches!(WearFit::new(&points, &[[0, 1, u32::MAX]]), Err(WearError::Geometry)));
    let flat: Vec<_> = points.iter().map(|p| [0., p[1], p[2]]).collect();
    assert!(matches!(WearFit::new(&flat, &faces), Err(WearError::NotTube)));
    let fit = WearFit::new(&points, &faces).unwrap();
    assert!(matches!(fit.trim(&[[0.3, 0., 0.]]), Err(WearError::Detached)));
    assert!(matches!(fit.pose(f32::NAN, STOCKING), Err(WearError::Input)));
}

#[test]
fn held_opening_releases_under_load_and_replays_at_shared_ticks() {
    let (points, faces) = tube();
    let fit = WearFit::new(&points, &faces).unwrap();
    let mut a = fit.motion(STOCKING, 0.2).unwrap();
    let mut b = fit.motion(STOCKING, 0.2).unwrap();
    for frame in 0..72 {
        let drive = |tick: usize| (tick < 72).then_some((tick as f32 * 0.003).min(0.18));
        for tick in frame * 2..frame * 2 + 2 {
            a.tick(drive(tick)).unwrap();
            a.sample(&fit).unwrap();
        }
        for tick in frame * 2..frame * 2 + 2 {
            b.tick(drive(tick)).unwrap();
        }
        assert_eq!(a.sample(&fit).unwrap().points, b.sample(&fit).unwrap().points);
        if frame == 35 {
            assert!((a.travel() - 0.18).abs() < 1e-6)
        }
    }
    assert!(a.travel() < 0.18);
    let at = a.travel();
    assert_eq!(a.tick(Some(f32::NAN)), Err(WearError::Input));
    assert_eq!(a.travel(), at);
}

#[test]
fn compression_folds_outside_the_support_and_never_moves_the_anchor() {
    let (points, faces) = tube();
    let fit = WearFit::new(&points, &faces).unwrap();
    assert!(!fit.accepts(0.5));
    assert!(matches!(fit.trim(&[[0.09, 0., 0.]]), Err(WearError::Detached)));
    let pose = fit.pose(0.2, STOCKING).unwrap();
    // Sample one meridian below the welt against the analytic taper.
    let gap: Vec<_> = pose
        .points
        .iter()
        .step_by(32)
        .map(|p| {
            let depth = -p.at[2];
            p.at[0] - depth * 0.04 - (0.075 - depth * 0.06)
        })
        .collect();
    let peaks = gap[6..22].windows(3).filter(|w| w[1] > w[0] && w[1] > w[2] && w[1] > 0.002).count();
    assert!(peaks >= 2);
    assert_eq!(pose.points.last().unwrap().at, *points.last().unwrap());
}

#[test]
fn shared_support_cannot_change_until_trim_and_motion_are_dropped() {
    let (points, faces) = tube();
    let mut fit = WearFit::new(&points, &faces).unwrap();
    let trim = fit.trim(&points[..96]).unwrap();
    assert_eq!(fit.bind_body(&points, &faces), Err(WearError::InUse));
    let motion = fit.motion(STOCKING, 0.1).unwrap();
    drop(trim);
    assert_eq!(fit.bind_body(&points, &faces), Err(WearError::InUse));
    drop(motion);
    assert!(fit.bind_body(&points, &faces).unwrap());
}

#[test]
fn separate_contact_surface_tracks_radius_and_rejects_ambiguity() {
    let (points, faces) = tube();
    let mut fit = WearFit::new(&points, &faces).unwrap();
    let remote: Vec<_> = points.iter().map(|p| [p[0] + 1., p[1], p[2]]).collect();
    assert!(!fit.bind_body(&remote, &faces).unwrap());
    let body: Vec<_> = points.iter().map(|p| [p[0] * 0.94, p[1] * 0.94, p[2]]).collect();
    let shell = fit.pose(0.08, STOCKING).unwrap();
    assert!(fit.bind_body(&body, &faces).unwrap());
    assert!(fit.has_body());
    assert_eq!(fit.bind_body(&body, &faces), Err(WearError::Ambiguous));
    let worn = fit.pose(0.08, STOCKING).unwrap();
    let x = worn.points[0].at[0];
    assert!(x < shell.points[0].at[0] - 0.003);
    assert!(x >= (0.075 - 0.08 * 0.06 + 0.08 * 0.04) * 0.94);
    assert!(!fit.accepts_knit(0.479, STOCKING));
    assert!(fit.pose(0.479, STOCKING).is_err());
}

#[test]
fn grip_and_stiffness_change_the_held_and_released_response() {
    let (points, faces) = tube();
    let fit = WearFit::new(&points, &faces).unwrap();
    let run = |knit| {
        let mut m = fit.motion(knit, 0.2).unwrap();
        for t in 0..96 {
            m.tick(Some((t as f32 * 0.003).min(0.16))).unwrap();
        }
        let held = m.sample(&fit).unwrap();
        for _ in 0..120 {
            m.tick(None).unwrap();
        }
        (held, m.travel())
    };
    let (dry, at) = run(STOCKING);
    let (smooth, slid) = run(Knit { grip: 0., slip: 0., ..STOCKING });
    let (stiff, _) = run(Knit { bend: STOCKING.bend * 3., ..STOCKING });
    assert_ne!(dry.points, smooth.points);
    assert_ne!(dry.points, stiff.points);
    assert!((at - slid).abs() > 1e-4);
}

#[test]
fn pendant_ends_move_without_lifting_the_seam() {
    let (points, faces) = tube();
    let fit = WearFit::new(&points, &faces).unwrap();
    let detail: Vec<_> = [0, 1, 2, 5, 6, 8, 5, 7, 8].into_iter().map(|i| points[i * 32]).collect();
    let sewn = fit.trim(&detail).unwrap();
    let swinging = fit.trim_mesh(&detail, &[[0, 1, 2], [3, 4, 5], [6, 7, 8]]).unwrap();
    assert!(swinging.pivot.is_some());
    let mut motion = fit.motion(STOCKING, 0.2).unwrap();
    let mut lift = 0f32;
    for t in 1..60 {
        motion.tick(Some(t as f32 * 0.003)).unwrap();
        let bound = motion.sample(&sewn).unwrap();
        let free = motion.sample(&swinging).unwrap();
        assert_eq!(bound.points[..3], free.points[..3]);
        lift = lift.max(free.points[5].at[0] - bound.points[5].at[0]);
    }
    assert!(lift > 1e-6);
}

#[test]
fn short_steps_follow_the_centreline_even_during_contact_ramp() {
    let (mut points, faces) = tube();
    for p in &mut points {
        p[0] -= 0.4 * p[2];
    }
    let fit = WearFit::new(&points, &faces).unwrap();
    let pose = fit.pose(0.009, STOCKING).unwrap();
    let centre = (pose.points[32].at[0] + pose.points[48].at[0]) * 0.5;
    assert!((centre - 0.44 * (0.015 + 0.009)).abs() < 0.0003);
    let held = fit.held(0.009, STOCKING).unwrap();
    assert_eq!(held.sample(&fit).unwrap().points, pose.points);
    assert!(!held.supports(&WearFit::new(&points, &faces).unwrap()));
}
