//! Shared dimensions for the editor, spun mesh, contact rim and thrust.
use super::Part;
use crate::flight::G0;
use std::{f64::consts::PI, ops::RangeInclusive};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Propellant {
    Kerosene,
    Methane,
    Hydrogen,
}

impl Propellant {
    pub fn name(self) -> &'static str {
        match self {
            Self::Kerosene => "Kerosene",
            Self::Methane => "Methane",
            Self::Hydrogen => "Hydrogen",
        }
    }

    /// Nominal kilograms of liquid oxygen per kilogram of fuel.
    pub fn oxidizer_ratio(self) -> f64 {
        match self {
            Self::Kerosene => 2.27,
            Self::Methane => 3.4,
            Self::Hydrogen => 5.5,
        }
    }

    pub fn mixture(self) -> [f64; 2] {
        let fuel = (1. + self.oxidizer_ratio()).recip();
        [fuel, 1. - fuel]
    }

    // Effective hot-gas properties for oxygen-fed engines. Gameplay presets
    // without a chemical equilibrium solver or changes to tank plumbing.
    fn gas(self) -> (f64, f64, f64) {
        // Heat capacity ratio, specific gas constant (J/kg/K), kelvin.
        match self {
            Self::Kerosene => (1.22, 370., 3500.),
            Self::Methane => (1.21, 425., 3540.),
            Self::Hydrogen => (1.20, 640., 3500.),
        }
    }
}

/// Radii are percentages of the available rim radius, length is a
/// percentage of the stock span below the thrust frame. Only the exit moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EngineDesign {
    pub propellant: Propellant,
    pub pressure_bar: u16,
    pub throat: u8,
    pub exit: u8,
    pub length: u8,
    /// 0 is a straight cone, 100 turns the lip nearly parallel to the axis.
    pub contour: u8,
}

impl EngineDesign {
    pub const PRESSURE: RangeInclusive<u16> = 30..=250;
    pub const THROAT: RangeInclusive<u8> = 5..=32;
    pub const EXIT: RangeInclusive<u8> = 40..=100;
    pub const LENGTH: RangeInclusive<u8> = 35..=85;
    pub const CONTOUR: RangeInclusive<u8> = 0..=100;

    /// Catalogue references include fixed imported engines. The importer
    /// represents radial liquid engines and integral tanks as boosters.
    pub fn can_compare(part: Part) -> bool {
        let spec = part.spec();
        (part.motor() || part.booster())
            && !spec.fuel_only_motor()
            && spec.ion_kw == 0.
            && !spec.solid
    }

    pub fn supports(part: Part) -> bool {
        part.motor() && Self::can_compare(part) && part.spec().model.is_empty()
    }

    // Fraction of the installed length below the bearing occupied by the
    // divergent section. Vacuum extensions leave less room for the powerhead.
    fn stock_length_percent(part: Part) -> u8 {
        match part {
            Part::F1 | Part::J2 | Part::J2Engine => 82,
            Part::FiveF1 => 80,
            Part::Rutherford | Part::NineRutherford => 57,
            Part::Merlin | Part::NineMerlin => 60,
            Part::MerlinVac | Part::RutherfordVac => 79,
            Part::RS25 => 72,
            Part::RL10 | Part::TwinRL10 => 74,
            Part::LMDE | Part::AJ10 => 85,
            Part::LMAPS => 68,
            _ => 78,
        }
    }

