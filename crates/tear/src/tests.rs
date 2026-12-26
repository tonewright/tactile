// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

use super::{Field, Pieces, Rest, Tear, Torn};

const SIZE: f32 = 200.0;
const CELLS: u32 = 40;
const REST: Rest = Rest { up: [0.0, 1.0, 0.0], per_metre: 1000.0 };

struct Sheet {
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    triangles: Vec<[u32; 3]>,
}

impl Sheet {
    fn pieces(&self) -> Pieces<'_> {
        Pieces { positions: &self.positions, uvs: &self.uvs, triangles: &self.triangles }
    }
}

fn sheet(seam_at: Option<f32>, slit: bool) -> Sheet {
    let mut sheet = Sheet { positions: Vec::new(), uvs: Vec::new(), triangles: Vec::new() };
    let step = SIZE / CELLS as f32;
    let vertex = |x: u32, y: u32, island: u32, sheet: &mut Sheet| {
        let (px, py) = (x as f32 * step, y as f32 * step);
        sheet.positions.push([px, py, if slit { island as f32 } else { 0.0 }]);
        sheet.uvs.push([px / SIZE / 2.0 + island as f32 * 0.5, 1.0 - py / SIZE]);
        (sheet.positions.len() - 1) as u32
    };
    for y in 0..CELLS {
        for x in 0..CELLS {
            let island = seam_at.is_some_and(|at| y as f32 * step >= at) as u32;
            let [a, b, c, d] =
                [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)].map(|(x, y)| vertex(x, y, island, &mut sheet));
            sheet.triangles.push([a, b, c]);
            sheet.triangles.push([a, c, d]);
        }
    }
    sheet
}

fn field(pieces: Pieces<'_>, rest: Rest, tears: &[Tear]) -> Option<Field> {
    super::field(&[Torn { pieces, tears }], rest)
}

fn texel_at(field: &Field, [u, v]: [f32; 2]) -> [u8; 4] {
    let side = field.sides[0];
    let (tx, ty) = ((u * side as f32) as u32, (v * side as f32) as u32);
    field.bytes[((ty * side + tx) * 4) as usize..][..4].try_into().unwrap()
}

fn on_sheet([x, y]: [f32; 2], island: u32) -> [f32; 2] {
    [x / SIZE / 2.0 + island as f32 * 0.5, 1.0 - y / SIZE]
}

fn laddered(field: &Field, [x, y]: [f32; 2], island: u32) -> bool {
    (-12..=12).any(|k| texel_at(field, on_sheet([(x + k as f32 * 0.5).clamp(0.0, SIZE - 0.1), y], island))[2] > 60)
}

fn holed(field: &Field, at: [f32; 2], island: u32) -> bool {
    texel_at(field, on_sheet(at, island))[0] > 128
}

fn snag(at: [f32; 2], up: f32, down: f32) -> Tear {
    Tear { at: Some([at[0], at[1], 0.0]), up, down, ..Tear::default() }
}

#[test]
fn a_snag_s_ladder_runs_each_way_along_the_wale_and_no_further_than_its_length() {
    let field = field(sheet(None, false).pieces(), REST, &[snag([100.0, 100.0], 60.0, 40.0)]).unwrap();
    assert!(
        laddered(&field, [100.0, 115.0], 0) && laddered(&field, [100.0, 90.0], 0),
        "open above and below its break"
    );
    assert!(!laddered(&field, [100.0, 170.0], 0) && !laddered(&field, [100.0, 50.0], 0), "whole past each length");
    assert!(!laddered(&field, [120.0, 105.0], 0) && !holed(&field, [100.0, 100.0], 0), "whole beside it, and no hole");
}

#[test]
fn a_ladder_runs_on_through_the_corners_of_a_bent_cloth() {
    let mut bent = sheet(None, false);
    let height = |x: f32, y: f32| {
        6.0 * (x * 0.21).sin() * (y * 0.13).cos() + 1.5 * ((x * 12.9898 + y * 78.233).sin() * 43758.547).fract()
    };
    bent.positions.iter_mut().for_each(|p| p[2] = height(p[0], p[1]));
    let stopped: Vec<f32> = (0..40)
        .map(|k| 60.0 + k as f32 * 2.0)
        .filter(|&x| {
            let tear = Tear { at: Some([x, 60.0, height(x, 60.0)]), up: 120.0, ..Tear::default() };
            let field = super::field(&[Torn { pieces: bent.pieces(), tears: &[tear] }], REST).unwrap();
            !(90..110).any(|y| laddered(&field, [x, y as f32], 0))
        })
        .collect();
    assert!(stopped.is_empty(), "{stopped:?}");
}

