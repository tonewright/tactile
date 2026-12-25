// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! A grab of what a body draws (docs/TOUCHED-BY-POINTER.md): where the pointer's move carries the point it holds, seen
//! through the camera's rows, and the measures of a pinch. A place on screen is a share of the window, 0 to 1 from its
//! top left corner.

mod carried;

pub use carried::{along, carried, on_screen, Clip};

/// A firm pinch's press, in newtons: a fifth of an adult's fingertip pinch (Mathiowetz and others, 1985), as a light one
/// barely moves a stocking worn tight.
pub const PINCH: f32 = 10.0;

/// How far round the point pressed a pinch takes the fabric, in metres at rest: a fingertip's breadth.
pub const PINCH_REACH: f32 = 0.015;

#[cfg(test)]
mod tests;
