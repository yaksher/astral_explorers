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
pub enum AirEngine {
    Turbojet,
    LowBypass,
    LightFan,
    GearedFan,
    Turboprop,
    Wren140,
    Wren180,
    Reheat,
}

impl AirEngine {
    // Mach number, net thrust and fuel flow relative to takeoff.
    // A final zero knot is the edge of the modeled flight envelope.
    fn map(self) -> [[f64; 3]; 5] {
        match self {
            // Fictional reheated high-speed engine. Installed thrust and
            // fuel flow are relative to static takeoff ratings.
            Self::Reheat => [
                [0., 1., 1.],
                [0.75, 0.93, 1.02],
                [1.1, 1.02, 1.13],
                [2., 1.1, 1.45],
                [2.8, 0., 0.],
            ],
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
            Self::Turboprop | Self::Wren140 | Self::Wren180 => [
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

/// Dimensions in metres from the local +Y nose toward the tail. Both
/// orientations produce +Y thrust. The rotor is part of the dry mass.
#[derive(Clone, Copy, Debug)]
pub struct PropInstallation {
    /// Tractor installations require a clear nose and attach at the rear.
    pub tractor: bool,
    pub piston: bool,
    /// Diameter of the circular attachment.
    pub mount: f32,
    /// Disk centre depth and axial half-thickness.
    pub depth: f32,
    pub half: f32,
    /// Sealed housing, as [depth, radius]. Blades displace no water.
    pub casing: &'static [[f32; 2]],
    pub rotor_kg: f64,
    pub shaft_kw: f64,
    pub diameter_m: f64,
    pub rpm: f64,
    pub blades: u8,
}

const CARAVAN: PropInstallation = PropInstallation {
    tractor: false,
    piston: false,
    mount: Spec::PROP_MOUNT,
    depth: Spec::PROP_DEPTH,
    half: Spec::PROP_HALF,
    casing: &Spec::PROP_CASING,
    rotor_kg: 65.,
    shaft_kw: 647.,
    diameter_m: 2.5908,
    rpm: Spec::PROP_RPM,
    blades: 4,
};

const WREN_140: PropInstallation = PropInstallation {
    tractor: true,
    piston: true,
    mount: 1.30,
    depth: 0.24,
    half: 0.055,
    casing: &[
        [0., 0.025],
        [0.08, 0.108],
        [0.18, 0.15],
        [0.30, 0.15],
        [0.34, 0.345],
        [0.47, 0.495],
        [0.76, 0.58],
        [1.06, 0.65],
        [1.20, 0.65],
    ],
    rotor_kg: 18.,
    shaft_kw: 140.,
    diameter_m: 1.90,
    rpm: 2400.,
    blades: 2,
};

const WREN_180: PropInstallation = PropInstallation {
    rotor_kg: 24.,
    shaft_kw: 180.,
    diameter_m: 2.,
    blades: 3,
    ..WREN_140
};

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

    pub fn prop_installation(&self) -> Option<&'static PropInstallation> {
        match self.air_engine? {
            AirEngine::Turboprop => Some(&CARAVAN),
            AirEngine::Wren140 => Some(&WREN_140),
            AirEngine::Wren180 => Some(&WREN_180),
            _ => None,
        }
    }

    pub fn shaft_power_kw(&self) -> f64 {
        self.prop_installation().map_or(0., |prop| prop.shaft_kw)
    }

    pub fn propeller_diameter_m(&self) -> f64 {
        self.prop_installation().map_or(0., |prop| prop.diameter_m)
    }

    /// Hold fuel per unit shaft work constant. At rest, the propeller
    /// still draws air through the disk.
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
        let (thrust, fuel) = self.air_engine.map_or((1., 1.), |t| t.sample(air.mach));
        if fuel == 0. || atm <= 0. {
            return (0., 0.);
        }
        // The Spear's forward-facing inlet recovers part of the
        // axial dynamic pressure. Cap the engine at its rated mass flow.
        let flow = if matches!(self.air_engine, Some(AirEngine::Reheat)) {
            let q = 0.5 * air.density * air.velocity.y.max(0.).powi(2);
            (atm + 0.64 * q / 101_325.).min(1.)
        } else {
            self.intake_fraction(atm)
        };
        (flow * fuel, thrust / fuel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Craft, Part};

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-7, "{actual} != {expected}");
    }

