//! Approximate installed airbreathing engine maps. Static thrust and
//! fuel flow are in the manifest. Off-design performance is estimated.
use super::Spec;
use crate::{
    craft::routing::{InletAir, PropellerOutput},
    flight::{G0, Vec3},
};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Turbine {
    Turbojet,
    LowBypass,
    LightFan,
    GearedFan,
    Turboprop,
}

impl Turbine {
    // Mach number, net thrust and fuel flow relative to takeoff.
    // A final zero knot is the edge of the modeled flight envelope.
    fn map(self) -> [[f64; 3]; 5] {
        match self {
            Self::Turbojet => [
                [0., 1., 1.],
                [0.4, 0.91, 1.01],
                [0.75, 0.90, 1.07],
                [1.0, 0.70, 1.12],
                [1.35, 0., 0.],
            ],
            Self::LowBypass => [
                [0., 1., 1.],
                [0.4, 0.82, 1.01],
                [0.8, 0.72, 1.04],
                [1., 0.46, 0.95],
                [1.25, 0., 0.],
            ],
            Self::LightFan => [
                [0., 1., 1.],
                [0.3, 0.76, 0.99],
                [0.7, 0.53, 0.99],
                [0.88, 0.36, 0.91],
                [1.05, 0., 0.],
            ],
            // Shaft power and fuel flow follow the governor. Axial
            // force comes from the disk model below, never a thrust knot.
            Self::Turboprop => [
                [0., 1., 1.],
                [0.35, 1., 1.],
                [0.45, 0.85, 0.85],
                [0.54, 0.4, 0.4],
                [0.62, 0., 0.],
            ],
            Self::GearedFan => [
                [0., 1., 1.],
                [0.3, 0.76, 0.985],
                [0.78, 0.48, 0.994],
                [0.9, 0.34, 0.93],
                [1.08, 0., 0.],
            ],
        }
    }

    fn sample(self, mach: f64) -> (f64, f64) {
        for pair in self.map().windows(2) {
            let [[m, thrust, fuel], [end, t1, f1]] = [pair[0], pair[1]];
            if mach < end {
                let q = ((end - mach) / (end - m)).min(1.);
                return (q * thrust + (1. - q) * t1, q * fuel + (1. - q) * f1);
            }
        }
        (0., 0.)
    }
}

impl Spec {
    /// Estimated aft-facing engine installation in the game stack.
    /// The swept blades have their own contact volume, separate from
    /// the sealed casing, and add no displaced water.
    pub const PROP_MOUNT: f32 = 0.9;
    pub const PROP_DEPTH: f32 = 1.72;
    pub const PROP_HALF: f32 = 0.075;
    pub const PROP_CASING: [[f32; 2]; 9] = [
        [0., Self::PROP_MOUNT * 0.5],
        [0.16, Self::PROP_MOUNT * 0.5],
        [0.29, 0.417],
        [1.18, 0.398],
        [1.49, 0.335],
        [1.61, 0.204],
        [1.81, 0.204],
        [1.95, 0.135],
        [2.05, 0.025],
    ];
    pub const PROP_RPM: f64 = 1900.;
    pub fn shaft_power_kw(&self) -> f64 {
        if matches!(self.turbine, Some(Turbine::Turboprop)) {
            647.
        } else {
            0.
        }
    }

    pub fn propeller_diameter_m(&self) -> f64 {
        if self.shaft_power_kw() > 0. {
            2.5908
        } else {
            0.
        }
    }

    /// Estimated installed PT6A-140. Hold fuel per unit shaft work
    /// constant. At rest, the propeller still draws air through the disk.
    pub(crate) fn propeller(
        &self,
        atm: f64,
        air: Option<InletAir>,
        axis: Vec3,
        demand: f64,
    ) -> PropellerOutput {
        let Some(air) = air else {
            return PropellerOutput::default();
        };
        let drive = self.air_performance(atm, Some(air)).0 * demand;
        if drive <= 0. || air.density <= 0. {
            return PropellerOutput::default();
        }
        let shaft_kw = self.shaft_power_kw() * drive;
        let speed = air.velocity.dot(axis).max(0.);
        let area = std::f64::consts::PI * (self.propeller_diameter_m() * 0.5).powi(2);
        let disk_power = 1000. * shaft_kw * (0.66 + 0.19 * (speed / 85.).min(1.));
        // Solve 2 rho A vi (V + vi)^2 = P_disk for induced velocity.
        // The static upper bound is on the convex side of this cubic.
        let k = disk_power / (2. * air.density * area);
        let mut induced = k.cbrt();
        for _ in 0..7 {
            let through = speed + induced;
            induced -= (induced * through * through - k) / (through * (speed + 3. * induced));
        }
        let thrust = disk_power / (speed + induced);
        PropellerOutput {
            shaft_kw,
            thrust,
            fuel_kg_s: self.thrust * drive / (self.isp * G0),
            efficiency: thrust * speed / (1000. * shaft_kw),
        }
    }

    /// Relative fuel flow and specific impulse. None means no oxygen.
    /// Inlet area sharing happens separately on each connected circuit.
    pub(crate) fn air_performance(&self, atm: f64, air: Option<InletAir>) -> (f64, f64) {
        if !self.airbreathing {
            return (self.intake_fraction(atm), 1.);
        }
        let Some(air) = air else { return (0., 0.) };
        let (thrust, fuel) = self.turbine.map_or((1., 1.), |t| t.sample(air.mach));
        if fuel == 0. || atm <= 0. {
            return (0., 0.);
        }
        (self.intake_fraction(atm) * fuel, thrust / fuel)
    }
}
