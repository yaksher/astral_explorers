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
    /// Preserve the assembly gap on full-width barrels. A profiled
    /// back plate pivots at the wall itself.
    pub fn clearance(self, width: f32) -> f32 {
        if self.slope == 0. && self.radius == width * 0.5 {
            0.01
        } else {
            0.
        }
    }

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

// Scale the authored silhouettes once for picking, contact and rendering.
// Keep the final station exactly at the bottom socket.
const fn resize<const N: usize>(
    mut rings: [[f32; 2]; N],
    scale: f32,
    height: f32,
) -> [[f32; 2]; N] {
    let end = rings[N - 1][0];
    let mut i = 0;
    while i < N {
        rings[i][0] = if rings[i][0] == end {
            height
        } else {
            rings[i][0] * (height / end)
        };
        rings[i][1] *= scale;
        i += 1;
    }
    rings
}

impl Spec {
    /// Straight bands at the two ends of a procedural stack adapter.
    pub const ADAPTER_COLLAR: f32 = 0.12;
    /// IDSS hard-capture reference circle. The flange and housing include
    /// game allowances for an outer land and a ring of guide sectors.
    pub const SEAL_RADIUS: f32 = 0.710;
    pub const PORT_NECK: f32 = 0.8;

    pub(super) fn port_shell(&self) -> Box<[[f32; 2]]> {
        let (h, r) = (self.height, self.width * 0.5);
        Box::new([
            [0., Self::SEAL_RADIUS + 0.02],
            [0.05, Self::PORT_NECK],
            [0.19, Self::PORT_NECK],
            [h - 0.08, r],
            [h, r],
        ])
    }

    pub fn adapter_radius(&self, depth: f32) -> f32 {
        let Profile::Adapter { top_width } = self.profile else {
            unreachable!("adapter radius requested on another profile")
        };
        let t = (depth - Self::ADAPTER_COLLAR) / (self.height - 2. * Self::ADAPTER_COLLAR);
        0.5 * (top_width + (self.width - top_width) * t.clamp(0., 1.))
    }

    pub const JET_SHOULDER: f32 = 0.10;

    /// Integral Atlas fin roots sit 5 cm outside the 2.5 m thrust frame.
    pub const FIN_ROOT: f64 = 1.30;
    pub const FIN_HEIGHT_SCALE: f64 = 1.50 / 2.05;
    pub const POD_HEIGHT_SCALE: f32 = 1.60 / 3.25;
    pub const BOOSTER_HEIGHT_SCALE: f32 = 5.00 / 6.86;
    pub const POD_SCALE: f32 = 1.25 / 2.65;
    pub const BOOSTER_SCALE: f32 = 1.25 / 1.42;

    /// The procedural pod mesh also draws the two top discs and base cap.
    pub const POD_TEMPLATE: [[f32; 2]; 20] = [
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
    pub const POD_SHELL: [[f32; 2]; 20] = resize(Self::POD_TEMPLATE, Self::POD_SCALE, 1.60);

    pub const BOOSTER_TEMPLATE: [[f32; 2]; 9] = [
        [0., 0.],
        [0.09, 0.113],
        [0.26, 0.215],
        [1.21, 0.68],
        [1.47, 0.71],
        [5.68, 0.71],
        [5.94, 0.58],
        [6., 0.58],
        [6.86, 0.51],
    ];
    pub const BOOSTER_SHELL: [[f32; 2]; 9] =
        resize(Self::BOOSTER_TEMPLATE, Self::BOOSTER_SCALE, 5.00);

    pub(super) fn prepare_wall(&mut self) -> Result<(), &'static str> {
        let (h, r) = (self.height, self.width * 0.5);
        if self.wall_profile.is_empty() && self.model.is_empty() {
            use Profile::*;
            self.wall_profile = match self.profile {
                Engine { .. } => {
                    let Some(prop) = self.prop_installation() else {
                        return Ok(());
                    };
                    prop.casing.into()
                }
                Pod => Self::POD_SHELL[2..19].into(),
                Adapter { top_width } => {
                    let top = top_width * 0.5;
                    Box::new([
                        [0., top],
                        [Self::ADAPTER_COLLAR, top],
                        [h - Self::ADAPTER_COLLAR, r],
                        [h, r],
                    ])
                }
                Booster => Box::new(resize(Self::BOOSTER_TEMPLATE, self.width / 1.42, h)),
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
        Wall::on_profile(depth, &self.wall_profile)
    }
}

impl Wall {
    pub(crate) fn on_profile(depth: f32, profile: &[[f32; 2]]) -> Self {
        // Valid sockets are inset at least 5 cm from both end caps.
        let i = profile.partition_point(|v| v[0] <= depth) - 1;
        let [top, r] = profile[i];
        let [bottom, end] = profile[i + 1];
        let slope = (end - r) / (bottom - top);
        Wall {
            depth,
            radius: r + (depth - top) * slope,
            slope,
        }
    }
}
