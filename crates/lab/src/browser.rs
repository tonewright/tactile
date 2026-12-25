// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::cell::RefCell;
use tactile_fabric::LIVE;
use tactile_touch::{PINCH, PINCH_REACH};

struct Scene {
    garment: Garment,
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
    SCENE.set(Some(Scene { garment: sleeve(fine, grip), points: Vec::with_capacity(N * ROWS), travel: 0. }));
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
    scene(|s| s.garment.pinch(i, pressure * PINCH, PINCH_REACH))
}
#[no_mangle]
pub extern "C" fn pinch_local(i: usize, pressure: f32) -> bool {
    scene(|s| s.garment.pinch_local(i, pressure * PINCH, PINCH_REACH))
}
#[no_mangle]
pub extern "C" fn drag(dx: f32, dy: f32, dz: f32) {
    scene(|s| s.garment.drag([dx, dy, dz]));
}
#[no_mangle]
pub extern "C" fn release() -> f32 {
    scene(|s| {
        if let Some(t) = s.garment.let_go() {
            s.travel = t;
        }
        s.travel
    })
}
#[no_mangle]
pub extern "C" fn step() -> usize {
    scene(|s| {
        s.garment.step(s.travel, 1. / 60., LIVE);
        s.garment.moving()
    })
}
#[no_mangle]
pub extern "C" fn positions() -> *const [f32; 3] {
    scene(|s| {
        s.points.clear();
        s.points.extend(s.garment.lies().iter().map(|p| p.at));
        s.points.as_ptr()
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
        s.garment.again();
        s.travel = 0.;
    })
}

#[no_mangle]
pub extern "C" fn slip() -> f32 {
    scene(|s| s.garment.slip().unwrap_or(0.))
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
    SCENE.set(Some(Scene { garment, points: Vec::new(), travel: 0. }));
    true
}
