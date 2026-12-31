//! Installation, interpolation, envelope and energy checks for stock air hardware.
use super::*;
use crate::craft::{Craft, Part, PartCategory, parts};

const ENGINES: [Part; 13] = [
    Part::Turbofan,
    Part::Ghost,
    Part::JT8D,
    Part::HF120,
    Part::PW1524G,
    Part::Spear,
    Part::WrenProp,
    Part::WrenProp180,
    Part::CaravanTurboprop,
    Part::DartRamjet,
    Part::LanceRamjet,
    Part::ArrowScramjet,
    Part::MeteorScramjet,
];
const INLETS: [Part; 6] = [
    Part::RootInlet,
    Part::SDuct,
    Part::ConeInlet,
    Part::SpikeInlet,
    Part::RampInlet,
    Part::WedgeInlet,
];

fn air(mach: f64, density: f64, sound: f64) -> InletAir {
    InletAir {
        mach,
        density,
        velocity: Vec3::Y * (sound * mach),
    }
}

#[test]
fn high_speed_stacks_round_trip_and_have_no_static_twr() {
    for (engine, duct) in ENGINES[9..].iter().copied().zip(&INLETS[2..]) {
        assert!(parts().contains(&engine) && parts().contains(duct));
        assert_eq!(engine.category(), PartCategory::Engines);
        assert_eq!(duct.category(), PartCategory::Aerodynamics);
        assert!(engine.stageable() && !duct.stageable());
        let mut craft = Craft::empty();
        for part in [Part::SwiftCockpit, Part::SparFuselage, engine] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        craft.attach(*duct, 1, 90, 0, 2).unwrap();
        let restored = Craft::decode(&craft.encode()).unwrap();
        assert_eq!(restored, craft);
        let report = restored.check().at_pressure(1.);
        assert_eq!(report.twr(), 0.);
        assert_eq!(report.instances().len(), 5);
        assert_eq!(report.instances()[2].part, engine);
        assert!(report.instances()[2].exposed);
        assert!(report.instances()[3..].iter().all(|v| v.part == *duct));
        let pulse = report.routing.pulse(0, 1.);
        assert_eq!((pulse.thrust, pulse.flow), (0., 0.));
    }
}

#[test]
fn sweep_installed_thrust_shaft_power_fuel_and_air() {
    // Synthetic pressure, temperature and velocity combinations spanning
    // cold cruise, sea level, both cutoffs and a deliberately dense column.
    for part in ENGINES {
        let s = part.spec();
        let limits = s.air_envelope().unwrap();
        let (rise, fall) = s.air_response().unwrap();
        assert!((0.04..3.).contains(&rise) && (0.04..3.).contains(&fall));
        let mut lit = false;
        for atm in [
            0., 0.001, 0.004, 0.01, 0.02, 0.05, 0.10, 0.2, 0.4, 0.7, 1., 1.4,
        ] {
            for (density, sound) in [(1.225 * atm, 340.), (1.625 * atm, 295.)] {
                for i in 0..=190 {
                    let mach = f64::from(i) * 0.05;
                    let sample = Some(air(mach, density, sound));
                    let (fuel, isp) = s.installed_performance(atm, sample, Vec3::Y);
                    let demand = s.air_demand(atm, sample, Vec3::Y);
                    let operating = atm > limits.min_atm
                        && atm < limits.max_atm
                        && mach < limits.max_mach
                        && (limits.min_mach == 0. || mach > limits.min_mach);
                    assert_eq!(fuel > 0., operating, "{} at M{mach}, {atm} atm", s.name);
                    assert!((0. ..=1.45).contains(&fuel) && (0. ..=1.10).contains(&(fuel * isp)));
                    assert!((0. ..=s.air_draw_kg_s).contains(&demand));
                    assert_eq!(demand > 0., operating && s.air_class().is_some());
                    let kg_s = fuel * s.thrust / (G0 * s.isp);
                    let useful_w = if let Some(prop) = s.prop_installation() {
                        let disk = s.propeller(atm, sample, Vec3::Y, 1.);
                        assert!((disk.shaft_kw - prop.shaft_kw * fuel).abs() < 1e-10);
                        assert!((disk.fuel_kg_s - kg_s).abs() < 1e-10);
                        assert!(disk.thrust * mach * sound <= 1000. * disk.shaft_kw);
                        1000. * disk.shaft_kw
                    } else {
                        s.thrust * fuel * isp * mach * sound
                    };
                    // A generous game ceiling of 43 MJ per kilogram of LF.
                    assert!(useful_w >= 0. && useful_w <= kg_s * 43e6);
                    lit |= operating;
                }
            }
        }
        assert!(lit);
    }
}