#[test]
fn a_ladder_keeps_its_place_round_a_limb_that_leans() {
    let (round, tall, lean, radius) = (32u32, 60u32, 0.8f32, 50.0f32);
    let mut limb = Sheet { positions: Vec::new(), uvs: Vec::new(), triangles: Vec::new() };
    let point = |turn: f32, along: f32| [radius * turn.cos() + along * lean, along, radius * turn.sin()];
    for y in 0..=tall {
        for x in 0..=round {
            limb.positions.push(point(x as f32 / round as f32 * std::f32::consts::TAU, y as f32 * 5.0));
            limb.uvs.push([x as f32 / round as f32, 1.0 - y as f32 / tall as f32]);
        }
    }
    for y in 0..tall {
        for x in 0..round {
            let a = y * (round + 1) + x;
            limb.triangles.extend([[a, a + 1, a + round + 2], [a, a + round + 2, a + round + 1]]);
        }
    }
    let [x, y, z] = point(0.25 * std::f32::consts::TAU, 60.0);
    let field =
        field(limb.pieces(), REST, &[Tear { at: Some([x, y, z]), up: 260.0, width: 8.0, ..Tear::default() }]).unwrap();
    let turns: Vec<f32> = (0..200)
        .map(|k| k as f32 / 200.0)
        .filter(|&u| (95..115).any(|y| texel_at(&field, [u, 1.0 - y as f32 / 300.0])[2] > 60))
        .collect();
    assert!(!turns.is_empty() && turns.iter().all(|u| (u - 0.25).abs() < 0.08), "it drifts round to {turns:?}");
}

#[test]
fn a_hole_s_ladders_run_from_its_width_each_to_its_own_length() {
    let field =
        field(sheet(None, false).pieces(), REST, &[Tear { hole: 40.0, ..snag([100.0, 40.0], 140.0, 0.0) }]).unwrap();
    let runs = |y: f32| {
        let row: Vec<bool> =
            (0..160).map(|k| texel_at(&field, on_sheet([60.0 + k as f32 * 0.5, y], 0))[2] > 90).collect();
        row.windows(2).filter(|w| !w[0] && w[1]).count()
    };
    let columns =
        |y: f32| (0..160).filter(|&k| texel_at(&field, on_sheet([60.0 + k as f32 * 0.5, y], 0))[2] > 90).count();
    assert!((75..100).map(|y| runs(y as f32)).max().unwrap() >= 3, "several ladders side by side");
    assert!(columns(72.0) > columns(110.0) && columns(110.0) > columns(160.0), "fewer the further from the hole");
}

#[test]
fn a_ladder_crosses_where_the_uvs_split_and_stops_where_the_cloth_does() {
    let joined = field(sheet(Some(110.0), false).pieces(), REST, &[snag([100.0, 100.0], 90.0, 0.0)]).unwrap();
    assert!(laddered(&joined, [100.0, 105.0], 0), "open below the split");
    assert!(laddered(&joined, [100.0, 120.0], 1), "open above it");
    let slit = field(sheet(Some(110.0), true).pieces(), REST, &[snag([100.0, 100.0], 90.0, 0.0)]).unwrap();
    assert!(laddered(&slit, [100.0, 105.0], 0), "open below the slit");
    assert!(!laddered(&slit, [100.0, 112.0], 1) && !laddered(&slit, [100.0, 120.0], 1), "whole past it");
}

#[test]
fn a_tear_opens_only_the_pieces_it_may_and_another_cloth_s_tears_open_theirs() {
    let whole = sheet(Some(110.0), false);
    let (below, above): (Vec<[u32; 3]>, Vec<[u32; 3]>) =
        whole.triangles.iter().partition(|t| whole.positions[t[0] as usize][1] < 110.0);
    let (below, above) = (
        Pieces { positions: &whole.positions, uvs: &whole.uvs, triangles: &below },
        Pieces { positions: &whole.positions, uvs: &whole.uvs, triangles: &above },
    );
    let (ladder, hole) = ([snag([100.0, 100.0], 90.0, 0.0)], [Tear { hole: 10.0, ..snag([40.0, 160.0], 0.0, 0.0) }]);
    let field =
        super::field(&[Torn { pieces: below, tears: &ladder }, Torn { pieces: above, tears: &hole }], REST).unwrap();
    assert!(
        laddered(&field, [100.0, 105.0], 0) && !laddered(&field, [100.0, 120.0], 1),
        "the ladder stops at the piece it may not open"
    );
    assert!(holed(&field, [40.0, 160.0], 1), "the other piece's hole opens");
}

