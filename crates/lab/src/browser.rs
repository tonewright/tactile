// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::cell::RefCell;
use tactile_fabric::{Compute, Offsets, LIVE};
use tactile_touch::{PINCH, PINCH_REACH};

struct Scene {
    body: Compute,
    layout: [u32; 15],
    points: Vec<[f32; 3]>,
    travel: f32,
}

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
}

fn scene<T>(f: impl FnOnce(&mut Scene) -> T) -> T {
    SCENE.with_borrow_mut(|s| f(s.as_mut().expect("call reset first")))
}

#[no_mangle]
pub extern "C" fn reset(fine: bool, grip: f32) {
    SCENE.set(Some(Scene {
        body: Compute::new(sleeve(fine, grip)),
        layout: [0; 15],
        points: Vec::with_capacity(N * ROWS),
        travel: 0.,
    }));
}
#[no_mangle]
pub extern "C" fn around() -> usize {
    N
}
#[no_mangle]
pub extern "C" fn rows() -> usize {
    ROWS
}
#[no_mangle]
pub extern "C" fn grab(i: usize, pressure: f32) -> bool {
    scene(|s| s.body.ready().unwrap().pinch(i, pressure * PINCH, PINCH_REACH))
}
#[no_mangle]
pub extern "C" fn pinch_local(i: usize, pressure: f32) -> bool {
    scene(|s| s.body.ready().unwrap().pinch_local(i, pressure * PINCH, PINCH_REACH))
}
#[no_mangle]
pub extern "C" fn drag(dx: f32, dy: f32, dz: f32) {
    scene(|s| s.body.ready().unwrap().drag([dx, dy, dz]));
}
#[no_mangle]
pub extern "C" fn release() -> f32 {
    scene(|s| {
        if let Some(t) = s.body.ready().unwrap().let_go() {
            s.travel = t;
        }
        s.travel
    })
}
#[no_mangle]
pub extern "C" fn contacts() -> usize {
    scene(|s| s.body.ready().unwrap().contacts())
}

#[no_mangle]
pub extern "C" fn step() -> usize {
    scene(|s| {
        s.body.ready().unwrap().step(s.travel, 1. / 60., LIVE);
        s.body.ready().unwrap().moving()
    })
}
#[no_mangle]
pub extern "C" fn tick() -> usize {
    scene(|s| {
        s.body.ready().unwrap().tick(s.travel);
        s.body.ready().unwrap().moving()
    })
}

#[no_mangle]
pub extern "C" fn positions() -> *const [f32; 3] {
    scene(|s| {
        s.points.clear();
        s.points.extend(s.body.lies_serial().iter().map(|p| p.at));
        s.points.as_ptr()
    })
}

// Flat metadata for a single call from the worker. Pointers stay valid
// until the next mutation of this Wasm instance.
#[no_mangle]
pub extern "C" fn prepare_compute(points: u32, vertices: u32, faces: u32, bends: u32, contacts: u32) -> *const u32 {
    scene(|s| {
        let Some(b) = s.body.prepare(s.travel, Offsets { points, vertices, faces, bends, contacts }) else {
            return std::ptr::null();
        };
        s.layout = [
            b.positions.as_ptr() as u32,
            b.positions.len() as u32,
            b.vertices.as_ptr() as u32,
            b.vertices.len() as u32 / 8,
            b.faces.as_ptr() as u32,
            b.faces.len() as u32 / 3,
            b.bends.as_ptr() as u32,
            b.bends.len() as u32,
            b.contacts.as_ptr() as u32,
            b.contacts.len() as u32 / 5,
            b.order.as_ptr() as u32,
            b.groups.as_ptr() as u32,
            b.groups.len() as u32,
            b.material.as_ptr() as u32,
            s.body.output().unwrap().as_mut_ptr() as u32,
        ];
        s.layout.as_ptr()
    })
}

#[no_mangle]
pub extern "C" fn complete_compute(accept: bool) -> i32 {
    scene(|s| {
        let valid = s.body.complete(accept);
        let moving = s.body.ready().unwrap().moving() as i32;
        if valid {
            moving
        } else {
            -1 - moving
        }
    })
}

