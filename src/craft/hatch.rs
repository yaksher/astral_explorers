use super::{Instance, Part, Spec};
use crate::flight::PartCrush;

/// The hatch in part coordinates, shared by EVA and the exterior mesh.
#[derive(Clone, Copy, Debug)]
pub struct HatchMount {
    pub threshold: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub out: [f32; 3],
    pub panel: HatchPanel,
}

#[derive(Clone, Copy, Debug)]
pub struct HatchPanel {
    pub width: f32,
    pub height: f32,
    /// Radial change at the top and additional bow at mid-height.
    taper: f32,
    bow: f32,
}

impl HatchPanel {
    pub fn depth(self, height: f32) -> f32 {
        let t = (height / self.height).clamp(0., 1.);
        t * self.taper + 4. * t * (1. - t) * self.bow
    }
}

impl HatchMount {
    fn forward(depth: f32, radius: f32, width: f32, height: f32, taper: f32) -> Self {
        Self {
            threshold: [0., -depth, radius],
            right: [1., 0., 0.],
            up: [0., 1., 0.],
            out: [0., 0., 1.],
            panel: HatchPanel {
                width,
                height,
                taper,
                bow: 0.,
            },
        }
    }

    fn port(depth: f32, radius: f32, width: f32, height: f32) -> Self {
        // Aircraft use local +Y for the nose and +Z for the dorsal side.
        let height = height.min(1.7 * radius);
        let bottom = -0.5 * height;
        let sill = (radius * radius - bottom * bottom).sqrt();
        Self {
            threshold: [-sill, -depth, bottom],
            right: [0., -1., 0.],
            up: [0., 0., 1.],
            out: [-1., 0., 0.],
            panel: HatchPanel {
                width,
                height,
                taper: 0.,
                bow: radius - sill,
            },
        }
    }

    pub fn deformed_threshold(self, fold: PartCrush) -> [f32; 3] {
        let [x, z] = fold.inset;
        let inset = [x, 0., z];
        let radial = fold.radial();
        std::array::from_fn(|i| self.threshold[i] + inset[i] - self.out[i] * radial)
    }

    pub fn sill_radius(self) -> f32 {
        self.threshold
            .iter()
            .zip(self.out)
            .map(|(a, b)| a * b)
            .sum()
    }
}

impl Instance {
    pub fn boarding_hatch(self) -> Option<HatchMount> {
        if !self.part.crewed_command() {
            return None;
        }
        let radius = self.width() * 0.5;
        let height = self.height();
        Some(match self.part {
            // Aster and Friendship use the lower edges of their glazed openings.
            Part::Capsule => HatchMount::forward(
                2.70 * Spec::POD_HEIGHT_SCALE,
                1.32 * Spec::POD_SCALE,
                0.69,
                0.64,
                -0.245,
            ),
            Part::FriendshipCommand => HatchMount::forward(1.707, 0.908, 0.82, 1.02, -0.354),
            Part::ColumbiaCommand => HatchMount::forward(2.285, 1.91, 0.85, 0.96, -0.58),
            // The lower lip of the forward hatch meets the existing porch.
            Part::EagleCommand => HatchMount::forward(3.395, 1.53, 0.93, 0.88, 0.),
            Part::SwiftCockpit | Part::DoveFrontCabin => HatchMount::port(2.08, radius, 0.80, 0.94),
            Part::AtrFrontCabin => HatchMount::port(2.78, radius, 0.92, 1.10),
            Part::WrenCabin => HatchMount::port(1.10, radius, 0.94, 0.94),
            _ => HatchMount::forward(
                0.84 * height,
                radius,
                (0.9 * radius).min(0.92),
                (0.64 * height).min(1.12),
                0.,
            ),
        })
    }
}
