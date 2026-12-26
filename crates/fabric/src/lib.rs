// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! Knit fabric worn round a limb, simulated (docs/FABRIC-FOLDS.md): it stretches, bends, weighs, grips the skin it is
//! drawn tight on, slides once pushed past that grip, and lies on itself where it bunches. Lengths are metres, forces
//! newtons, times seconds.

mod fracture;
pub use fracture::{Direction, Fracture, Split};
mod knit;
mod layers;
mod limb;
mod pinch;
mod solver;
mod tube;
mod weave;

pub use knit::{Knit, FISHNET, LACE, SHEER, STOCKING};
pub use limb::{Limb, Ring};
pub use solver::{Effort, LIVE};
pub use tube::{Garment, Grain, Lies, FOLDS};

#[cfg(test)]
mod tests;
