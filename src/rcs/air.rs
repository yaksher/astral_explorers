//! Checks against installed force and the analytic startup integral,
//! independent of the allocation reported by the controller.
use super::*;
use crate::{
    craft::{Craft, EngineRole, Part},
    flight::{CONTROL_DT, EARTH_RADIUS, G0},
};

fn jet(role: EngineRole, angle: i16) -> Flight {
    let mut craft = Craft::empty();
    for p in [Part::Capsule, Part::Fuselage, Part::HF120] {
        craft.insert(p, craft.stack_len()).unwrap();
    }
    let mut cfg = craft.config(2).unwrap();
    cfg.role = role;
    craft.set_config(2, cfg).unwrap();
    let mut pose = craft.pose(2).unwrap();
    pose.rotation[2] = angle;
    craft.set_pose(2, pose).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.drop_test(0., 0.);
    f.ground.release();
    f.pos = Vec3::Y * (EARTH_RADIUS + 5000.);
    f.vel = f.body.surface_velocity(f.pos);
    f.refresh_pressure();
    f.set_throttle(1.);
    f.set_rcs(true);
    f
}

fn check_shared(assisted: bool) {
    let dt = CONTROL_DT;
    let (rise, fall) = Part::HF120.spec().air_response().unwrap();
    let end = -(-dt / rise).exp_m1();
    let mean = 1. - rise * end / dt;
    for angle in [0, 5] {
        for cap in [0., 0.0001, 1.] {
            let mut f = jet(EngineRole::Shared, angle);
            f.set_sas(assisted);
            f.set_rcs_supply(Some(cap)).unwrap();
            if angle != 0 {
                f.set_rcs_priority(Priority::Translation);
            }
            assert!(f.rcs() && f.has_rcs());
            assert_eq!(f.main_thrust(), 0.);
            let rating = f.engine_rating(2);
            let full = rating.thrust / (rating.isp * G0);
            let command = (cap / full).min(1.);
            let (point, axis) = f.airframe.nozzle(0, 2);
            let arm = point - f.airframe.properties(&f.stages).center;
            let mut sample = f.clone();
            let (burn, _) = sample.motor_pulse(0, assisted, dt);
            let before = f.propellants(1).unwrap()[0];
            f.step(dt);
            let after = f.propellants(1).unwrap()[0];
            println!(
                "Shared SAS={assisted} tilt={angle} cap={cap} N={} kg/s={} kg={} allocation={:?}",
                burn.thrust,
                burn.flow,
                before - after,
                f.rcs_allocation()
            );
            assert_eq!(f.time, dt);
            assert!((before - after - full * command * mean * dt).abs() < 1e-10);
            assert!((burn.thrust - rating.thrust * command * mean).abs() < 1e-8);
            assert!((burn.flow - full * command * mean).abs() < 1e-12);
            let mix = f.rcs_allocation().unwrap();
            assert!(f.jet_controlled(2));
            assert!((f.reaction.fractions[2] - command).abs() < 1e-10);
            assert_eq!(mix.flow, burn.flow);
            assert_eq!(mix.achieved, Wrench::at(arm, axis * burn.thrust));
            assert_eq!(mix.residual.torque, mix.achieved.torque);
            assert!((mix.residual.force - axis * (burn.thrust - rating.thrust)).len() < 1e-8);
            assert_eq!(f.thrust_delta_v == Vec3::ZERO, cap == 0.);
            assert_eq!(f.engine_output(2) == 0., cap == 0.);
            let drive = f.engine_response(2).unwrap();
            assert!((drive - command * end).abs() < 1e-10);
            f.set_rcs_supply(Some(0.)).unwrap();
            assert_eq!(f.engine_output(2), 0.);
            f.step(dt);
            assert_eq!(f.propellants(1).unwrap()[0], after);
            assert_eq!(f.rcs_allocation().unwrap().achieved, Wrench::default());
            assert!((f.engine_response(2).unwrap() - drive * (-dt / fall).exp()).abs() < 1e-10);
        }
    }
}

