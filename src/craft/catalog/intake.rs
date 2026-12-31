//! Approximate installed engine maps. Ratings are static for conventional
//! engines and in-flight design points for ramjets and scramjets. See
//! design/hardware.md for estimates, envelopes and installation limits.
use super::Spec;
use crate::{
    craft::routing::{InletAir, PropellerOutput},
    flight::{G0, Vec3},
};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AirEngine {
    Breeze,
    Turbojet,
    LowBypass,
    LightFan,
    GearedFan,
    Turboprop,
    Wren140,
    Wren180,
    Reheat,
    Dart,
    Lance,
    Arrow,
    Meteor,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum AirInlet {
    Root,
    Dorsal,
    Cone,
    Spike,
    Ramp,
    Wedge,
}

/// A single inlet can feed only engines handling the same kind of flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AirClass {
    Turbine,
    Ramjet,
    Scramjet,
}

impl AirClass {
    pub fn label(self) -> &'static str {
        match self {
            Self::Turbine => "Turbine",
            Self::Ramjet => "Ramjet",
            Self::Scramjet => "Scramjet",
        }
    }
}

/// Zero at every boundary except a conventional engine or duct at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirEnvelope {
    pub min_mach: f64,
    pub max_mach: f64,
    pub min_atm: f64,
    pub max_atm: f64,
}

impl AirEnvelope {
    fn pressure_factor(self, atm: f64) -> f64 {
        // Continuous light-off and back-pressure shoulders.
        ((atm - self.min_atm) / self.min_atm)
            .min((self.max_atm - atm) / (0.15 * self.max_atm))
            .clamp(0., 1.)
    }
}

impl AirInlet {
    fn class(self) -> AirClass {
        match self {
            Self::Root | Self::Dorsal => AirClass::Turbine,
            Self::Cone | Self::Spike => AirClass::Ramjet,
            Self::Ramp | Self::Wedge => AirClass::Scramjet,
        }
    }

    fn envelope(self) -> AirEnvelope {
        let (min_mach, max_mach, min_atm, max_atm) = match self {
            Self::Root => (0., 3., 0.01, 1.35),
            Self::Dorsal => (0., 1.4, 0.02, 1.35),
            Self::Cone => (0.9, 4.6, 0.01, 1.25),
            Self::Spike => (1.3, 5.7, 0.005, 0.8),
            Self::Ramp => (3.5, 7.6, 0.0025, 0.35),
            Self::Wedge => (4.2, 9.2, 0.001, 0.22),
        };
        AirEnvelope {
            min_mach,
            max_mach,
            min_atm,
            max_atm,
        }
    }
}

impl AirEngine {
    fn class(self) -> Option<AirClass> {
        match self {
            Self::Turbojet | Self::LowBypass | Self::Reheat => Some(AirClass::Turbine),
            Self::Dart | Self::Lance => Some(AirClass::Ramjet),
            Self::Arrow | Self::Meteor => Some(AirClass::Scramjet),
            _ => None,
        }
    }

    fn envelope(self) -> AirEnvelope {
        let (min_atm, max_atm) = match self {
            Self::Dart => (0.012, 1.2),
            Self::Lance => (0.006, 0.7),
            Self::Arrow => (0.003, 0.32),
            Self::Meteor => (0.0015, 0.18),
            Self::Wren140 | Self::Wren180 => (0.15, 1.35),
            Self::Turboprop => (0.07, 1.35),
            Self::Reheat => (0.015, 1.35),
            _ => (0.035, 1.35),
        };
        let map = self.map();
        AirEnvelope {
            min_mach: map[0][0],
            max_mach: map[4][0],
            min_atm,
            max_atm,
        }
    }