    pub fn for_part(part: Part) -> Option<Self> {
        let spec = part.spec();
        if !Self::supports(part) {
            return None;
        }
        // Starting dimensions on the installed Saturn mounts.
        // All performance and mass estimates still come from the solver.
        let (propellant, pressure_bar, throat, exit) = match part {
            Part::F1 => (Propellant::Kerosene, 68, 26, 100),
            Part::FiveF1 => (Propellant::Kerosene, 70, 28, 100),
            Part::FiveJ2 | Part::J2 => (Propellant::Hydrogen, 56, 13, 70),
            Part::J2Engine => (Propellant::Hydrogen, 56, 18, 99),
            Part::RS25 => (Propellant::Hydrogen, 207, 0, 0),
            Part::RL10 | Part::TwinRL10 => (Propellant::Hydrogen, 60, 0, 0),
            Part::Merlin | Part::NineMerlin | Part::MerlinVac => (Propellant::Kerosene, 108, 0, 0),
            Part::Main => (Propellant::Kerosene, 100, 0, 0),
            // Approximate the pressure-fed engines within the available
            // pressure range. The bench only offers oxygen-fed mixtures.
            Part::LMDE | Part::LMDPS | Part::LMAPS | Part::AJ10 => (Propellant::Kerosene, 30, 0, 0),
            _ => (Propellant::Kerosene, 60, 0, 0),
        };
        let mut design = Self {
            propellant,
            pressure_bar,
            throat,
            exit,
            length: Self::stock_length_percent(part),
            contour: 75,
        };
        if throat > 0 {
            return Some(design);
        }
        let diameter = f64::from(spec.nozzles().diameter);
        design.exit = ((50. * diameter / design.max_radius(part)).round() as u8)
            .clamp(*Self::EXIT.start(), *Self::EXIT.end());
        // Start near the installed vacuum thrust with a typical
        // thrust coefficient of 1.8.
        let area = spec.thrust / (1.8 * design.pressure_pa() * design.bells(part) as f64);
        let percent = 100. * (area / PI).sqrt() / design.max_radius(part);
        design.throat = (percent.round() as u8).clamp(*Self::THROAT.start(), *Self::THROAT.end());
        Some(design)
    }

    pub fn valid(self, part: Part) -> bool {
        Self::supports(part)
            && Self::PRESSURE.contains(&self.pressure_bar)
            && Self::THROAT.contains(&self.throat)
            && Self::EXIT.contains(&self.exit)
            && Self::LENGTH.contains(&self.length)
            && Self::CONTOUR.contains(&self.contour)
    }

    pub fn bells(self, part: Part) -> usize {
        part.spec().nozzles().count.into()
    }

    pub fn cluster_offset(self, part: Part) -> f64 {
        f64::from(part.spec().nozzles().offset)
    }

    fn max_radius(self, part: Part) -> f64 {
        let spec = part.spec();
        let n = spec.nozzles();
        // A big thrust adapter does not make an upper stage's chamber bigger.
        f64::from((0.96 * n.clearance(spec.width)).min(n.diameter * 0.72))
    }

    /// Fixed contraction ratio, independent of the divergent section.
    pub fn chamber_radius(self, part: Part) -> f64 {
        1.8 * self.radius_at(part, 0.)
    }

    pub fn exit_radius(self, part: Part) -> f64 {
        self.max_radius(part) * f64::from(self.exit) / 100.
    }

    fn span(part: Part) -> f64 {
        let spec = part.spec();
        f64::from(spec.height) - f64::from(spec.nozzles().shoulder)
    }

    /// Distance from the gimbal bearing to the throat, in metres.
    pub fn chamber_length(part: Part) -> f64 {
        Self::span(part) * f64::from(100 - Self::stock_length_percent(part)) / 100.
    }

    pub fn length(self, part: Part) -> f64 {
        Self::span(part) * f64::from(self.length) / 100.
    }

    /// Depth of the exit plane from the top stack socket.
    pub fn height(self, part: Part) -> f32 {
        (f64::from(part.spec().nozzles().shoulder) + Self::chamber_length(part) + self.length(part))
            as f32
    }

    /// Conservative gap in metres between nominal bell envelopes over
    /// the entire steering cone. A negative value means possible contact.
    /// Covers the chamber and divergent section, excluding plumbing.
    pub fn bell_margin(self, part: Part, limit: u8) -> Option<f64> {
        let spec = part.spec();
        let n = spec.nozzles();
        let spacing = n.moving_spacing()?;
        let angle = spec.limited_gimbal_degrees(limit.min(100)).to_radians();
        let radius = self.exit_radius(part).max(self.chamber_radius(part));
        // The moving bells stay parallel. Project their pivot separation
        // perpendicular to the common axis at maximum deflection.
        let mut gap = spacing * angle.cos() - 2. * radius;
        if n.fixed_center {
            // The worst azimuth points directly at the centre. The support
            // of the tilted cylinder can peak *inside* its angular range.
            let span = f64::from(self.height(part)) - f64::from(n.shoulder);
            let (sin, cos) = angle.min(span.atan2(radius)).sin_cos();
            let reach = span * sin + radius * cos;
            gap = gap.min(f64::from(n.offset) - radius - reach);
        }
        Some(gap)
    }

