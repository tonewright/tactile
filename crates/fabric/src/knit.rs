// SPDX-FileCopyrightText: 2026 stringwright
// SPDX-License-Identifier: GPL-3.0-or-later

/// A knitted fabric by what a textile bench measures of it, and how tight it is worn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knit {
    /// Kilograms a square metre.
    pub weight: f32,
    /// Metres, as it lofts where it lies in folds.
    pub thick: f32,
    /// Newtons a metre of width at a whole stretch, round the limb and along it, and how much stiffer it grows, as a
    /// cube of its stretch.
    pub round: f32,
    pub along: f32,
    pub stiffens: f32,
    /// Newtons a metre, against shearing.
    pub shear: f32,
    /// Newton metres.
    pub bend: f32,
    /// How far it is stretched as it is worn, as a share of its length off the limb.
    pub worn_round: f32,
    pub worn_along: f32,
    /// Friction on skin, at rest and sliding, and of one layer on another.
    pub grip: f32,
    pub slip: f32,
    pub layer: f32,
}

impl Knit {
    pub(crate) fn valid(self) -> bool {
        self.weight > 0.
            && self.thick > 0.
            && [
                self.weight,
                self.thick,
                self.round,
                self.along,
                self.stiffens,
                self.shear,
                self.bend,
                self.worn_round,
                self.worn_along,
                self.grip,
                self.slip,
                self.layer,
            ]
            .iter()
            .all(|&x| x.is_finite() && x >= 0.)
    }
}

/// A stocking's knit: nylon and elastane, opaque.
pub const STOCKING: Knit = Knit {
    weight: 0.1,
    thick: 0.0016,
    round: 110.0,
    along: 80.0,
    stiffens: 250.0,
    shear: 25.0,
    bend: 6e-5,
    worn_round: 0.35,
    worn_along: 0.08,
    grip: 0.5,
    slip: 0.4,
    layer: 0.5,
};

/// Effective embroidered knit. These presets are comparative starting values,
/// not measurements of a particular product. The lace resists bending and shear.
pub const LACE: Knit = Knit {
    weight: 0.092,
    thick: 0.00135,
    round: 118.,
    along: 93.,
    stiffens: 285.,
    shear: 31.,
    bend: 7.8e-5,
    worn_round: 0.30,
    worn_along: 0.065,
    grip: 0.54,
    slip: 0.39,
    layer: 0.53,
};

/// Lightweight sheer hosiery with a more compliant bend and a smoother finish.
pub const SHEER: Knit = Knit {
    weight: 0.052,
    thick: 0.00085,
    round: 89.,
    along: 68.,
    stiffens: 245.,
    shear: 18.,
    bend: 2.6e-5,
    worn_round: 0.31,
    worn_along: 0.07,
    grip: 0.43,
    slip: 0.32,
    layer: 0.36,
};

/// A homogenized net. Low initial shear resistance represents opening the
/// diamonds. Yarn tension then grows rapidly. Individual holes are optical.
pub const FISHNET: Knit = Knit {
    weight: 0.067,
    thick: 0.00125,
    round: 58.,
    along: 46.,
    stiffens: 390.,
    shear: 6.,
    bend: 3.1e-5,
    worn_round: 0.24,
    worn_along: 0.055,
    grip: 0.58,
    slip: 0.41,
    layer: 0.61,
};