#[test]
fn spool_shared_inertial_hold_meters_cold_and_hot_jet() {
    check_shared(true);
}

#[test]
fn spool_shared_manual_throttle_meters_cold_and_hot_jet() {
    check_shared(false);
}

#[test]
fn spool_shared_small_translation_and_direct_main_controls() {
    let mut f = jet(EngineRole::Shared, 0);
    f.set_throttle(0.);
    let rating = f.engine_rating(2);
    f.set_rcs_supply(Some(1.)).unwrap();
    f.request_rcs(Some(Wrench {
        force: Vec3::Y * 0.01,
        ..Default::default()
    }))
    .unwrap();
    f.step(CONTROL_DT);
    assert!(f.rcs_allocation().unwrap().achieved.force.y > 0.);
    assert!(
        (f.reaction.fractions[2] * rating.thrust - 0.01).abs() < 1e-6,
        "{:?} {rating:?}",
        f.reaction.fractions
    );
    for role in [EngineRole::Shared, EngineRole::Main] {
        let mut f = jet(role, 0);
        f.set_rcs(role == EngineRole::Main);
        f.set_rcs_supply(Some(0.)).unwrap();
        let (burn, _) = f.motor_pulse(0, false, CONTROL_DT);
        assert!(burn.thrust > 0. && burn.flow > 0.);
        assert!(f.rcs_allocation().is_none());
    }
    let mut f = jet(EngineRole::Shared, 0);
    f.step(CONTROL_DT);
    assert!(f.rcs_allocation().is_none() && f.engine_output(2) > 0.);
    f.set_rcs_supply(Some(0.)).unwrap();
    assert_eq!(f.engine_output(2), 0.);
    assert!(!f.under_thrust());
    f.set_rcs(false);
    assert!(f.engine_output(2) > 0. && f.under_thrust());
}

// Hold aircraft speed, pressure and attitude fixed while the controller,
// motor, and fuel supply run through their real accepted intervals.
fn rig(motors: &[(Part, EngineRole, i16, u8)], inlet: bool, speed: f64) -> Flight {
    let mut craft = Craft::empty();
    craft.insert(Part::Capsule, 0).unwrap();
    craft.insert(Part::Fuselage, 1).unwrap();
    for &(part, role, angle, limit) in motors {
        let i = if craft.stack_len() == 2 {
            craft.insert(part, 2).unwrap();
            2
        } else {
            use crate::craft::{Placement, Source};
            let side = craft.attach(Part::Tank, 1, 180, 190, 1).unwrap();
            let mut cfg = craft.config(side).unwrap();
            cfg.fuel = 0;
            cfg.oxidizer = 0;
            craft.set_config(side, cfg).unwrap();
            let (pair, motor) = craft
                .placed(
                    Source::New(part),
                    Placement::Node {
                        index: side,
                        top: false,
                    },
                    false,
                )
                .unwrap();
            craft = pair;
            motor
        };
        let mut cfg = craft.config(i).unwrap();
        cfg.limit = limit;
        cfg.role = role;
        craft.set_config(i, cfg).unwrap();
        let mut pose = craft.pose(i).unwrap();
        pose.rotation[2] = angle;
        craft.set_pose(i, pose).unwrap();
    }
    if inlet {
        craft.attach(Part::RootInlet, 1, 0, 0, 1).unwrap();
    }
    let mut f = Flight::try_new(&craft).unwrap();
    f.launch();
    f.set_throttle(0.);
    f.set_rcs(true);
    f.set_rcs_priority(Priority::Translation);
    f.layout.routing.pressure_atm = 1.;
    f.layout.routing.inlet_air = Some(crate::craft::routing::InletAir {
        mach: speed / 340.,
        velocity: Vec3::Y * speed,
        density: 1.225,
    });
    f.layout.routing.update(0, &mut f.stages[0]);
    f
}

fn ask(f: &mut Flight, slot: usize, newtons: f64) {
    let (point, axis) = f.airframe.nozzle(0, slot);
    let arm = point - f.airframe.properties(&f.stages).center;
    f.request_rcs(Some(Wrench::at(arm, axis * newtons)))
        .unwrap();
}

