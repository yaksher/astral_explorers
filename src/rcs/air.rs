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
