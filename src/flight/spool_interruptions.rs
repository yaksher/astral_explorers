use super::*;

#[test]
fn spool_short_jet_sample_reuses_the_mixer_and_spends_wheel_charge_once() {
    use crate::{control::Wrench, craft::EngineRole};
    let mut craft = Craft::empty();
    for p in [Part::Probe, Part::Fuselage, Part::HF120] {
        craft.insert(p, craft.stack_len()).unwrap();
    }
    let mut cfg = craft.config(2).unwrap();
    cfg.role = EngineRole::Reaction;
    craft.set_config(2, cfg).unwrap();
    let mut pose = craft.pose(2).unwrap();
    pose.rotation[2] = 5;
    craft.set_pose(2, pose).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.launch();
    f.set_sas(false);
    f.ground.release();
    f.pos = Vec3::Y * (EARTH_RADIUS + 5000.);
    f.vel = f.body.surface_velocity(f.pos);
    f.refresh_pressure();
    f.set_rcs(true);
    f.set_rcs_supply(Some(0.02)).unwrap();
    let props = f.airframe.properties(&f.stages);
    let (point, axis) = f.airframe.nozzle(0, 2);
    let goal = Wrench::at(point - props.center, axis * 4000.);
    assert!(goal.torque.len() > 1.);
    f.request_rcs(Some(goal)).unwrap();
    f.steer(0.35, 0., 0.);
    f.thermal.seed(
        2,
        PartHeat::uniform(0.9 * Part::HF120.spec().heat_limit, 1. - 0.006 / 32.),
    );
    let charge = f.electricity().charge;
    let initial = f.propellants(1).unwrap()[0];
    let mut explicit = f.clone();
    rcs::MIXER_CALLS.set(0);
    f.step(CONTROL_DT);
    let calls = rcs::MIXER_CALLS.get();
    let t = failure(&f);
    rcs::MIXER_CALLS.set(0);
    explicit.step_to(t);
    let accepted = explicit.rcs_allocation().unwrap();
    assert!(accepted.flow > 0. && accepted.flow <= 0.02);
    assert!(accepted.achieved.torque.len() > 0.);
    assert!((initial - explicit.propellants(1).unwrap()[0] - accepted.flow * t).abs() < 1e-11);
    explicit.step_to(CONTROL_DT);
    assert!(calls > 0);
    assert_eq!(calls, rcs::MIXER_CALLS.get());
    assert_eq!(f.propellants(1), explicit.propellants(1));
    assert!(f.electricity().charge < charge - 0.1 * CONTROL_DT);
    assert_eq!(f.electricity().charge, explicit.electricity().charge);
    assert_eq!(f.engine_response(2), explicit.engine_response(2));
    assert_eq!(f.part_heat(2), explicit.part_heat(2));
    assert!((f.pos - explicit.pos).len() < 1e-7);
    assert!((f.vel - explicit.vel).len() < 1e-9);
    assert!((f.angular_velocity() - explicit.angular_velocity()).len() < 1e-9);
    assert!((f.direction() - explicit.direction()).len() < 1e-10);
    assert!((f.thrust_delta_v - explicit.thrust_delta_v).len() < 1e-10);
}

fn failure(f: &Flight) -> f64 {
    let mut times = f
        .events()
        .iter()
        .filter_map(|e| matches!(e.cue, Cue::Failure { part: Part::HF120 }).then_some(e.time));
    let t = times.next().unwrap();
    assert_eq!(times.next(), None);
    t
}
