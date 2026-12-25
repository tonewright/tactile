// SPDX-License-Identifier: GPL-3.0-or-later
use tactile_fabric::{Garment, Limb, Ring, FOLDS, LIVE, STOCKING};
use tactile_fixtures::{joints, stocking};
use tactile_pull::*;
use tactile_touch::{PINCH, PINCH_REACH};
#[test]
fn fitted_stocking() {
    let yup = |[x, y, z]: [f64; 3]| [x, z, -y];
    let bones: Vec<_> = joints()
        .into_iter()
        .map(|(parent, p)| Bone {
            parent,
            joint: yup(p),
            body: true,
        })
        .collect();
    let slots: Vec<_> = (0..bones.len()).map(Some).collect();
    let fig = Figure {
        bones: &bones,
        left: [1., 0., 0.],
        metre: 1.,
    };
    for width in [1.0, 1.15] {
        let mut m = stocking(0);
        for p in &mut m.places {
            *p = yup(*p);
            p[0] = 0.1 + (p[0] - 0.1) * width;
        }
        let skin: Vec<_> = m
            .triangles
            .iter()
            .map(|t| {
                t.map(|i| {
                    let [x, y, z] = m.places[i as usize];
                    [0.1 + (x - 0.1) * 0.9, y, z * 0.9]
                })
            })
            .collect();
        let surfaces = [&skin[..]];
        let mesh = Mesh {
            places: &m.places,
            weights: &m.weights,
            bones: &slots,
        };
        let found = find(
            &fig,
            &mesh,
            &m.triangles,
            || Under {
                surfaces: &surfaces,
                game: false,
            },
            Asked::default(),
        )
        .unwrap();
        assert_eq!(found.vertices().count(), found.distances().count());
        assert!((found.length() - 0.7).abs() < 0.002);
        let rings = found
            .sections()
            .iter()
            .map(|s| Ring::from_section(s, 1.))
            .collect();
        let points: Vec<_> = m.places.iter().map(|p| p.map(|x| x as f32)).collect();
        let limb = Limb::new(
            rings,
            m.triangles.iter().map(|t| t.map(|i| points[i as usize])),
        )
        .unwrap();
        let mut g =
            Garment::new(&points, &m.triangles, limb, STOCKING, FOLDS, [0., -1., 0.]).unwrap();
        assert!(g.pinch(0, PINCH, PINCH_REACH));
        for _ in 0..30 {
            g.drag([0., -0.05 / 30., 0.]);
            g.step(0., 1. / 60., LIVE);
        }
        let travel = g.let_go().unwrap();
        for _ in 0..90 {
            g.step(travel, 1. / 60., LIVE);
        }
        let edge = points[0][1] - g.lies()[..24].iter().map(|p| p.at[1]).sum::<f32>() / 24.;
        assert!((travel - 0.05).abs() < 0.001 && (edge - 0.05).abs() < 0.005);
    }
}