#[test]
fn a_hole_is_as_wide_as_stated_bare_in_its_middle_and_reaches_past_its_island_s_edge() {
    let hole = |x: f32| {
        field(sheet(None, false).pieces(), REST, &[Tear { hole: 12.0, ..snag([x, 100.0], 0.0, 0.0) }]).unwrap()
    };
    let middle = hole(100.0);
    assert!(texel_at(&middle, on_sheet([100.0, 100.0], 0))[2] == 255 && holed(&middle, [104.0, 100.0], 0), "bare");
    assert!(!holed(&middle, [108.0, 100.0], 0) && !holed(&middle, [92.0, 100.0], 0), "whole past its width");
    let edge = hole(199.0);
    let side = edge.sides[0];
    let red = |column: u32| edge.bytes[((side / 2 * side + column) * 4) as usize];
    assert!(red(side / 2 - 1) > 128 && red(side / 2) > 128 && red(side / 2 + 1) > 128, "open two texels past the edge");
    assert_eq!(red(side / 2 + 3), 0, "and untouched past that");
}

#[test]
fn a_small_hole_opens_with_no_ladder_run_from_it_or_where_the_cloth_ends() {
    for at in [[100.0, 100.0], [100.0, 199.5], [100.0, 0.5]] {
        let field = field(sheet(None, false).pieces(), REST, &[Tear { hole: 2.5, ..snag(at, 0.0, 0.0) }]).unwrap();
        assert!(field.bytes.chunks(4).any(|t| t[0] > 128), "at {at:?}");
    }
}

#[test]
fn a_cloth_whose_every_triangle_is_drawn_from_both_sides_tears_as_one_drawn_once() {
    let once = sheet(None, false);
    let mut twice = sheet(None, false);
    twice.triangles.extend(once.triangles.iter().map(|&[a, b, c]| [a, c, b]));
    let tears = [Tear { hole: 12.0, ..snag([100.0, 100.0], 60.0, 40.0) }];
    assert_eq!(field(twice.pieces(), REST, &tears).unwrap().bytes, field(once.pieces(), REST, &tears).unwrap().bytes);
}

#[test]
fn threads_cross_a_ladder_at_the_spacing_stated() {
    let tear = Tear { rungs: 4.0, width: 12.0, ..snag([100.0, 50.0], 120.0, 0.0) };
    let threads = |tear: Tear| {
        let field = field(sheet(None, false).pieces(), REST, &[tear]).unwrap();
        let column: Vec<bool> = (0..200)
            .map(|k| texel_at(&field, on_sheet([100.0, 60.0 + k as f32 * 0.4], 0)))
            .filter(|t| *t != super::UNTOUCHED)
            .map(|t| t[1] > 128)
            .collect();
        column.windows(2).filter(|w| w[0] != w[1]).count()
    };
    assert!((17..=23).contains(&threads(tear)), "a thread each 4 mm over 80, {}", threads(tear));
    assert_eq!(threads(Tear { rungs: 0.0, ..tear }), 0, "no rungs, no threads");
}

#[test]
fn a_scatter_is_the_seed_s_keeps_its_tears_apart_and_off_an_open_edge() {
    let (round, tall, radius) = (32u32, 80u32, 60.0f32);
    let mut limb = Sheet { positions: Vec::new(), uvs: Vec::new(), triangles: Vec::new() };
    for y in 0..=tall {
        for x in 0..=round {
            let turn = x as f32 / round as f32 * std::f32::consts::TAU;
            limb.positions.push([radius * turn.cos(), y as f32 * 10.0, radius * turn.sin()]);
            limb.uvs.push([x as f32 / round as f32, 1.0 - y as f32 / tall as f32]);
        }
    }
    for y in 0..tall {
        for x in 0..round {
            let a = y * (round + 1) + x;
            limb.triangles.extend([[a, a + 1, a + round + 2], [a, a + round + 2, a + round + 1]]);
        }
    }
    let torn = |seed, count| {
        field(limb.pieces(), REST, &[Tear { at: None, count, seed, hole: 12.0, ..Tear::default() }]).unwrap()
    };
    assert_eq!(torn(1, 6).bytes, torn(1, 6).bytes);
    assert_ne!(torn(1, 6).bytes, torn(2, 6).bytes);
    assert_ne!(torn(1, 12).bytes, torn(1, 6).bytes);
    for seed in 0..8 {
        let field = torn(seed, 6);
        let open: Vec<[f32; 2]> = (0..200)
            .flat_map(|y| (0..100).map(move |x| [x as f32 / 100.0, (y as f32 + 0.5) / 200.0]))
            .filter(|&uv| texel_at(&field, uv)[0] > 128)
            .collect();
        let quarters: std::collections::BTreeSet<u32> = open.iter().map(|uv| (uv[0] * 4.0) as u32).collect();
        assert!(quarters.len() >= 3, "round the limb, seed {seed}: {quarters:?}");
        assert!(open.iter().all(|uv| (0.08..0.92).contains(&uv[1])), "off its open edges, seed {seed}");
    }
}