    pub fn radius_at(self, part: Part, t: f64) -> f64 {
        let r = self.max_radius(part) / 100.;
        let u = flare(t, self.curvature());
        r * (f64::from(self.throat) + u * (f64::from(self.exit) - f64::from(self.throat)))
    }

    pub fn expansion(self) -> f64 {
        (f64::from(self.exit) / f64::from(self.throat)).powi(2)
    }

    fn curvature(self) -> f64 {
        0.009 * f64::from(self.contour)
    }

    fn pressure_pa(self) -> f64 {
        f64::from(self.pressure_bar) * 100_000.
    }
}

const ATM: f64 = 101_325.;
const POINTS: usize = 32;

/// Full valve, all bells together. Thrust in N, specific impulse in s.
#[derive(Clone, Copy, Debug)]
pub struct Rating {
    pub thrust: f64,
    pub isp: f64,
}

/// Attached flow is linear in ambient pressure. Beyond separation sample a
/// small table concentrated near the knee. No gas solve in a flight tick.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct EngineCurve {
    pub flow: f64,
    pub(super) mixture: [f64; 2],
    pub exit_atm: f64,
    vacuum: f64,
    back_pressure: f64,
    chamber_atm: f64,
    separated: [f64; POINTS],
}

impl EngineCurve {
    pub fn at_pressure(&self, atm: f64) -> Rating {
        let start = self.exit_atm / 0.4;
        let thrust = if atm <= start {
            self.vacuum - atm.max(0.) * self.back_pressure
        } else if atm >= self.chamber_atm {
            0.
        } else {
            let last = (POINTS - 1) as f64;
            let x2 = (atm - start) / (self.chamber_atm - start) * last * last;
            let i = (x2.sqrt() as usize).min(POINTS - 2);
            let t = (x2 - (i * i) as f64) / (2 * i + 1) as f64;
            self.separated[i] * (1. - t) + self.separated[i + 1] * t
        };
        let thrust = thrust.max(0.);
        Rating {
            thrust,
            isp: thrust / (self.flow * G0),
        }
    }
}

impl EngineDesign {
    fn nozzle(self, part: Part) -> Nozzle {
        Nozzle {
            propellant: self.propellant,
            pressure: self.pressure_pa(),
            throat: self.radius_at(part, 0.),
            exit: self.exit_radius(part),
            length: self.length(part),
            curvature: self.curvature(),
            bells: self.bells(part) as f64,
        }
    }

    /// Whole engine, including all bells and their feed hardware, in kg.
    pub fn dry_mass(self, part: Part) -> f64 {
        self.nozzle(part).dry_mass()
    }

    pub fn curve(self, part: Part) -> EngineCurve {
        assert!(self.valid(part));
        self.nozzle(part).curve()
    }
}

/// Physical inputs after resolving the mount size. Radii and length in m,
/// chamber pressure in Pa. Reference cases can bypass the slider increments.
#[derive(Clone, Copy)]
struct Nozzle {
    propellant: Propellant,
    pressure: f64,
    throat: f64,
    exit: f64,
    length: f64,
    curvature: f64,
    bells: f64,
}

fn flare(t: f64, curvature: f64) -> f64 {
    t + curvature * t * (1. - t)
}

impl Nozzle {
    // Integrate the spun skin 2π r ds along the same contour as the
    // displayed bell. Four-point Gauss-Legendre quadrature on [0, 1].
    fn surface_area(self) -> f64 {
        let dr = self.exit - self.throat;
        let integrand = |t: f64| {
            let r = self.throat + dr * flare(t, self.curvature);
            let slope = dr * (1. + self.curvature * (1. - 2. * t));
            r * (self.length * self.length + slope * slope).sqrt()
        };
        let pair = |t| integrand(t) + integrand(1. - t);
        PI * (0.347854845137454 * pair(0.069431844202974)
            + 0.652145154862546 * pair(0.330009478207572))
    }