    // Mach number, net thrust (or shaft power) and fuel flow relative to rating.
    // A final zero knot is the edge of the modeled flight envelope.
    fn map(self) -> &'static [[f64; 3]; 5] {
        match self {
            Self::Breeze => &[
                [0., 1., 1.],
                [0.22, 0.93, 1.],
                [0.65, 0.66, 1.04],
                [0.9, 0.4, 0.94],
                [1.15, 0., 0.],
            ],
            Self::Dart => &[
                [1., 0., 0.],
                [1.5, 0.60, 0.72],
                [2.5, 1., 1.],
                [3.6, 0.67, 0.87],
                [4.4, 0., 0.],
            ],
            Self::Lance => &[
                [1.6, 0., 0.],
                [2.5, 0.82, 0.86],
                [3.4, 1., 1.],
                [4.6, 0.66, 0.90],
                [5.5, 0., 0.],
            ],
            Self::Arrow => &[
                [3.8, 0., 0.],
                [4.5, 0.76, 0.82],
                [5.2, 1., 1.],
                [6.4, 0.68, 0.87],
                [7.4, 0., 0.],
            ],
            Self::Meteor => &[
                [4.8, 0., 0.],
                [5.7, 0.77, 0.82],
                [6.8, 1., 1.],
                [8., 0.63, 0.90],
                [9., 0., 0.],
            ],
            // Fictional reheated high-speed engine. Installed thrust and
            // fuel flow are relative to static takeoff ratings.
            Self::Reheat => &[
                [0., 1., 1.],
                [0.75, 0.93, 1.02],
                [1.1, 1.02, 1.13],
                [2., 1.1, 1.45],
                [2.8, 0., 0.],
            ],
            Self::Turbojet => &[
                [0., 1., 1.],
                [0.4, 0.91, 1.01],
                [0.75, 0.90, 1.07],
                [1.0, 0.70, 1.12],
                [1.35, 0., 0.],
            ],
            Self::LowBypass => &[
                [0., 1., 1.],
                [0.4, 0.82, 1.01],
                [0.8, 0.72, 1.04],
                [1., 0.46, 0.95],
                [1.25, 0., 0.],
            ],
            Self::LightFan => &[
                [0., 1., 1.],
                [0.3, 0.76, 0.99],
                [0.7, 0.53, 0.99],
                [0.88, 0.36, 0.91],
                [1.05, 0., 0.],
            ],
            // Shaft power and fuel flow follow the governor. Axial
            // force comes from the disk model below, never a thrust knot.
            Self::Wren140 | Self::Wren180 => &[
                [0., 1., 1.],
                [0.24, 1., 1.],
                [0.32, 0.86, 0.86],
                [0.4, 0.45, 0.45],
                [0.47, 0., 0.],
            ],
            Self::Turboprop => &[
                [0., 1., 1.],
                [0.35, 1., 1.],
                [0.45, 0.85, 0.85],
                [0.54, 0.4, 0.4],
                [0.62, 0., 0.],
            ],
            Self::GearedFan => &[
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
            if (m..end).contains(&mach) {
                let q = (end - mach) / (end - m);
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
        let drive = self.installed_performance(atm, Some(air), axis).0 * demand.clamp(0., 1.);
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

    pub(super) fn valid_air_installation(&self) -> bool {
        self.airbreathing == self.air_engine.is_some()
            && self.air_engine.and_then(AirEngine::class).is_some() == (self.air_draw_kg_s > 0.)
            && self.air_inlet.is_some() == (self.intake_kg_s > 0.)
    }

    /// Integral intakes have neither an external class nor external demand.
    pub fn air_class(&self) -> Option<AirClass> {
        self.air_inlet
            .map(AirInlet::class)
            .or_else(|| self.air_engine?.class())
    }

    pub fn air_envelope(&self) -> Option<AirEnvelope> {
        self.air_inlet
            .map(AirInlet::envelope)
            .or_else(|| Some(self.air_engine?.envelope()))
    }

    /// Seconds for an e-fold change in drive. Ducts without a compressor
    /// have a much faster combustor response than rotating machinery.
    pub fn air_response(&self) -> Option<(f64, f64)> {
        use AirEngine::*;
        Some(match self.air_engine? {
            Wren140 => (0.20, 0.70),
            Wren180 => (0.24, 0.78),
            Turboprop => (0.75, 1.10),
            Turbojet => (1.35, 1.80),
            LowBypass => (1.55, 2.00),
            LightFan => (0.95, 1.30),
            GearedFan => (2.10, 2.65),
            Breeze => (1.65, 2.10),
            Reheat => (1.05, 1.50),
            Dart => (0.12, 0.07),
            Lance => (0.16, 0.09),
            Arrow => (0.08, 0.05),
            Meteor => (0.10, 0.06),
        })
    }

    pub(super) fn static_air_fraction(&self, atm: f64) -> f64 {
        self.air_performance(atm, Some(InletAir::still(atm))).0
    }

    /// The nominal installation points along the central stack.
    pub(crate) fn air_performance(&self, atm: f64, air: Option<InletAir>) -> (f64, f64) {
        self.installed_performance(atm, air, Vec3::Y)
    }

    /// Relative fuel flow and specific impulse. For propellers, the first
    /// factor also scales shaft power and the disk computes actual thrust.
    pub(crate) fn installed_performance(
        &self,
        atm: f64,
        air: Option<InletAir>,
        axis: Vec3,
    ) -> (f64, f64) {
        let Some(engine) = self.air_engine else {
            return (self.intake_fraction(atm), 1.);
        };
        let Some(flow) = Flow::new(atm, air, axis, engine.envelope()) else {
            return (0., 0.);
        };
        let (output, fuel) = engine.sample(flow.mach);
        if fuel <= 0. {
            return (0., 0.);
        }
        let fraction = flow.engine_fraction(engine);
        if fraction <= 0. {
            return (0., 0.);
        }
        (fraction * fuel, output / fuel)
    }

    /// Full-command air mass actually requested, in kg/s. Do not apply a
    /// second density lapse when dividing available flow between engines.
    pub(crate) fn air_demand(&self, atm: f64, air: Option<InletAir>, axis: Vec3) -> f64 {
        let Some(engine) = self.air_engine else {
            return 0.;
        };
        let Some(flow) = Flow::new(atm, air, axis, engine.envelope()) else {
            return 0.;
        };
        // Reheat can burn extra fuel without increasing compressor flow.
        let fuel = engine.sample(flow.mach).1;
        self.air_draw_kg_s * flow.engine_fraction(engine) * fuel.min(1.)
    }

    /// Healthy inlet capacity in kg/s. A compressor can draw a stationary
    /// column of air. A ram inlet must intercept the moving stream.
    pub(crate) fn air_capture(&self, atm: f64, air: Option<InletAir>, axis: Vec3) -> f64 {
        let Some(inlet) = self.air_inlet else {
            return 0.;
        };
        let envelope = inlet.envelope();
        let Some(flow) = Flow::new(atm, air, axis, envelope) else {
            return 0.;
        };
        let (capacity, shoulder) = match inlet {
            AirInlet::Root | AirInlet::Dorsal => {
                // Installed compressor suction fades out in a strong tailwind.
                let suction = (1. + flow.axial / 35.).clamp(0., 1.);
                let fraction = if matches!(inlet, AirInlet::Root) {
                    flow.compressor(0.64).max(flow.corrected(0.20))
                } else {
                    flow.corrected(0.20)
                };
                (self.intake_kg_s * fraction * suction, 0.25)
            }
            _ => {
                let disk = std::f64::consts::PI * (0.5 * f64::from(self.width)).powi(2);
                let capacity = 0.80 * disk * flow.flux();
                let start = ((flow.mach - envelope.min_mach) / 0.5).clamp(0., 1.);
                (capacity.min(self.intake_kg_s) * start, 0.65)
            }
        };
        let end = ((envelope.max_mach - flow.mach) / shoulder).clamp(0., 1.);
        capacity * flow.pressure_factor * end
    }
}

/// Conditions at one installation. The atmospheric sampler has already
/// removed planetary rotation and excluded atmospheres without oxygen.
struct Flow {
    mach: f64,
    axial: f64,
    density: f64,
    atm: f64,
    pressure_factor: f64,
}

impl Flow {
    fn new(atm: f64, air: Option<InletAir>, axis: Vec3, limits: AirEnvelope) -> Option<Self> {
        let air = air?;
        let axial = air.velocity.dot(axis);
        if !(air.density.is_finite()
            && air.density > 0.
            && axial.is_finite()
            && atm > limits.min_atm
            && atm < limits.max_atm
            && (limits.min_mach..limits.max_mach).contains(&air.mach))
        {
            return None;
        }
        // Flight Mach sets the upper thermal limit. Compression requires
        // enough forward Mach too, even with a large cross-flow component.
        let mut pressure_factor = limits.pressure_factor(atm);
        if limits.min_mach > 0. {
            if axial <= 0. {
                return None;
            }
            let axial_mach = air.mach * (axial / air.velocity.len()).min(1.);
            if axial_mach <= limits.min_mach {
                return None;
            }
            let onset = (air.mach - limits.min_mach).min(0.4);
            pressure_factor *= ((axial_mach - limits.min_mach) / onset).min(1.);
        }
        Some(Self {
            mach: air.mach,
            axial,
            density: air.density,
            atm,
            pressure_factor,
        })
    }

    fn flux(&self) -> f64 {
        self.density * self.axial.max(0.)
    }

    fn compressor(&self, recovery: f64) -> f64 {
        let q = 0.5 * self.flux() * self.axial.max(0.);
        (self.atm + recovery * q / 101_325.).min(1.)
    }

    fn corrected(&self, recovery: f64) -> f64 {
        // For ideal air, sqrt(delta * sigma) = delta / sqrt(theta).
        let temperature = (self.density / (1.225 * self.atm)).sqrt();
        (self.compressor(recovery) * temperature).min(1.)
    }

    fn engine_fraction(&self, engine: AirEngine) -> f64 {
        use AirEngine::*;
        let available = match engine {
            // kg/(m² s) giving rated core flow. External capture is an
            // independent cap applied by the vehicle's inlet allocation.
            Dart => self.flux() / 160.,
            Lance => self.flux() / 170.,
            Arrow => self.flux() / 90.,
            Meteor => self.flux() / 75.,
            Wren140 | Wren180 => self.density / 1.225,
            Turboprop => self.corrected(0.06),
            Reheat => self.compressor(0.64),
            Turbojet | LowBypass => self.corrected(0.20),
            LightFan | GearedFan | Breeze => self.corrected(0.10),
        };
        self.pressure_factor * available.min(1.)
    }
}

#[cfg(test)]
#[path = "air_checks.rs"]
mod air_checks;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Craft, Part};

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-7, "{actual} != {expected}");
    }

    #[test]
    fn paired_ducts_reach_design_flow_but_cannot_start_a_static_ram_engine() {
        for (engine, duct, code, mach, atm, density) in [
            (Part::DartRamjet, Part::ConeInlet, 810, 2.5, 0.20, 0.30),
            (Part::LanceRamjet, Part::SpikeInlet, 811, 3.4, 0.15, 0.24),
            (Part::ArrowScramjet, Part::RampInlet, 812, 5.2, 0.07, 0.11),
            (
                Part::MeteorScramjet,
                Part::WedgeInlet,
                813,
                6.8,
                0.045,
                0.07,
            ),
        ] {
            let (s, d) = (engine.spec(), duct.spec());
            assert_eq!(Part::from_code(code), Some(engine));
            assert_eq!(Part::from_code(code + 4), Some(duct));
            assert_eq!(s.air_class(), d.air_class());
            assert!(engine.motor() && duct.radial_module());
            assert_eq!(s.thrust_at_pressure(atm), 0.);
            let air = Some(InletAir {
                mach,
                velocity: Vec3::X * (300. * mach),
                density,
            });
            assert_eq!(s.installed_performance(atm, air, Vec3::X), (1., 1.));
            close(s.air_demand(atm, air, Vec3::X), s.air_draw_kg_s);
            close(d.air_capture(atm, air, Vec3::X), d.intake_kg_s);
            assert!((d.intake_kg_s..2. * d.intake_kg_s).contains(&s.air_draw_kg_s));
            for axis in [Vec3::Y, Vec3::X * -1.] {
                assert_eq!(s.installed_performance(atm, air, axis), (0., 0.));
                assert_eq!(s.air_demand(atm, air, axis), 0.);
                assert_eq!(d.air_capture(atm, air, axis), 0.);
            }
            for unavailable in [
                None,
                Some(InletAir::still(atm)),
                Some(InletAir {
                    mach,
                    ..InletAir::still(atm)
                }),
            ] {
                assert_eq!(s.installed_performance(atm, unavailable, Vec3::X), (0., 0.));
                assert_eq!(s.air_demand(atm, unavailable, Vec3::X), 0.);
                assert_eq!(d.air_capture(atm, unavailable, Vec3::X), 0.);
            }
        }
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
