//! An instantaneous change in relative airflow changes the available thrust,
//! never the fuel already spent or the drive carried by the physical motor.
use super::*;
use crate::craft::{Craft, Part, routing::InletAir};

fn staged_dart(mach: f64, hot: bool, tilt: i16) -> Flight {
    // The previously covered forward Dart becomes available on the retained
    // hull. Each half carries its own tank and two matching inlets.
    let mut c = Craft::decode(
        "KSP21 0 0 Aafa~032Aa~0305a[1.25:500:100]fa~032Aa 1,0,0,2,0,0,~032Ea 4,0,0,2,0,0,~032Ea",
    )
    .unwrap();
    c.tilt(5, [0, 0, tilt]).unwrap();
    let mut f = Flight::try_new(&c).unwrap();
    f.launch();
    f.ground.release();
    f.set_sas(false);
    f.pos = Vec3::Y * (EARTH_RADIUS + 5000.);
    let speed = |f: &Flight, mach| {
        let layer = atmosphere::Layer::at(f.body, f.center_altitude()).unwrap();
        f.body.surface_velocity(f.pos) + f.direction() * (mach / layer.inverse_sound())
    };
    if hot {
        f.vel = speed(&f, 1.1);
        f.step(CONTROL_DT);
    }
    f.attitude.momentum = Vec3::ZERO;
    f.vel = speed(&f, mach);
    f.refresh_pressure();
    assert_eq!(f.engine_output(5) > 0., hot);
    f
}

fn drive(d: &Debris) -> f64 {
    d.feed.response(2, d.time).unwrap()
}

// Build the reference independently of the cached inlet and the feed plan.
// In these near-sonic runs the two cones can supply the entire demand.
fn check_dart(d: &Debris) -> f64 {
    let data = d.air_data().unwrap();
    let center = d.body.center(d.time);
    let r = d.pos - center.r;
    let basis = d.attitude.basis;
    let air = Some(InletAir {
        density: data.density,
        mach: data.mach,
        velocity: basis.local(d.vel - center.v - d.body.surface_velocity(r)),
    });
    let atm = d.body.pressure_at_altitude(r.len() - d.body.radius());
    let spec = Part::DartRamjet.spec();
    let [x, y, z] = d.instances[2].direction([0., 1., 0.]);
    let axis = Vec3::new(x.into(), y.into(), z.into());
    let (flow, efficiency) = spec.installed_performance(atm, air, axis);
    let demand = spec.air_demand(atm, air, axis);
    let available = 2. * Part::ConeInlet.spec().air_capture(atm, air, Vec3::Y);
    assert!(available >= demand);
    let expected = spec.thrust * flow * efficiency * drive(d);
    let force = basis.world(d.airframe.nozzle(0, 2).1) * expected;
    assert_eq!(d.feed.inlet_air, air);
    assert_eq!(d.pressure_atm(), atm);
    assert!((d.engine_output(2) - expected).abs() < 1e-8);
    assert_eq!(d.instances[2].firing, expected > 0.);
    assert!((d.thrust_force() - force).len() < 1e-8);
    spec.thrust * flow / (spec.isp * G0)
}