fn hold(f: &mut Flight, dt: f64) -> (f64, f64) {
    let (pulse, _) = f.motor_pulse(0, true, dt);
    let mix = f.rcs_allocation().unwrap();
    let center = f.airframe.properties(&f.stages).center;
    let mut expected = Wrench::default();
    for slot in f.reaction.mask.iter() {
        let (point, axis) = f.airframe.nozzle(0, slot);
        let wrench = Wrench::at(point - center, axis * pulse.outputs[slot]);
        expected.force = expected.force + wrench.force;
        expected.torque = expected.torque + wrench.torque;
    }
    assert_eq!(mix.achieved, expected);
    assert_eq!(mix.flow, pulse.flow);
    let elapsed = dt.min(pulse.duration);
    let before = f.propellants(1).unwrap()[0];
    f.consume(&pulse, elapsed);
    f.time += elapsed;
    near(before - f.propellants(1).unwrap()[0], elapsed * pulse.flow);
    (pulse.thrust, pulse.flow)
}

fn near(got: f64, expected: f64) {
    assert!(
        (got - expected).abs() < 1e-9 * expected.abs().max(1.),
        "got {got}, expected {expected}"
    );
}

#[test]
fn spool_duct_half_request_stays_at_half_after_settling_and_depletes() {
    let mut f = rig(&[(Part::JT8D, EngineRole::Reaction, 0, 100)], true, 0.);
    let spec = Part::JT8D.spec();
    let target = 0.5 * 38. / 148.3;
    let wanted = spec.thrust * target;
    let rise = spec.air_response().unwrap().0;
    ask(&mut f, 2, wanted);
    let first = hold(&mut f, CONTROL_DT);
    let command = f.reaction.fractions[2];
    let drive = f.engine_response(2).unwrap();
    hold(&mut f, 40. * rise);
    let settled = hold(&mut f, CONTROL_DT);
    println!(
        "JT8D + Comet request={wanted} command={command} first={first:?} first drive={drive} settled={settled:?} settled drive={:?}",
        f.engine_response(2)
    );
    let end = -(-CONTROL_DT / rise).exp_m1();
    let mean = 1. - rise * end / CONTROL_DT;
    near(command, target);
    near(first.0, wanted * mean);
    near(first.1, wanted * mean / (spec.isp * G0));
    near(drive, target * end);
    near(settled.0, wanted);
    near(settled.1, wanted / (spec.isp * G0));
    near(f.engine_response(2).unwrap(), target);
    let final_time = f.time + f.propellants(1).unwrap()[0] / settled.1;
    hold(&mut f, final_time);
    near(f.time, final_time);
    assert_eq!(f.propellants(1).unwrap()[0], 0.);
    assert_eq!(f.engine_output(2), 0.);
    assert_eq!(hold(&mut f, CONTROL_DT), (0., 0.));
}

#[test]
fn spool_duct_shared_limit_damage_and_cap_apply_once() {
    let part = Part::JT8D;
    let spec = part.spec();
    for (throttle, extra, limit, damage, cap) in [
        (0.1, 0., 100, 0, None),
        (0.9, 0., 100, 0, None),
        (0.1, 1850., 80, 25, None),
        (0.9, 2000., 20, 35, None),
        (0.8, 760., 75, 0, Some(0.025)),
        (0.8, 760., 75, 0, Some(0.)),
    ] {
        let mut f = rig(&[(part, EngineRole::Shared, 5, limit)], true, 0.);
        f.layout.routing.apply_damage(0, &[0, 0, damage, 0]);
        f.layout.routing.update(0, &mut f.stages[0]);
        f.set_throttle(throttle);
        f.set_rcs_supply(cap).unwrap();
        ask(&mut f, 2, extra);
        let full = spec.thrust * (f64::from(limit) / 100.) * (1. - f64::from(damage) / 100.);
        let upper = full.min(spec.thrust * 38. / 148.3);
        let wanted = (full * throttle).min(upper) + extra;
        let expected = wanted
            .min(upper)
            .min(cap.unwrap_or(f64::INFINITY) * spec.isp * G0);
        hold(&mut f, 65.);
        let result = hold(&mut f, CONTROL_DT);
        near(result.0, expected);
        near(result.1, expected / (spec.isp * G0));
        near(f.reaction.fractions[2], expected / full);
        let allocation = f.rcs_allocation().unwrap();
        assert_eq!(allocation.achieved.torque.len() > 0., expected > 0.);
        near(allocation.residual.force.len(), (wanted - expected).abs());
        f.set_throttle(0.);
        f.request_rcs(None).unwrap();
        assert_eq!(hold(&mut f, CONTROL_DT), (0., 0.));
    }
}

