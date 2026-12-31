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
fn compression_eases_in_at_the_band_and_out_at_the_anchor() {
    let (points, faces) = tube();
    let fit = WearFit::new(&points, &faces).unwrap();
    for travel in [0.02, 0.08, 0.2, 0.45] {
        let guide = Guide::new(&fit.profile, travel, STOCKING);
        let step = (guide.end - guide.welt) / 1000.;
        let mut previous = guide.shift(0.);
        assert_eq!(previous, travel);
        for i in 1..=1000 {
            let shift = guide.shift(i as f32 / 1000.);
            let shortening = previous - shift;
            assert!((0. ..step).contains(&shortening));
            if i == 1 || i == 1000 {
                assert!(shortening < 0.1 * step);
            }
            previous = shift;
        }
        assert_eq!(previous, 0.);
    }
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