#[test]
fn charged_release_samples_both_hulls_before_the_first_burn() {
    let (rise, fall) = Part::DartRamjet.spec().air_response().unwrap();
    for hot in [false, true] {
        for (mach, lit) in [(1.001, false), (1.03, true)] {
            let mut f = staged_dart(mach, hot, 0);
            let mut intact = f.clone();
            let (v, mass) = (f.vel, f.mass());
            let fuel = f.propellants(4).unwrap();
            let start = f.engine_response(5).unwrap();
            assert!(f.stage());
            let [d] = f.debris() else { panic!("one cut") };
            assert_eq!(d.instances[2].index, 5);
            assert_eq!(d.propellants(1), Some(fuel));
            assert_eq!(drive(d), start);
            assert_eq!(d.time, intact.time);
            assert!((mass - f.mass() - d.mass()).abs() < 1e-8);
            let p = (f.vel - v) * f.mass() + (d.vel - v) * d.mass();
            assert!(p.len() < 1e-7);
            let work = 0.5 * f.mass() * d.mass() / mass * (f.vel - d.vel).len().powi(2);
            assert!((work - 50_000. * 0.995).abs() < 1e-5, "{work}");
            let released_mach = d.air_data().unwrap().mach;
            assert_eq!(released_mach > 1., lit);
            assert!(f.air_data().unwrap().mach > mach);
            assert_eq!(
                f.layout.routing.inlet_air.unwrap().mach,
                f.air_data().unwrap().mach
            );
            assert_eq!(f.engine_response(2), Some(0.));
            let rate = check_dart(d);
            assert_eq!(rate > 0., lit);

            let mut replay: Flight =
                bincode::deserialize(&bincode::serialize(&f).unwrap()).unwrap();
            let dt = 0.001;
            let integral = dt + (1. - start) * rise * (-dt / rise).exp_m1();
            let end = if lit {
                1. - (1. - start) * (-dt / rise).exp()
            } else {
                start * (-dt / fall).exp()
            };
            for run in [&mut f, &mut replay] {
                assert_eq!(check_dart(&run.debris[0]), rate);
                run.set_throttle(1.);
                run.step(dt);
                let piece = &run.debris[0];
                assert_eq!(piece.time, intact.time + dt);
                let drawn = fuel[0] - piece.propellants(1).unwrap()[0];
                println!(
                    "hot={hot} Mach {mach} -> {released_mach}, LF {drawn:.12} kg, drive {:.9}",
                    drive(piece)
                );
                assert!((drawn - rate * integral).abs() < 1e-11);
                assert_eq!(drawn > 0., lit);
                assert!((drive(piece) - end).abs() < 1e-12);
                check_dart(piece);
                assert!(run.engine_output(2) > 0. && run.propellants(1).unwrap()[0] < 4000.);
            }
            assert_eq!(
                bincode::serialize(&f.debris[0]).unwrap(),
                bincode::serialize(&replay.debris[0]).unwrap()
            );
            intact.step(dt);
            assert!(intact.debris().is_empty() && intact.engine_output(5) > 0.);
            assert!(intact.propellants(4).unwrap()[0] < fuel[0]);
        }
    }
}

fn kick(slot: usize, impulse: Vec3) -> intercraft::Strike {
    intercraft::Strike {
        slot,
        arm: Vec3::ZERO,
        impulse,
        joules: 0.,
        work: 0.,
    }
}

#[test]
fn zero_work_impulse_and_turn_change_delivery_without_spending_drive() {
    let mut f = staged_dart(1.03, true, 5);
    let start = f.engine_response(5).unwrap();
    let push = f.direction() * (12. * f.mass());
    f.strike(kick(4, push * -1.));
    assert!(f.air_data().unwrap().mach < 1.);
    assert_eq!(f.engine_output(5), 0.);
    f.strike(kick(4, push));
    assert!(f.engine_output(5) > 0.);
    assert!(f.stage());
    let d = &mut f.debris[0];
    let fuel = d.propellants(1);
    let basis = d.attitude.basis;
    assert!(check_dart(d) > 0.);
    assert!(d.thrust_force().cross(basis.nose).len() > 1.);
    // Total and nose Mach stay above one. The tilted engine alone falls
    // below its axial light-off limit when the body turns.
    d.dock_pose(
        d.pos,
        d.vel,
        basis.turn(Vec3::Z * 0.15),
        d.attitude.momentum,
    );
    let air = d.air_data().unwrap();
    assert!(air.mach * air.incidence.cos() > 1.);
    assert_eq!(check_dart(d), 0.);
    d.dock_pose(d.pos, d.vel, basis, d.attitude.momentum);
    assert!(check_dart(d) > 0.);
    let impulse = basis.nose * (10. * d.mass());
    d.strike(kick(1, impulse * -1.));
    assert_eq!(check_dart(d), 0.);
    d.strike(kick(1, impulse));
    assert!(check_dart(d) > 0.);
    d.receive(
        d.props.center,
        Momentum {
            linear: basis.local(impulse * -1.),
            ..Default::default()
        },
    );
    assert_eq!(check_dart(d), 0.);
    assert_eq!(drive(d), start);
    assert_eq!(d.propellants(1), fuel);
    assert_eq!(d.time, f.time);
}

