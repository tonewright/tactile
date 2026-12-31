// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! Simulate a fitted knit tube with stretch, bending, grip and contact between folds.
//! Lengths are in metres, forces in newtons and times in seconds.

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod wasm;
#[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
use contour_math::lanes::Four;
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
use wasm::Four;

mod cuff;
pub use cuff::Indent;
mod fracture;
pub use fracture::{Direction, Fracture, Split};
mod knit;
mod layers;
mod limb;
mod pinch;
mod solver;
mod tube;
mod wear;
mod weave;
pub use wear::{Upright, WearError, WearFit, WearMotion, WearPose};
#[cfg(not(target_arch = "wasm32"))]
pub mod worker;

pub use knit::{Knit, FISHNET, LACE, SHEER, STOCKING};
pub use limb::{Limb, Ring};
pub use solver::{Effort, LIVE};
pub use tube::{Garment, Grain, Lies, FOLDS};

#[cfg(test)]
mod tests;