    fn dry_mass(self) -> f64 {
        // Empirical allowances for cooling jacket, chamber, pumps and
        // fittings. Calibration and limitations in design/engine-model.md.
        let jacket = self.surface_area() * (6. + 10. * self.exit);
        let load_kn = self.pressure * PI * self.throat.powi(2) * 0.001;
        let feed = match self.propellant {
            Propellant::Kerosene => 1.,
            Propellant::Methane => 1.15,
            Propellant::Hydrogen => 1.4,
        };
        self.bells * (8. + jacket + 1.7 * feed * load_kn)
    }

    /// Choked mass flow and isentropic expansion following NASA Glenn's
    /// Rocket Thrust Equation. Solve only the supersonic branch of A/A*.
    fn curve(self) -> EngineCurve {
        let (gamma, gas, temp) = self.propellant.gas();
        let power = (gamma + 1.) / (2. * (gamma - 1.));
        let area =
            |mach: f64| ((2. + (gamma - 1.) * mach * mach) / (gamma + 1.)).powf(power) / mach;
        let expansion = (self.exit / self.throat).powi(2);
        let (mut lo, mut hi) = (1., 12.);
        for _ in 0..36 {
            let m = 0.5 * (lo + hi);
            if area(m) < expansion {
                lo = m;
            } else {
                hi = m;
            }
        }
        let mach = 0.5 * (lo + hi);
        let pc = self.pressure;
        let throat = PI * self.throat * self.throat * self.bells;
        let flow = throat * pc * (gamma / (gas * temp)).sqrt() * (2. / (gamma + 1.)).powf(power);
        let exit = (1. + 0.5 * (gamma - 1.) * mach * mach).powf(-gamma / (gamma - 1.));
        // Approximate the jet as a cone tangent to the last attached
        // station. For u = t + c t(1-t), (du/dt)^2 = (1+c)^2 - 4cu.
        // A separated jet never receives the final turn at the lip.
        let force = |m: f64, ratio: f64, ambient: f64, expansion: f64| {
            let dr = self.exit - self.throat;
            let u = ((self.throat * expansion.sqrt() - self.throat) / dr).clamp(0., 1.);
            let slope_sq = (dr / self.length).powi(2)
                * ((1. + self.curvature).powi(2) - 4. * self.curvature * u);
            let divergence = 0.5 * (1. + (1. + slope_sq).sqrt().recip());
            // mdot * Ve = gamma * Pe * Me^2 * Ae. The velocity allowance
            // and divergence affect momentum only, never pressure thrust.
            pc * throat * expansion * (ratio * (1. + 0.965 * divergence * gamma * m * m) - ambient)
        };
        let vacuum = force(mach, exit, 0., expansion);
        let start = exit / 0.4;
        let separated = std::array::from_fn(|i| {
            // Approximate separation by clipping the expanding jet where
            // local pressure falls below 40% of ambient. Fade the unchoked
            // regime to zero as ambient approaches chamber pressure.
            let p = start + (1. - start) * (i as f64 / (POINTS - 1) as f64).powi(2);
            let a = p.min(0.5_f64.max(start));
            let q = 0.4 * a;
            let m = (2. * (q.powf((1. - gamma) / gamma) - 1.) / (gamma - 1.)).sqrt();
            force(m, q, a, area(m)) * (1. - p) / (1. - a)
        });
        EngineCurve {
            flow,
            mixture: self.propellant.mixture(),
            vacuum,
            exit_atm: exit * pc / ATM,
            back_pressure: throat * expansion * ATM,
            chamber_atm: pc / ATM,
            separated,
        }
    }
}