#[test]
fn detached_duct_coasts_without_thrust_after_the_last_liquid() {
    // Mirror the effects check in 30-duct-release, with direct access to
    // the physical combustor state that the desktop never needs to read.
    let mut c = Craft::empty();
    for part in [
        Part::SwiftCockpit,
        Part::StackSeparator,
        Part::SparFuselage,
        Part::DartRamjet,
    ] {
        c.insert(part, c.stack_len()).unwrap();
    }
    c.attach(Part::ConeInlet, 2, 90, 0, 2).unwrap();
    let packs = c.attach(Part::from_code(688).unwrap(), 2, 0, 0, 2).unwrap();
    for (id, fill) in [(2, 0), (packs, 3)] {
        let mut cfg = c.config(id).unwrap();
        cfg.fuel = fill;
        c.set_config(id, cfg).unwrap();
    }
    let mut cfg = c.config(1).unwrap();
    cfg.separator.as_mut().unwrap().charge_g = 500;
    c.set_config(1, cfg).unwrap();
    let mut f = Flight::try_new(&c).unwrap();
    f.set_autopilot(false);
    f.launch();
    f.pos = Vec3::Y * (EARTH_RADIUS + 13_000.);
    f.vel = f.body.surface_velocity(f.pos) + f.direction() * 900.;
    for _ in 0..12 {
        f.step(CONTROL_DT);
    }
    let running = f.engine_response(3).unwrap();
    assert!(running > 0.5 && f.stage());
    assert_eq!(drive(&f.debris[0]), running);
    let mut replay: Flight = bincode::deserialize(&bincode::serialize(&f).unwrap()).unwrap();
    for tick in 0..=12 {
        let d = &f.debris[0];
        assert_eq!(
            bincode::serialize(d).unwrap(),
            bincode::serialize(&replay.debris[0]).unwrap()
        );
        let fuel: f64 = d.feed.masses().sum();
        let residual = drive(d);
        println!(
            "tick {tick} fuel {fuel:.9} thrust {:.6} drive {residual:.9}",
            d.engine_output(2)
        );
        assert_eq!(d.instances[2].firing, fuel > 0.);
        if fuel == 0. {
            assert!(tick > 1 && residual > 0.4);
            assert_eq!(
                (d.engine_output(2), d.feed.flow, d.thrust_force()),
                (0., 0., Vec3::ZERO)
            );
            f.step(CONTROL_DT);
            let dry = &f.debris[0];
            let fall = Part::DartRamjet.spec().air_response().unwrap().1;
            assert!((drive(dry) - residual * (-CONTROL_DT / fall).exp()).abs() < 1e-12);
            assert_eq!(dry.engine_output(2), 0.);
            return;
        }
        assert!(d.engine_output(2) > 0. && d.feed.flow > 0.);
        f.step(CONTROL_DT);
        replay.step(CONTROL_DT);
    }
    panic!("Dart did not run dry");
}

#[test]
fn loose_engine_samples_the_accepted_ground_impulse() {
    let mut c = Craft::empty();
    for p in [Part::Capsule, Part::Fuselage, Part::HF120] {
        c.insert(p, c.stack_len()).unwrap();
    }
    let mut f = Flight::try_new(&c).unwrap();
    f.drop_test(0., 5.);
    f.ground.release();
    f.set_throttle(1.);
    f.refresh_pressure();
    let mut d = release_whole(&f);
    d.step_piece(CONTROL_DT, &f.terrain, None, Some(f64::INFINITY));
    assert!(d.time > 0. && d.time < CONTROL_DT);
    assert_eq!(d.time, d.ground_onset());
    assert_eq!(d.feed.inlet_air.unwrap().mach, d.air_data().unwrap().mach);
    assert_eq!(
        d.pressure_atm(),
        d.body.pressure_at_altitude(d.pos.len() - d.body.radius())
    );
}

#[path = "drain_air.rs"]
mod drain_air;
