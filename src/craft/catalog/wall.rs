//! Surface of revolution in part space. Depth runs down from the top socket.
//! The editor intersects these same strips before snapping the attachment.
use super::{Profile, Spec};

#[derive(Clone, Copy)]
pub(crate) struct Wall {
    pub depth: f32,
    pub radius: f32,
    pub slope: f32,
}

impl Wall {
    pub fn point(self, s: f32, c: f32) -> [f32; 3] {
        [self.radius * s, -self.depth, self.radius * c]
    }

    /// Tangent across the wall, tangent up the wall, outward normal.
    pub fn axes(self, s: f32, c: f32) -> [[f32; 3]; 3] {
        let q = self.slope.hypot(1.).recip();
        let up = self.slope * q;
        [[c, 0., -s], [-up * s, q, -up * c], [q * s, up, q * c]]
    }
}

impl Spec {
    /// The procedural pod mesh also draws the two top discs and base cap.
    pub const POD_SHELL: [[f32; 2]; 20] = [
        [0., 0.],
        [0., 0.27],
        [0., 0.38],
        [0.09, 0.38],
        [0.11, 0.34],
        [0.27, 0.34],
        [0.31, 0.45],
        [0.54, 0.49],
        [0.77, 0.575],
        [1.31, 0.78],
        [1.35, 0.81],
        [2.01, 1.06],
        [2.05, 1.065],
        [2.66, 1.295],
        [2.79, 1.325],
        [2.89, 1.325],
        [3.06, 1.325],
        [3.16, 1.325],
        [3.25, 1.25],
        [3.25, 0.],
    ];

    pub(super) fn prepare_wall(&mut self) -> Result<(), &'static str> {
        let (h, r) = (self.height, self.width * 0.5);
        if self.wall_profile.is_empty() && self.model.is_empty() {
            use Profile::*;
            self.wall_profile = match self.profile {
                Pod => Self::POD_SHELL[2..19].into(),
                Adapter { top_width } => {
                    let top = top_width * 0.5;
                    Box::new([[0., top], [0.11, top], [h - 0.13, r], [h, r]])
                }
                Booster => Box::new([
                    [0., 0.],
                    [0.09, 0.113],
                    [0.26, 0.215],
                    [1.21, 0.68],
                    [1.47, r],
                    [5.68, r],
                    [5.94, 0.58],
                    [6., 0.58],
                    [h, 0.51],
                ]),
                Module { radial: false } if self.chute_area > 0. => Box::new([
                    [0., 0.35 * r],
                    [0.22 * h, 0.78 * r],
                    [0.5 * h, 0.94 * r],
                    [0.78 * h, r],
                    [h, r],
                ]),
                _ => return Ok(()),
            };
        }
        let p = &self.wall_profile;
        if !p.is_empty()
            && (p.len() < 2
                || p[0][0] != 0.
                || p[p.len() - 1][0] != h
                || !p
                    .iter()
                    .all(|&[_, radius]| (0.0..=r + 1e-5).contains(&radius))
                || !p.windows(2).all(|pair| {
                    pair[0][0] < pair[1][0]
                        && ((pair[1][1] - pair[0][1]) / (pair[1][0] - pair[0][0])).is_finite()
                }))
        {
            return Err(
                "wall_profile needs increasing depths from zero to height and radii within width/2",
            );
        }
        Ok(())
    }

    pub(crate) fn wall_at(&self, offset: i16) -> Wall {
        let depth = self.height * 0.5 + f32::from(offset) * 0.01;
        if self.wall_profile.is_empty() {
            return Wall {
                depth,
                radius: self.width * 0.5,
                slope: 0.,
            };
        }
        // Valid sockets are inset at least 5 cm from both end caps.
        let i = self.wall_profile.partition_point(|v| v[0] <= depth) - 1;
        let [top, r] = self.wall_profile[i];
        let [bottom, end] = self.wall_profile[i + 1];
        let slope = (end - r) / (bottom - top);
        Wall {
            depth,
            radius: r + (depth - top) * slope,
            slope,
        }
    }
}