#[cfg(test)]
mod reference;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_engine_sweep_reaches_the_fixed_f1_bell_before_full_throw() {
        let part = Part::FiveF1;
        let design = EngineDesign::for_part(part).unwrap();
        // The inner tip of the +Z bell turns toward the fixed centre.
        // Use the actual pivot spacing and rotate the tip about its pivot.
        let [_, z] = part.spec().nozzles().centers().next().unwrap();
        let radius = design.exit_radius(part);
        let span = EngineDesign::chamber_length(part) + design.length(part);
        for percent in 0..=100 {
            let tilt = (8.5 * f64::from(percent) / 100.).to_radians();
            let tip = f64::from(z) - span * tilt.sin() - radius * tilt.cos();
            let gap = design.bell_margin(part, percent).unwrap();
            assert!((gap - (tip - radius)).abs() < 1e-6);
            assert_eq!(gap >= 0., percent <= 18);
        }
        let shortened = EngineDesign {
            length: 35,
            ..design
        };
        assert!(shortened.bell_margin(part, 19).unwrap() > 0.);
        let narrower = EngineDesign { exit: 70, ..design };
        assert!(narrower.bell_margin(part, 100).unwrap() > 0.);
    }

    #[test]
    fn custom_engine_parallel_bells_share_the_turn_and_include_the_chamber() {
        assert_eq!(
            EngineDesign::for_part(Part::F1)
                .unwrap()
                .bell_margin(Part::F1, 100),
            None
        );
        for part in [
            Part::Main,
            Part::NineMerlin,
            Part::NineRutherford,
            Part::TwinRL10,
        ] {
            let d = EngineDesign {
                throat: 32,
                exit: 40,
                ..EngineDesign::for_part(part).unwrap()
            };
            assert!(d.chamber_radius(part) > d.exit_radius(part));
            let spec = part.spec();
            let n = spec.nozzles();
            assert!(!n.fixed_center);
            let mut pitch = f64::INFINITY;
            for (i, [x, z]) in n.centers().enumerate() {
                for [a, b] in n.centers().take(i) {
                    pitch = pitch.min(f64::from(x - a).hypot(f64::from(z - b)));
                }
            }
            let expected =
                pitch * spec.gimbal_degrees.to_radians().cos() - 2. * d.chamber_radius(part);
            assert!((d.bell_margin(part, 100).unwrap() - expected).abs() < 1e-6);
        }
    }

    #[test]
    fn custom_engine_length_sets_installed_height_and_shroud() {
        use crate::craft::Craft;
        for &part in crate::craft::parts()
            .iter()
            .filter(|&&p| EngineDesign::supports(p))
        {
            let nominal = EngineDesign::for_part(part).unwrap();
            assert_eq!(nominal.height(part), part.spec().height);
            let mut craft = Craft::empty();
            craft.insert(part, 0).unwrap();
            craft.insert(Part::Split, 1).unwrap();
            for length in [35, 85] {
                let d = EngineDesign { length, ..nominal };
                let mut config = craft.config(0).unwrap();
                config.engine = Some(d);
                craft.set_config(0, config).unwrap();
                let report = craft.check();
                let [motor, ring] = report.instances() else {
                    panic!("expected a shrouded engine")
                };
                assert!(!motor.exposed);
                assert_eq!(motor.height(), ring.depth);
                assert_eq!(motor.height(), motor.hardware().height);
                let throat = f64::from(motor.height()) - d.length(part);
                let fixed =
                    f64::from(part.spec().nozzles().shoulder) + EngineDesign::chamber_length(part);
                assert!((throat - fixed).abs() < 1e-6);
                assert_eq!(d.curve(part).flow, nominal.curve(part).flow);
                assert_eq!(d.curve(part).exit_atm, nominal.curve(part).exit_atm);
                assert_eq!(Craft::decode(&craft.encode()).unwrap(), craft);
            }
        }
    }

    #[test]
    fn custom_engine_area_and_separated_flow_follow_the_wall() {
        let mut n = EngineDesign::for_part(Part::MerlinVac)
            .unwrap()
            .nozzle(Part::MerlinVac);
        n.curvature = 0.;
        let expected = PI * (n.exit + n.throat) * n.length.hypot(n.exit - n.throat);
        assert!((n.surface_area() - expected).abs() < 1e-10);
        n.curvature = 0.9;
        let r = |t| n.throat + (n.exit - n.throat) * flare(t, n.curvature);
        let steps = 4096;
        let area: f64 = (0..steps)
            .map(|i| {
                let a = r(i as f64 / steps as f64);
                let b = r((i + 1) as f64 / steps as f64);
                PI * (a + b) * (n.length / steps as f64).hypot(b - a)
            })
            .sum();
        assert!((n.surface_area() / area - 1.).abs() < 1e-5);
        let curve = n.curve();
        let knee = curve.exit_atm / 0.4;
        let at_knee = curve.at_pressure(knee).thrust;
        assert!((curve.at_pressure(knee + 1e-9).thrust / at_knee - 1.).abs() < 1e-7);
        // At the same separation radius, a truncated copy of this
        // parabola has the same tangent and therefore the same thrust.
        let t = 0.5;
        let truncated = Nozzle {
            exit: r(t),
            length: n.length * t,
            curvature: n.curvature * t * t / flare(t, n.curvature),
            ..n
        }
        .curve();
        let atm = truncated.exit_atm / 0.4;
        assert!(
            (curve.at_pressure(atm).thrust / truncated.at_pressure(atm).thrust - 1.).abs() < 0.01
        );
    }

    #[test]
    fn custom_engine_extremes_and_propellant_tradeoffs() {
        for part in [
            Part::Engine,
            Part::Main,
            Part::LMDE,
            Part::J2,
            Part::J2Engine,
            Part::FiveF1,
            Part::FiveJ2,
            Part::Rutherford,
            Part::NineRutherford,
            Part::RutherfordVac,
            Part::Merlin,
            Part::NineMerlin,
            Part::MerlinVac,
            Part::F1,
            Part::RS25,
            Part::RL10,
            Part::TwinRL10,
            Part::LMAPS,
            Part::LMDPS,
            Part::AJ10,
        ] {
            let mut d = EngineDesign::for_part(part).unwrap();
            let mut last_isp = 0.;
            for fuel in [
                Propellant::Kerosene,
                Propellant::Methane,
                Propellant::Hydrogen,
            ] {
                d.propellant = fuel;
                let curve = d.curve(part);
                let vacuum = curve.at_pressure(0.);
                assert!(vacuum.isp > last_isp);
                last_isp = vacuum.isp;
                assert!((240.0..500.).contains(&vacuum.isp));
                assert!(
                    (0.6..1.5).contains(&(vacuum.thrust / part.spec().thrust)),
                    "{part:?} {d:?} {vacuum:?}"
                );
                for (throat, exit, length, contour) in
                    [(5, 100, 35, 0), (5, 100, 35, 100), (32, 40, 85, 100)]
                {
                    let design = EngineDesign {
                        throat,
                        exit,
                        length,
                        contour,
                        ..d
                    };
                    let curve = design.curve(part);
                    let mut last = f64::INFINITY;
                    for j in 0..=1000 {
                        let ambient = 0.001 * j as f64 * curve.chamber_atm;
                        let r = curve.at_pressure(ambient);
                        assert!(r.thrust.is_finite() && r.thrust >= 0. && r.thrust <= last);
                        assert!((r.isp * G0 * curve.flow - r.thrust).abs() < 1e-6);
                        last = r.thrust;
                    }
                    assert_eq!(curve.at_pressure(300.).thrust, 0.);
                }
            }
        }
    }

    #[test]
    fn custom_engine_choked_flow_and_pressure_thrust() {
        let part = Part::Engine;
        let mut d = EngineDesign::for_part(part).unwrap();
        let curve = d.curve(part);
        // Check mass flux independently at M=1 from sonic speed and density.
        let (gamma, gas, temp) = d.propellant.gas();
        let t = 2. * temp / (gamma + 1.);
        let p = d.pressure_pa() * (t / temp).powf(gamma / (gamma - 1.));
        let expected =
            p / (gas * t) * (gamma * gas * t).sqrt() * PI * d.radius_at(part, 0.).powi(2);
        assert!((curve.flow - expected).abs() < 1e-8);
        let loss = curve.at_pressure(0.).thrust - curve.at_pressure(curve.exit_atm).thrust;
        assert!((loss - PI * d.exit_radius(part).powi(2) * curve.exit_atm * ATM).abs() < 1e-7);
        d.pressure_bar *= 2;
        let doubled = d.curve(part);
        assert_eq!(doubled.flow, 2. * curve.flow);
        assert_eq!(
            doubled.at_pressure(0.).thrust,
            2. * curve.at_pressure(0.).thrust
        );
        d.contour = 0;
        let cone = d.curve(part);
        assert!(cone.at_pressure(0.).isp < doubled.at_pressure(0.).isp);
        d.length = 35;
        assert!(d.curve(part).at_pressure(0.).isp < cone.at_pressure(0.).isp);
        d.throat *= 2;
        assert_eq!(d.curve(part).flow, 4. * doubled.flow);
    }
}