#[test]
fn a_point_far_from_the_pieces_tears_nothing_and_is_named() {
    let pieces = sheet(None, false);
    let field = field(pieces.pieces(), REST, &[Tear { at: Some([100.0, 100.0, 80.0]), hole: 10.0, ..Tear::default() }])
        .unwrap();
    assert_eq!(field.far, vec![(0, 0)]);
    assert!(!holed(&field, [100.0, 100.0], 0));
}

#[test]
fn a_field_holds_every_level_down_to_one_texel() {
    let field = field(sheet(None, false).pieces(), REST, &[]).unwrap();
    assert_eq!(*field.sides.last().unwrap(), 1);
    assert_eq!(field.bytes.len() as u32, field.sides.iter().map(|side| side * side * 4).sum::<u32>());
}

#[test]
fn no_triangle_with_an_area_makes_no_field() {
    let flat = Sheet { positions: vec![[0.0; 3]; 3], uvs: vec![[0.0; 2]; 3], triangles: vec![[0, 1, 2]] };
    assert!(field(flat.pieces(), REST, &[]).is_none());
}

fn apply(bytes: &mut [u8], side: u32, r: &super::Region) {
    let [x, y] = r.origin;
    let [w, h] = r.size;
    assert!(x + w <= side && y + h <= side && r.bytes.len() == (4 * w * h) as usize);
    for j in 0..h {
        let at = (4 * ((y + j) * side + x)) as usize;
        let offset = (4 * j * w) as usize;
        bytes[at..at + 4 * w as usize].copy_from_slice(&r.bytes[offset..offset + 4 * w as usize]);
    }
}

#[test]
fn incremental_damage_survives_more_marks_and_clears_without_refitting() {
    let mesh = sheet(Some(110.), false);
    let mut damage = super::Damage::new(mesh.pieces(), REST).unwrap();
    let side = damage.side();
    let hole = Tear { hole: 15., ..snag([100., 90.], 65., 23.) };
    let mut pixels = super::UNTOUCHED.repeat((side * side) as usize);
    let first = damage.add(hole).unwrap();
    apply(&mut pixels, side, &first);
    assert_eq!(pixels, field(mesh.pieces(), REST, &[hole]).unwrap().bytes[..pixels.len()]);
    let other = Tear { at: Some([147., 48., 0.]), up: 14., ..hole };
    let second = damage.add(other).unwrap();
    assert!(second.bytes.len() < pixels.len() / 2);
    let old = pixels.clone();
    apply(&mut pixels, side, &second);
    assert_ne!(pixels, old);
    assert!(old.chunks_exact(4).zip(pixels.chunks_exact(4)).all(|(a, b)| b[0] >= a[0] && b[2] >= a[2]));
    damage.clear();
    let again = damage.add(hole).unwrap();
    assert_eq!((again.origin, again.size, again.bytes), (first.origin, first.size, first.bytes));
}

#[test]
fn malformed_or_distant_breaks_leave_no_mark() {
    let mesh = sheet(None, false);
    assert!(super::Damage::new(mesh.pieces(), Rest { per_metre: 0., ..REST }).is_none());
    let mut damage = super::Damage::new(mesh.pieces(), REST).unwrap();
    for tear in [
        Tear { hole: f32::NAN, ..Tear::default() },
        Tear { count: u32::MAX, ..Tear::default() },
        snag([800., 900.], 5., 10.),
    ] {
        assert!(damage.add(tear).is_none());
    }
}

#[test]
fn a_bad_anchor_does_not_suppress_valid_tears() {
    let mesh = sheet(None, false);
    let ok = snag([70., 80.], 30., 25.);
    let bad = snag([f32::INFINITY, 0.], 35., 25.);
    let mixed = field(mesh.pieces(), REST, &[bad, ok]).unwrap();
    assert_eq!(mixed.far, [(0, 0)]);
    assert_eq!(mixed.bytes, field(mesh.pieces(), REST, &[ok]).unwrap().bytes);
}

#[test]
fn a_growing_tear_refreshes_the_padding_on_both_uv_islands() {
    let mesh = sheet(Some(110.), false);
    let mut damage = super::Damage::new(mesh.pieces(), REST).unwrap();
    let side = damage.side();
    let mut pixels = super::UNTOUCHED.repeat((side * side) as usize);
    let small = Tear { hole: 6., ..snag([80., 110.], 0., 0.) };
    let big = Tear { hole: 26., ..small };
    for mark in [small, big] {
        apply(&mut pixels, side, &damage.add(mark).unwrap());
        assert!(damage.add(mark).is_none());
    }
    let complete = field(mesh.pieces(), REST, &[small, big]).unwrap();
    for (p, q) in pixels.chunks_exact(4).zip(complete.bytes.chunks_exact(4)) {
        assert_eq!((p[0], p[2]), (q[0], q[2]));
    }
}