thread_local! {
    static INPUT: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

// The view writes only between reserve and fit. No Rust borrow crosses that interval.
#[no_mangle]
pub extern "C" fn reserve(count: usize) -> *mut u32 {
    if count > 3_000_000 {
        return std::ptr::null_mut();
    }
    INPUT.with_borrow_mut(|v| {
        v.resize(count, 0);
        v.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn fit(fine: bool, grip: f32) -> bool {
    dress(fine, grip, 0)
}

#[no_mangle]
pub extern "C" fn again() {
    scene(|s| {
        s.body.ready().unwrap().again();
        s.travel = 0.;
    })
}

#[no_mangle]
pub extern "C" fn slip() -> f32 {
    scene(|s| s.body.ready().unwrap().slip().unwrap_or(0.))
}

#[no_mangle]
pub extern "C" fn dress(fine: bool, grip: f32, material: u32) -> bool {
    use tactile_fabric::{FISHNET, LACE, SHEER};
    let Some(&knit) = [STOCKING, LACE, SHEER, FISHNET].get(material as usize) else {
        return false;
    };
    let Some(garment) = INPUT.with_borrow(|w| specimen::with_knit(w, fine, grip, knit)) else {
        return false;
    };
    SCENE.set(Some(Scene { body: Compute::new(garment), layout: [0; 15], points: Vec::new(), travel: 0. }));
    true
}

// Only fitted hosts which can update their index buffer opt in.
#[no_mangle]
pub extern "C" fn breakable() -> bool {
    scene(|s| s.body.ready().unwrap().enable_fracture(tactile_fabric::Fracture::default()))
}

#[no_mangle]
pub extern "C" fn split_count() -> usize {
    scene(|s| s.body.splits().len())
}

#[no_mangle]
pub extern "C" fn opening(i: usize) -> f32 {
    scene(|s| s.body.ready().unwrap().opening(i).unwrap_or_default())
}

// All pointers are borrowed until the next mutation of this instance.
#[no_mangle]
pub extern "C" fn split_anchor(i: usize) -> *const f32 {
    scene(|s| s.body.splits().get(i).map_or(std::ptr::null(), |e| e.rest.as_ptr()))
}

#[no_mangle]
pub extern "C" fn bank_len(i: usize, side: usize) -> usize {
    scene(|s| s.body.splits().get(i).and_then(|e| e.banks.get(side)).map_or(0, Vec::len))
}

#[no_mangle]
pub extern "C" fn bank(i: usize, side: usize) -> *const u32 {
    scene(|s| s.body.splits().get(i).and_then(|e| e.banks.get(side)).map_or(std::ptr::null(), |v| v.as_ptr()))
}

// Each damage worker owns a separate Wasm instance. No solver buffers or
// live JS views cross the worker boundary. Lengths are millimetres except
// for the rest mesh and the break anchor (metres, Z up).
thread_local! {
    static DAMAGE: RefCell<Option<tactile_tear::Damage>> = const { RefCell::new(None) };
    static PATCH: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn prepare(words: &[u32], count: usize) -> Option<tactile_tear::Damage> {
    use tactile_tear::{Damage, Pieces, Rest};
    if count == 0 || count > words.len() / 5 {
        return None;
    }
    let (mesh, faces) = words.split_at(5 * count);
    let (faces, tail) = faces.as_chunks::<3>();
    if !tail.is_empty() {
        return None;
    }
    let floats = mesh.iter().copied().map(f32::from_bits).collect::<Vec<_>>();
    let (positions, uvs) = floats.split_at(3 * count);
    Damage::new(
        Pieces { positions: positions.as_chunks().0, uvs: uvs.as_chunks().0, triangles: faces },
        Rest { up: [0., 0., 1.], per_metre: 1. },
    )
}

#[no_mangle]
pub extern "C" fn prepare_tears(vertices: usize) -> u32 {
    let damage = INPUT.with_borrow_mut(|words| prepare(&std::mem::take(words), vertices));
    let side = damage.as_ref().map_or(0, tactile_tear::Damage::side);
    DAMAGE.set(damage);
    side
}

#[no_mangle]
pub extern "C" fn mend() {
    DAMAGE.with_borrow_mut(|d| {
        if let Some(d) = d {
            d.clear()
        }
    });
}

/// The returned pointer is valid until the next call. Four little-endian u32s
/// (x, y, width, height) precede tightly packed RGBA8 rows.
#[no_mangle]
pub extern "C" fn tear(x: f32, y: f32, z: f32, hole: f32, up: f32, down: f32, rungs: f32, seed: u32) -> *const u8 {
    let mark = tactile_tear::Tear { at: Some([x, y, z]), hole, up, down, rungs, seed, ..Default::default() };
    let Some(region) = DAMAGE.with_borrow_mut(|d| d.as_mut()?.add(mark)) else { return std::ptr::null() };
    PATCH.with_borrow_mut(|p| {
        p.clear();
        p.extend(region.origin.into_iter().chain(region.size).flat_map(u32::to_le_bytes));
        p.extend_from_slice(&region.bytes);
        p.as_ptr()
    })
}
