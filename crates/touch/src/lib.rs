// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! Project pointer motion through a camera to a point on a surface or limb.
//! Screen coordinates range from 0 to 1 from the top left of the window.

mod carried;

pub use carried::{along, carried, on_screen, Clip};

/// A firm pinch's press, in newtons: a fifth of an adult's fingertip pinch (Mathiowetz and others, 1985), as a light one
/// barely moves a stocking worn tight.
pub const PINCH: f32 = 10.0;

/// How far round the point pressed a pinch takes the fabric, in metres at rest: a fingertip's breadth.
pub const PINCH_REACH: f32 = 0.015;

#[cfg(test)]
mod tests;