#[test]
fn spool_duct_unequal_jets_do_not_borrow_each_others_unused_command() {
    let mut f = rig(
        &[
            (Part::JT8D, EngineRole::Reaction, -5, 100),
            (Part::Ghost, EngineRole::Reaction, 0, 100),
        ],
        true,
        0.,
    );
    let share = 38. / (148.3 + 38.);
    let targets = [
        Part::JT8D.spec().thrust * share * 0.4,
        Part::Ghost.spec().thrust * share * 0.7,
    ];
    let (_, a) = f.airframe.nozzle(0, 2);
    let (_, b) = f.airframe.nozzle(0, 4);
    f.request_rcs(Some(Wrench {
        force: a * targets[0] + b * targets[1],
        ..Default::default()
    }))
    .unwrap();
    hold(&mut f, 65.);
    let (_, flow) = hold(&mut f, CONTROL_DT);
    for (slot, expected) in [(2, targets[0]), (4, targets[1])] {
        near(f.engine_output(slot), expected);
    }
    near(
        flow,
        (targets[0] / Part::JT8D.spec().isp + targets[1] / Part::Ghost.spec().isp) / G0,
    );
    f.set_rcs_supply(Some(0.1 * flow)).unwrap();
    let (_, limited) = hold(&mut f, CONTROL_DT);
    assert!(limited > 0. && limited <= 0.1 * flow * (1. + 1e-10));
}

#[test]
fn spool_duct_integral_propeller_tracks_force_at_rest_and_in_motion() {
    for speed in [0., 75.] {
        let mut f = rig(
            &[(Part::CaravanTurboprop, EngineRole::Reaction, 0, 60)],
            false,
            speed,
        );
        let spec = Part::CaravanTurboprop.spec();
        for command in [0.003, 0.25, 0.8, 1.] {
            let out = spec.propeller(1., f.layout.routing.inlet_air, Vec3::Y, command * 0.6);
            ask(&mut f, 2, out.thrust);
            hold(&mut f, 42.);
            let settled = hold(&mut f, CONTROL_DT);
            near(settled.0, out.thrust);
            near(settled.1, out.fuel_kg_s);
            near(f.reaction.fractions[2], command);
            near(f.propeller_output(2).unwrap().shaft_kw, out.shaft_kw);
        }
    }
}

#[test]
fn spool_duct_shared_disk_preserves_manual_power_and_respects_a_hot_cap() {
    let mut f = rig(
        &[(Part::CaravanTurboprop, EngineRole::Shared, 0, 50)],
        false,
        20.,
    );
    f.set_throttle(0.37);
    let out =
        Part::CaravanTurboprop
            .spec()
            .propeller(1., f.layout.routing.inlet_air, Vec3::Y, 0.185);
    hold(&mut f, 45.);
    near(f.engine_output(2), out.thrust);
    near(f.engine_response(2).unwrap(), 0.185);
    near(f.reaction.fractions[2], 0.37);
    f.set_rcs_supply(Some(out.fuel_kg_s * 0.1)).unwrap();
    let (_, limited) = hold(&mut f, CONTROL_DT);
    assert!(limited > 0. && limited <= 0.1 * out.fuel_kg_s * (1. + 1e-10));
    f.set_rcs_supply(Some(0.)).unwrap();
    assert_eq!(hold(&mut f, CONTROL_DT), (0., 0.));
}
