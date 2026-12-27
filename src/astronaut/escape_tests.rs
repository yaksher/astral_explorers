use super::*;
use crate::pilot::{Command, Run, Warp, WarpMode};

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
    let mut r = Run::new(f);
    r.command(Command::Select(WarpMode::Physics, 3));
    assert_eq!(r.warp_rate(), 8.);
    let altitude = r.sim.suit().unwrap().altitude();
    r.tick();
    assert!(r.sim.suit().unwrap().altitude() < altitude - 0.5);
    r.command(Command::CancelWarp);
    assert_eq!(r.warp(), Warp::REALTIME);
}

fn deployed() -> Run {
    let mut r = escape(160., 24.);
    r.command(Command::SuitChute);
    for _ in 0..480 {
        r.tick();
    }
    assert!(r.sim.under_canopy());
    assert_eq!(r.sim.personal_chute().unwrap().opening, 1.);
    r
}

#[test]
fn astronaut_glide_warp_uses_the_same_steps_and_stops_for_the_flare() {
    let mut r = deployed();
    assert_eq!(r.sim.status, Status::Crashed);
    r.command(Command::SuitSticks(Vec3::X));
    let mut normal = r.clone();
    r.command(Command::Select(WarpMode::Physics, 4));
    assert_eq!(r.warp_rate(), 16.);
    r.tick();
    for _ in 0..16 {
        normal.tick();
    }
    assert_eq!(normal.sim.time, r.sim.time);
    assert_eq!(normal.sim.eva(), r.sim.eva());
    assert_eq!(normal.sim.suit().unwrap().pos, r.sim.suit().unwrap().pos);
    r.command(Command::SuitSticks(Vec3::ZERO));
    for _ in 0..100 {
        if r.tick() {
            break;
        }
    }
    assert_eq!(r.warp(), Warp::REALTIME);
    let suit = r.sim.suit().unwrap();
    assert!((3.9..=4.).contains(&(suit.altitude() / -suit.vertical_speed())));
    r.command(Command::Select(WarpMode::Physics, 4));
    assert_eq!(r.warp(), Warp::REALTIME);
    for _ in 0..360 {
        if r.sim.suit().unwrap().altitude() <= 5. {
            r.command(Command::SuitSticks(Vec3::Z * -1.));
        }
        r.tick();
        if !r.sim.under_canopy() {
            break;
        }
    }
    assert_eq!(r.sim.eva().unwrap().motion, Motion::Walking);
    assert!(r.sim.suit().unwrap().touchdown_speed < 5.);
    assert_eq!(r.warp(), Warp::REALTIME);
}

#[test]
fn astronaut_glide_warp_requires_a_conscious_pilot_and_an_open_wing() {
    let up = || Command::WarpStep {
        up: true,
        physics: false,
    };
    let mut fall = escape(160., 24.);
    fall.command(up());
    assert_eq!(fall.warp(), Warp::REALTIME);
    let mut r = deployed();
    r.command(Command::Select(WarpMode::Time, 5));
    assert_eq!(r.warp(), Warp::REALTIME);
    r.command(Command::Select(WarpMode::Physics, 4));
    r.command(Command::ReducePhysics(0));
    assert_eq!(r.warp(), Warp::REALTIME);
    r.command(up());
    assert_eq!(r.warp_rate(), 2.);
    r.sim.companions[0].crew.advance(25., 1.);
    assert!(r.tick());
    assert!(r.sim.blacked_out());
    r.command(up());
    assert_eq!(r.warp(), Warp::REALTIME);
}

#[test]
fn astronaut_steers_using_the_loaded_lines_without_jet_thrust() {
    let baseline = deployed();
    let forward = baseline.sim.eva().unwrap().canopy.heading;
    let right = forward.cross(baseline.sim.suit().unwrap().up());
    let mut drive = baseline.clone();
    drive.command(Command::SuitSticks(Vec3::Z));
    for _ in 0..120 {
        drive.tick();
    }
    assert!(
        drive.sim.suit().unwrap().horizontal_speed()
            > baseline.sim.suit().unwrap().horizontal_speed() + 2.
    );
    for side in [-1., 1.] {
        let mut r = baseline.clone();
        r.command(Command::SuitSticks(Vec3::new(side, 1., 0.)));
        r.command(Command::BrakeSuit);
        for _ in 0..60 {
            r.tick();
        }
        let s = r.sim.suit().unwrap();
        let e = r.sim.eva().unwrap();
        let [l, p] = e.canopy.pulls();
        assert!((p - l) * side > 0.8);
        assert!(e.canopy.heading.dot(right) * side > 0.8);
        assert!(s.surface_velocity().dot(right) * side > 1.);
        assert_eq!(s.pack_force, Vec3::ZERO);
        assert_eq!(e.thrust, Vec3::ZERO);
        assert!(s.attitude.aero_force.dot(s.surface_velocity()) < 0.);
    }
}

#[test]
fn astronaut_flare_timing_reduces_touchdown_speed() {
    let baseline = deployed();
    let land = |height: f64| {
        let mut r = baseline.clone();
        let mut pulled = false;
        for _ in 0..1500 {
            if !pulled && r.sim.suit().unwrap().altitude() <= height {
                r.command(Command::SuitSticks(Vec3::Z * -1.));
                pulled = true;
            }
            r.tick();
            if r.sim.eva_lost() || r.sim.eva().unwrap().motion == Motion::Walking {
                break;
            }
        }
        let speed = r.sim.suit().unwrap().touchdown_speed;
        assert_eq!(
            r.sim.eva().unwrap().motion,
            Motion::Walking,
            "{height} m, hit at {speed}"
        );
        assert!(!r.sim.under_canopy());
        assert_eq!(r.sim.eva().unwrap().canopy, Canopy::default());
        speed
    };
    let coast = land(-10.);
    let early = land(22.);
    let flare = land(5.);
    eprintln!("Landing speeds in m/s, neutral {coast:.2}, early {early:.2}, timed {flare:.2}");
    assert!(flare < 0.85 * coast && flare < 0.85 * early);
}

#[test]
fn astronaut_blackout_releases_the_lines_and_cannot_queue_a_flare() {
    let mut r = deployed();
    r.command(Command::SuitSticks(Vec3::X));
    for _ in 0..30 {
        r.tick();
    }
    let suit = &mut r.sim.companions[0];
    suit.crew.advance(25., 1.);
    r.tick();
    assert!(r.sim.blacked_out());
    r.command(Command::SuitSticks(Vec3::Z * -1.));
    for _ in 0..36 {
        r.tick();
    }
    let c = r.sim.eva().unwrap().canopy;
    assert_eq!(c.pulls(), [0.25; 2]);
    assert_eq!(c.flare, 0.);
    assert!(r.sim.under_canopy() && r.sim.blacked_out());
}
