use super::*;
use crate::pilot::{Command, Run};

fn escape(height: f64, speed: f64) -> Run {
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    f.launch();
    f.ground.release();
    f.pos = Vec3::Y * (EARTH_RADIUS + height) + Vec3::X * 55.;
    f.vel = Body::Earth.surface_velocity(f.pos) - Vec3::Y * speed;
    let mut run = Run::new(f);
    assert!(run.sim.eva_available());
    run.command(Command::Eva);
    assert!(!run.sim.under_thrust());
    assert!(run.sim.suit().is_some());
    run
}

#[test]
fn astronaut_personal_chute_survives_a_lost_capsule_and_walks_away() {
    let mut r = escape(160., 24.);
    r.command(Command::SuitChute);
    let mut opened = false;
    let mut approach = 0.;
    for _ in 0..2200 {
        r.tick();
        let s = r.sim.suit().unwrap();
        opened |= r.sim.personal_chute().unwrap().opening == 1.;
        if r.sim.eva_lost() || r.sim.eva().unwrap().motion == Motion::Walking {
            break;
        }
        approach = s.vertical_speed();
    }
    let f = &r.sim;
    let s = f.suit().unwrap();
    assert!(
        opened && !f.eva_lost() && approach.abs() < 6.2,
        "pod {:?}, suit {:?}, t {}, altitude {}, approach {}, damage {:?}, pack {:?}",
        f.status,
        s.status,
        f.time,
        s.altitude(),
        approach,
        s.impact_damage(),
        f.personal_chute()
    );
    assert_eq!(f.status, Status::Crashed);
    assert_eq!(f.eva().unwrap().motion, Motion::Walking);
    assert!(f.personal_chute().unwrap().spent);
    let p = f.eva().unwrap().feet;
    r.command(Command::SuitSticks(Vec3::Z));
    for _ in 0..30 {
        r.tick();
    }
    assert!(r.sim.eva().unwrap().moving);
    assert!((r.sim.eva().unwrap().feet - p).len() > 0.5);
}

#[test]
fn astronaut_blackout_blocks_pulling_the_chute_and_all_suit_commands() {
    let mut r = escape(2400., 450.);
    r.command(Command::SuitSticks(Vec3::X));
    for _ in 0..100 {
        r.tick();
        if r.sim.blacked_out() {
            break;
        }
    }
    let s = r.sim.suit().unwrap();
    assert!(
        r.sim.blacked_out() && !r.sim.eva_lost(),
        "g {}, strain {}, heat {}, status {:?}",
        s.load_g,
        r.sim.crew_strain(),
        s.heat_damage(),
        s.status
    );
    assert_eq!(r.sim.pilot_face().expression, Expression::Blackout);
    for cmd in [
        Command::SuitChute,
        Command::BrakeSuit,
        Command::Grip,
        Command::Board,
        Command::SuitSticks(Vec3::Y),
        Command::Jump,
    ] {
        r.command(cmd);
    }
    r.tick();
    assert!(!r.sim.personal_chute().unwrap().armed);
    assert_eq!(r.sim.eva().unwrap().thrust, Vec3::ZERO);
    for _ in 0..1200 {
        r.tick();
        if !r.sim.blacked_out() {
            break;
        }
    }
    assert!(!r.sim.blacked_out());
    assert_eq!(r.sim.eva().unwrap().thrust, Vec3::ZERO);
    assert!(!r.sim.personal_chute().unwrap().armed);
    r.command(Command::SuitChute);
    assert!(r.sim.personal_chute().unwrap().armed);
}

#[test]
fn astronaut_burns_up_before_capsule_on_hot_entry() {
    let mut r = escape(32000., 5500.);
    for _ in 0..600 {
        r.tick();
        if r.sim.eva_lost() {
            break;
        }
    }
    let s = r.sim.suit().unwrap();
    assert!(
        s.overheated(0) && r.sim.eva_lost(),
        "t {}, heat {}, damage {:?}, status {:?}",
        r.sim.time,
        s.heat_damage(),
        s.impact_damage(),
        s.status
    );
    assert!(!r.sim.overheated(0) && r.sim.status == Status::Flying);
    r.command(Command::SuitChute);
    r.command(Command::SuitSticks(Vec3::Y));
    r.tick();
    assert!(r.sim.eva_lost() && !r.sim.personal_chute().unwrap().armed);
    assert_eq!(r.sim.eva().unwrap().thrust, Vec3::ZERO);
}

#[test]
fn astronaut_uses_the_pack_after_releasing_a_high_handhold() {
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    f.launch();
    f.pos = f.pos + Vec3::new(50., 130., 0.);
    f.park_on_hardware();
    f.disembark(false);
    assert!(f.eva().unwrap().on_rail());
    f.grip();
    f.pull_chute();
    for _ in 0..420 {
        f.step_suit(Vec3::ZERO);
    }
    assert_eq!(f.eva().unwrap().motion, Motion::Falling);
    assert_eq!(f.personal_chute().unwrap().opening, 1.);
    assert!((-6.2..-5.).contains(&f.suit().unwrap().vertical_speed()));
}
