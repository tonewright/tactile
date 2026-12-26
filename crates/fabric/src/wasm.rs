// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

//! WebAssembly SIMD backend for the fabric kernel. Contour's fallback
//! arrays compile to scalar code here, even with SIMD enabled. Preserve
//! the original lane order, comparisons and left-to-right reduction.
use core::arch::wasm32::*;

#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub(crate) struct Four(v128);

macro_rules! op {
    ($trait:ident, $name:ident, $instruction:ident) => {
        impl core::ops::$trait for Four {
            type Output = Self;
            #[inline(always)]
            fn $name(self, b: Self) -> Self {
                Self($instruction(self.0, b.0))
            }
        }
    };
}

op!(Add, add, f32x4_add);
op!(Sub, sub, f32x4_sub);
op!(Mul, mul, f32x4_mul);
op!(Div, div, f32x4_div);

impl Four {
    pub(crate) const ZERO: Self = Self(f32x4(0., 0., 0., 0.));

    #[inline(always)]
    pub(crate) fn of([a, b, c, d]: [f32; 4]) -> Self {
        Self(f32x4(a, b, c, d))
    }

    #[inline(always)]
    pub(crate) fn all(x: f32) -> Self {
        Self(f32x4_splat(x))
    }

    #[inline(always)]
    pub(crate) fn sqrt(self) -> Self {
        Self(f32x4_sqrt(self.0))
    }

    #[inline(always)]
    pub(crate) fn max(self, b: Self) -> Self {
        // pmax keeps the first argument on a tie or unordered comparison.
        Self(f32x4_pmax(b.0, self.0))
    }

    #[inline(always)]
    pub(crate) fn below(self, b: Self) -> u32 {
        i32x4_bitmask(f32x4_le(self.0, b.0)) as u32
    }

    #[inline(always)]
    pub(crate) fn sum(self) -> f32 {
        f32x4_extract_lane::<0>(self.0)
            + f32x4_extract_lane::<1>(self.0)
            + f32x4_extract_lane::<2>(self.0)
            + f32x4_extract_lane::<3>(self.0)
    }
}
