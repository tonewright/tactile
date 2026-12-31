// SPDX-License-Identifier: GPL-3.0-or-later

use super::profile::{Profile, HEIGHT_M, MIN_RADIUS};
use super::{WearError, P};
use crate::{Limb, Ring};

const BANDS: usize = 24;
const SIDES: usize = 16;

/// A candidate Z-up garment in metres. Use measured support rings when available.
/// The borrowed points keep the bounds and the fitted rest shape together.
pub struct Upright<'a> {
    points: &'a [P],
    top: usize,
    height: f32,
}

impl<'a> Upright<'a> {
    /// Screen for finite points, 50–1500 mm height and neither horizontal span greater than the height.
    /// This inexpensive test alone does not establish that the surface is a tube.
    pub fn measure(points: &'a [P]) -> Option<Self> {
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        let mut top = 0;
        for (i, p) in points.iter().enumerate() {
            if !p.iter().all(|v| v.is_finite()) {
                return None;
            }
            if p[2] > high[2] {
                top = i;
            }
            for k in 0..3 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
        let height = high[2] - low[2];
        (HEIGHT_M.contains(&height) && height >= (high[0] - low[0]).max(high[1] - low[1])).then_some(Self {
            points,
            top,
            height,
        })
    }

    /// The first highest vertex in the original order, suitable for an initial grip.
    pub fn top(&self) -> usize {
        self.top
    }

    /// Estimate support from one garment with no body mesh. Reject invalid indices, open sheets and
    /// insufficient closed sections using the same bounded triangle cuts as [super::WearFit].
    pub fn limb(&self, faces: &[[u32; 3]]) -> Result<Limb, WearError> {
        Profile::new(self.points, faces)?;
        let worn = faces.iter().map(|t| t.map(|i| self.points[i as usize]));
        Limb::new(self.rings(), worn).ok_or(WearError::NotTube)
    }

    fn rings(&self) -> Vec<Ring> {
        let mut rings = Vec::with_capacity(BANDS + 1);
        let top = self.points[self.top][2];
        let pitch = self.height / BANDS as f32;
        for row in 0..=BANDS {
            let z = top - self.height * (row as f32 / BANDS as f32);
            let mut min = [f32::INFINITY; 2];
            let mut max = [f32::NEG_INFINITY; 2];
            for p in self.points.iter().filter(|p| (p[2] - z).abs() <= pitch) {
                for k in 0..2 {
                    min[k] = min[k].min(p[k]);
                    max[k] = max[k].max(p[k]);
                }
            }
            let radius = (max[0] - min[0]).min(max[1] - min[1]) * 0.5;
            if !radius.is_finite() || radius < MIN_RADIUS {
                continue;
            }
            rings.push(Ring {
                centre: [(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5, z],
                across: [[1., 0., 0.], [0., -1., 0.]],
                reach: vec![radius; SIDES],
            });
        }
        rings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{tube, AROUND};

    #[test]
    fn estimated_rings_run_down_the_axis_from_the_first_highest_vertex() {
        let (points, faces) = tube(AROUND);
        let shape = Upright::measure(&points).unwrap();
        assert_eq!(shape.top(), 0);
        let rings = shape.rings();
        assert_eq!(rings.len(), 25);
        for (i, ring) in rings.iter().enumerate() {
            assert!((ring.centre[2] + i as f32 * 0.01).abs() < 1e-6);
            assert!(ring.centre[..2].iter().all(|v| v.abs() < 1e-6));
            assert!(ring.reach.iter().all(|r| (r - 0.05).abs() < 1e-6));
        }
        assert!((shape.limb(&faces).unwrap().long() - 0.24).abs() < 1e-6);
    }

    #[test]
    fn bounds_alone_cannot_qualify_an_open_surface() {
        let (mut points, faces) = tube(AROUND / 2);
        let shape = Upright::measure(&points).unwrap();
        assert_eq!(shape.limb(&faces).unwrap_err(), WearError::NotTube);
        assert_eq!(shape.limb(&[[0, 1, u32::MAX]]).unwrap_err(), WearError::Geometry);
        points[0][0] = f32::NAN;
        assert!(Upright::measure(&points).is_none());
        assert!(Upright::measure(&[]).is_none());
        assert!(Upright::measure(&[[0.; 3], [0., 0., 0.049]]).is_none());
        assert!(Upright::measure(&[[0.; 3], [0.2, 0., 0.1]]).is_none());
    }
}
