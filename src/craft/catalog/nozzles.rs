//! Neutral geometry shared by the hull, editor and installed engine mesh.
use super::{Profile, Spec};
use serde::Deserialize;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Nozzles {
    pub count: u8,
    /// Steer the outer ring together with a stationary centre chamber.
    #[serde(default)]
    pub fixed_center: bool,
    /// Metres from the stack axis to each outboard chamber.
    pub offset: f32,
    /// Diameter of one nozzle at the exit plane.
    pub diameter: f32,
    /// Axial depth of the fixed engine frame in metres.
    pub shoulder: f32,
}

impl Nozzles {
    fn centered(self) -> bool {
        matches!(self.count, 1 | 5 | 9)
    }

    /// Fraction of thrust that can turn under a common gimbal command.
    pub fn movable_fraction(self) -> f64 {
        if self.fixed_center {
            1. - 1. / f64::from(self.count)
        } else {
            1.
        }
    }

    pub fn centers(self) -> impl ExactSizeIterator<Item = [f32; 2]> {
        let outer = self.count - u8::from(self.centered());
        (0..self.count).map(move |i| {
            if i == outer {
                [0., 0.]
            } else {
                let (x, z) = (f32::from(i) * TAU / f32::from(outer)).sin_cos();
                [x * self.offset, z * self.offset]
            }
        })
    }

    /// Nearest bearing separation among the bells that steer together.
    pub(in crate::craft) fn moving_spacing(self) -> Option<f64> {
        if self.count < 2 {
            return None;
        }
        let outer = self.count - u8::from(self.centered());
        let radius = f64::from(self.offset);
        let chord = 2. * radius * (std::f64::consts::PI / f64::from(outer)).sin();
        Some(if self.centered() && !self.fixed_center {
            radius.min(chord)
        } else {
            chord
        })
    }

    /// Maximum neutral exit radius before crossing the skirt, an adjacent
    /// nozzle, or the central engine. Outboard bells share one steering input.
    pub fn clearance(self, width: f32) -> f32 {
        let mut r = width * 0.5 - self.offset;
        if self.count > 1 {
            let outer = self.count - u8::from(self.centered());
            r = r.min(self.offset * (PI / f32::from(outer)).sin());
            if self.centered() {
                r = r.min(0.5 * self.offset);
            }
        }
        r
    }

    pub(super) fn valid(self, spec: &Spec) -> bool {
        matches!(spec.profile, Profile::Engine { cluster } if cluster == (self.count > 1))
            && !spec.airbreathing
            && spec.model.is_empty()
            && matches!(self.count, 1 | 2 | 3 | 5 | 9)
            && (!self.fixed_center || (self.centered() && self.count > 1))
            && self.offset.is_finite()
            && self.offset >= 0.
            && (self.count != 1 || self.offset == 0.)
            && (0.025..spec.height).contains(&self.shoulder)
            && (0.02..=2. * self.clearance(spec.width)).contains(&self.diameter)
    }
}

impl Spec {
    pub fn nozzles(&self) -> Nozzles {
        self.nozzles.unwrap_or({
            if matches!(self.profile, Profile::Engine { cluster: true }) {
                Nozzles {
                    fixed_center: false,
                    count: 3,
                    offset: 0.585,
                    diameter: 0.70,
                    shoulder: 0.375,
                }
            } else {
                Nozzles {
                    fixed_center: false,
                    count: 1,
                    offset: 0.,
                    diameter: 0.74,
                    shoulder: 0.25,
                }
            }
        })
    }
}