#[test]
fn interpolation_and_flameout_are_continuous_in_mach_and_pressure() {
    for part in ENGINES.into_iter().chain(INLETS) {
        let s = part.spec();
        let env = s.air_envelope().unwrap();
        let sample = |mach, atm| {
            let a = Some(air(mach, 1.5 * atm, 300.));
            if s.airbreathing {
                let (fuel, isp) = s.installed_performance(atm, a, Vec3::Y);
                [fuel, fuel * isp, s.air_demand(atm, a, Vec3::Y)]
            } else {
                [0., 0., s.air_capture(atm, a, Vec3::Y)]
            }
        };
        let continuous = |a: [f64; 3], b: [f64; 3]| {
            for (v, w) in a.into_iter().zip(b) {
                assert!((v - w).abs() < 1e-5, "{} jumps from {v} to {w}", s.name);
            }
        };
        let middle = 0.5 * (env.max_mach + env.min_mach);
        let atm = 0.5 * env.max_atm;
        assert!(sample(middle, atm).into_iter().any(|v| v > 0.));
        for m in [env.min_mach, env.max_mach] {
            if m > 0. {
                assert_eq!(sample(m, atm), [0.; 3]);
                continuous(sample(m - 1e-9, atm), sample(m + 1e-9, atm));
            }
        }
        if let Some(engine) = s.air_engine {
            for &[m, _, _] in &engine.map()[1..4] {
                continuous(sample(m - 1e-9, atm), sample(m + 1e-9, atm));
            }
        }
        for p in [env.min_atm, env.max_atm] {
            assert_eq!(sample(middle, p), [0.; 3]);
            continuous(
                sample(middle, p * (1. - 1e-9)),
                sample(middle, p * (1. + 1e-9)),
            );
        }
        for bad in [
            air(middle, 0., 300.),
            air(middle, -1., 300.),
            air(middle, f64::NAN, 300.),
            air(f64::NAN, 1., 300.),
            air(middle, 1., f64::INFINITY),
        ] {
            assert_eq!(s.air_demand(atm, Some(bad), Vec3::Y), 0.);
            assert_eq!(s.air_capture(atm, Some(bad), Vec3::Y), 0.);
            if s.airbreathing {
                assert_eq!(s.installed_performance(atm, Some(bad), Vec3::Y), (0., 0.));
            }
        }
    }
}

#[test]
fn thin_flow_and_crosswind_limit_even_an_oversized_inlet() {
    let (motor, duct) = (Part::DartRamjet.spec(), Part::SpikeInlet.spec());
    // At M2.5 the core reaches its rating at 160 kg/(m² s), so
    // 0.08 kg/m³ * 750 m/s supplies 3/8 of rated flow.
    for (sound, fraction) in [(300., 0.375), (320., 0.4)] {
        let a = Some(air(2.5, 0.08, sound));
        let (flow, isp) = motor.installed_performance(0.05, a, Vec3::Y);
        assert!((flow - fraction).abs() < 1e-12 && isp == 1.);
        assert!((motor.air_demand(0.05, a, Vec3::Y) - fraction * 120.).abs() < 1e-12);
        let expected = 0.08 * 2.5 * sound * 0.8 * std::f64::consts::PI * 0.55_f64.powi(2);
        assert!((duct.air_capture(0.05, a, Vec3::Y) - expected).abs() < 1e-5);
        let yawed = Vec3::Y.rotated(Vec3::Z, 75_f64.to_radians());
        assert_eq!(motor.installed_performance(0.05, a, yawed), (0., 0.));
        assert_eq!(duct.air_capture(0.05, a, yawed), 0.);
    }
}

#[test]
fn piston_charge_and_corrected_turbine_flow_respond_to_temperature() {
    // At equal static pressure, a piston takes the mass in a swept
    // volume. A turbine uses corrected mass flow proportional to p/sqrt(T).
    let cold = Some(air(0., 1.225 * 0.6, 300.));
    let warm = Some(InletAir::still(0.4));
    for part in ENGINES[..9].iter().copied().filter(|&p| p != Part::Spear) {
        let s = part.spec();
        let factor = |a| s.installed_performance(0.4, a, Vec3::Y).0;
        let expected = if s.prop_installation().is_some_and(|p| p.piston) {
            1.5
        } else {
            1.5_f64.sqrt()
        };
        assert!((factor(cold) / factor(warm) - expected).abs() < 1e-12);
    }
}
