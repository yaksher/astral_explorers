//! Published operating points and assumptions in design/engine-model.md.
//! Reference outputs are never inputs to the performance or mass model.
use super::{EngineDesign, Nozzle, Part, Propellant::*};

const PSI: f64 = 6894.757293;
const INCH: f64 = 0.0254;
const LB: f64 = 0.45359237;
const LBF: f64 = 4.448221615;

fn check(label: &str, actual: f64, target: f64, tolerance: f64) {
    let error = actual / target - 1.;
    println!(
        "{label:<20} {actual:10.3} vs {target:10.3} ({:+.2}%)",
        error * 100.
    );
    assert!(error.abs() <= tolerance, "{label}: {actual} vs {target}");
}

#[test]
fn custom_engine_published_operating_points() {
    let f1 = Nozzle {
        propellant: Kerosene,
        pressure: 982. * PSI,
        throat: 143.5 * INCH / 8.,
        exit: 143.5 * INCH / 2.,
        length: 4.,
        curvature: 0.675,
        bells: 1.,
    };
    let j2 = Nozzle {
        propellant: Hydrogen,
        pressure: 780. * PSI,
        throat: 14.7 * INCH / 2.,
        exit: 14.7 * INCH * 27.5_f64.sqrt() / 2.,
        length: 2.4,
        ..f1
    };
    let rl10 = Nozzle {
        pressure: 610. * PSI,
        throat: 46. * INCH / (2. * 84_f64.sqrt()),
        exit: 46. * INCH / 2.,
        length: 1.68,
        ..j2
    };
    for (name, n, mass, lbf, isp, mixture) in [
        ("F-1", f1, 18616., 1743200., 304.1, 2.27),
        ("J-2", j2, 3492., 230000., 425., 5.5),
        ("RL10A-4-2", rl10, 370., 22300., 451., 5.5),
    ] {
        println!("{name}");
        let vacuum = n.curve().at_pressure(0.);
        check("dry kg", n.dry_mass(), mass * LB, 0.15);
        check("vacuum kN", vacuum.thrust / 1000., lbf * LBF / 1000., 0.08);
        check("vacuum Isp s", vacuum.isp, isp, 0.05);
        let [fuel, oxygen] = n.propellant.mixture();
        check("O/F", oxygen / fuel, mixture, 1e-12);
    }
    let sea = f1.curve().at_pressure(1.);
    check(
        "F-1 sea level kN",
        sea.thrust / 1000.,
        1522000. * LBF / 1000.,
        0.08,
    );
    check("F-1 sea level Isp s", sea.isp, 265.4, 0.05);

    // The DLR demonstrator specifies chamber flows, bore and contraction.
    // Exit and length do not enter the choked mass-flow calculation.
    let methane = Nozzle {
        propellant: Methane,
        pressure: 60e5,
        throat: 0.040 / 2.3_f64.sqrt(),
        exit: 0.08,
        length: 0.16,
        ..f1
    };
    let [fuel, oxygen] = Methane.mixture();
    let flow = methane.curve().flow;
    check("LUMEN fuel kg/s", fuel * flow, 1.749, 0.12);
    check("LUMEN LOX kg/s", oxygen * flow, 5.946, 0.12);
    check("LUMEN O/F", oxygen / fuel, 3.4, 1e-12);
}

#[test]
fn custom_engine_saturn_editor_defaults_per_bell() {
    for part in [
        Part::F1,
        Part::FiveF1,
        Part::FiveJ2,
        Part::J2,
        Part::J2Engine,
    ] {
        println!("{part:?}");
        let (mass, lbf, isp) = if matches!(part, Part::F1 | Part::FiveF1) {
            (18616., 1743200., 304.1)
        } else {
            (3492., 230000., 425.)
        };
        let d = EngineDesign::for_part(part).unwrap();
        let n = d.bells(part) as f64;
        let r = d.curve(part).at_pressure(0.);
        check("dry kg", d.dry_mass(part) / n, mass * LB, 0.12);
        check("vacuum kN", r.thrust / (1000. * n), lbf * LBF / 1000., 0.1);
        check("vacuum Isp s", r.isp, isp, 0.05);
    }
}

#[test]
fn custom_engine_dry_mass_tracks_all_five_controls() {
    let part = Part::Engine;
    let d = EngineDesign::for_part(part).unwrap();
    let mass = d.dry_mass(part);
    for heavier in [
        EngineDesign {
            pressure_bar: 200,
            ..d
        },
        EngineDesign { throat: 32, ..d },
        EngineDesign { exit: 100, ..d },
        EngineDesign { length: 85, ..d },
        EngineDesign { contour: 100, ..d },
    ] {
        assert!(heavier.dry_mass(part) > mass, "{heavier:?}");
    }
}
