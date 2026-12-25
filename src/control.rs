//! Pilot and program demands live in vehicle axes. A physical engine
//! supplies at most one bounded column regardless of how it is commanded.
use crate::flight::Vec3;
#[path = "allocator.rs"]
mod allocator;
pub mod authority;
pub mod program;
pub use allocator::{Allocation, Mixer};

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Priority {
    /// First preserve the requested moment, then the translation.
    #[default]
    Attitude,
    Translation,
}

/// Force in N, moment in N m about the current mass center.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Wrench {
    pub force: Vec3,
    pub torque: Vec3,
}
impl Wrench {
    fn components(self, priority: Priority) -> [f64; 6] {
        let (a, b) = match priority {
            Priority::Attitude => (self.torque, self.force),
            Priority::Translation => (self.force, self.torque),
        };
        [a.x, a.y, a.z, b.x, b.y, b.z]
    }
    fn difference(self, other: Self) -> Self {
        Self {
            force: self.force - other.force,
            torque: self.torque - other.torque,
        }
    }
    pub fn at(arm: Vec3, force: Vec3) -> Self {
        Self {
            force,
            torque: arm.cross(force),
        }
    }
    fn add(&mut self, column: Self, scale: f64) {
        self.force = self.force + column.force * scale;
        self.torque = self.torque + column.torque * scale;
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Jet {
    column: Wrench,
    limit: f64,
    cost: f64,
}

impl Jet {
    /// The arm, in metres, runs from the live mass center to the nozzle.
    /// Supply units are kg/s and kg/(N s) for a propellant circuit.
    pub fn new(arm: Vec3, axis: Vec3, limit: f64, cost: f64) -> Self {
        assert!(arm.dot(arm).is_finite() && (axis.dot(axis) - 1.).abs() < 1e-5);
        assert!(limit.is_finite() && limit >= 0. && cost.is_finite() && cost > 0.);
        Self {
            column: Wrench::at(arm, axis),
            limit,
            cost,
        }
    }
}