    #[test]
    fn wren_catalogue_separates_the_rotor_from_the_socket_and_preserves_the_pusher() {
        let cabin = Part::WrenCabin.spec();
        assert_eq!((cabin.code, cabin.crew), (803, 2));
        assert!(Part::WrenCabin.command() && !cabin.cabin);
        assert_eq!((cabin.width, cabin.height, cabin.dry), (1.30, 2.40, 210.));
        assert!(cabin.flush_rim(true) && cabin.flush_rim(false));
        assert!(cabin.prop_installation().is_none());
        for (part, code, power, blades, diameter, flow) in [
            (Part::WrenProp, 802, 140., 2, 1.9, 0.011),
            (Part::WrenProp180, 804, 180., 3, 2., 0.014),
            (Part::CaravanTurboprop, 766, 647., 4, 2.5908, 0.1192284),
        ] {
            let s = part.spec();
            assert_eq!(Part::from_code(code), Some(part));
            let prop = s.prop_installation().unwrap();
            assert_eq!(
                (s.shaft_power_kw(), prop.blades, s.propeller_diameter_m()),
                (power, blades, diameter)
            );
            assert_eq!(s.wall_profile.as_ref(), prop.casing);
            assert!(prop.half < prop.depth && prop.depth + prop.half < s.height);
            assert!(s.airbreathing && s.air_draw_kg_s == 0.);
            if part == Part::CaravanTurboprop {
                assert!(!prop.tractor && !prop.piston);
                assert_eq!((prop.mount, prop.rpm, prop.rotor_kg), (0.9, 1900., 65.));
            } else {
                assert!(prop.tractor && prop.piston);
                assert_eq!((prop.mount, prop.rpm), (cabin.width, 2400.));
                assert_eq!(prop.casing.last(), Some(&[s.height, cabin.width * 0.5]));
            }
            let out = s.propeller(1., Some(InletAir::still(1.)), Vec3::Y, 1.);
            assert!((out.thrust - s.thrust).abs() < 0.01);
            close(out.shaft_kw, power);
            close(out.fuel_kg_s, flow);
        }
    }

    #[test]
    fn spear_uses_paired_intakes_and_liquid_fuel_through_supersonic_flight() {
        for intakes in [0, 1, 2] {
            let mut craft = Craft::empty();
            for part in [Part::SwiftCockpit, Part::SparFuselage, Part::Spear] {
                craft.insert(part, craft.stack_len()).unwrap();
            }
            if intakes > 0 {
                craft.attach(Part::RootInlet, 1, 90, 0, intakes).unwrap();
            }
            let mut r = craft.check().at_pressure(1.).routing;
            let supply = f64::from(intakes) * 0.5;
            close(r.pulse(0, 1.).thrust, 160_000. * supply);
            for (mach, thrust, fuel) in [(1.1, 1.02, 1.13), (2., 1.1, 1.45), (2.8, 0., 0.)] {
                r.inlet_air = Some(InletAir {
                    mach,
                    velocity: Vec3::Y * (340. * mach),
                    ..InletAir::still(1.)
                });
                let burn = r.pulse(0, 1.);
                close(burn.thrust, 160_000. * thrust * supply);
                close(burn.flow, 160_000. / (3600. * G0) * fuel * supply);
                let before = r.amounts(0, 1).unwrap();
                r.consume(&burn, 1.);
                let after = r.amounts(0, 1).unwrap();
                close(before[0] - after[0], burn.flow);
                assert_eq!(before[1..], after[1..]);
            }
            r.inlet_air = None;
            close(r.pulse(0, 1.).thrust, 0.);
            close(r.pulse(0, 1.).flow, 0.);
        }
    }

    #[test]
    fn spear_recovers_only_forward_ram_pressure_up_to_rated_flow() {
        let engine = Part::Spear.spec();
        let flow = |velocity| {
            engine
                .air_performance(
                    0.2,
                    Some(InletAir {
                        mach: 2.,
                        velocity,
                        density: 0.3,
                    }),
                )
                .0
        };
        let forward = Vec3::Y * 600.;
        close(flow(forward), 1.45 * (0.2 + 0.64 * 54_000. / 101_325.));
        close(flow(forward * -1.), 1.45 * 0.2);
        close(flow(Vec3::X * 600.), 1.45 * 0.2);
        close(flow(Vec3::Y * 1000.), 1.45);
    }
}
