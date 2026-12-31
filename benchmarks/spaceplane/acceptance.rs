//! No injected flight state. Enter through the real hangar and runway,
//! dispatch actual pilot controls, and advance the same fixed-rate mission.
use super::{Frame, test_input};
use crate::{Game, Screen};
use astral_explorers::{
    craft::{Craft, Part},
    flight::{Body, Status},
};

fn input(game: &mut Game, frame: &mut Frame, hit: Option<u8>, held: Option<u8>) {
    let mut i = test_input();
    i.dt = 0.;
    if let Some(k) = hit {
        i.hits[usize::from(k)] = 1;
    }
    if let Some(k) = held {
        i.keys[usize::from(k)] = 1;
    }
    game.render(&i, frame);
}

#[test]
fn survey_plane_player_departure() {
    departure(
        Some(include_str!("../../examples/survey-plane.craft")),
        Part::SurveyWing,
        Part::RunwayWheel,
    );
}

#[test]
fn ducted_turbine_player_departure() {
    departure(None, Part::SkyhawkWing, Part::CaravanGear);
}

fn departure(design: Option<&str>, wing_type: Part, gear_type: Part) {
    let mut game = Game::default();
    let mut frame = Frame::default();
    game.home();
    input(&mut game, &mut frame, Some(b'H'), None);
    assert!(matches!(game.screen, Screen::Bay) && game.editor.is_hangar());
    if let Some(design) = design {
        game.editor.replace(Craft::decode(design).unwrap());
    }
    let plane = game.editor.craft.clone();
    if design.is_none() {
        assert_eq!(
            plane.encode(),
            include_str!("../../examples/ducted-jet.craft").trim()
        );
        assert_eq!(plane.part(0), Some(Part::DoveFrontCabin));
        assert_eq!(plane.part(3), Some(Part::JT8D));
    }
    let saved = plane.encode();
    assert_eq!(Craft::decode(&saved).unwrap(), plane);
    let r = plane.check();
    let layout = r.instances();
    let wing: Vec<_> = layout
        .iter()
        .filter(|p| p.wing.is_some_and(|w| w.preset == wing_type))
        .collect();
    assert_eq!(wing.len(), 2);
    assert!(plane.mirror_group(wing[0].index) && wing[0].index == wing[1].index);
    assert_eq!(layout.iter().filter(|p| p.part == gear_type).count(), 3);
    input(&mut game, &mut frame, Some(13), None);
    assert!(matches!(game.screen, Screen::Flight(_)));
    let s = &game.mission().run.sim;
    assert_eq!(s.body, Body::Earth);
    assert!(s.direction().dot(s.east()) > 0.99);
    assert!(s.altitude() < 0.3 && s.horizontal_speed() < 0.1);
    assert_eq!(s.throttle, 0.);
    let fuel = s.fuel_fraction();
    input(&mut game, &mut frame, Some(b'Z'), None);
    let mut last_pitch = 0.;
    let mut previous = None;
    let mut consecutive = 0;
    let mut travel = 0.;
    let mut rotation_distance = None;
    for _ in 0..900 {
        game.mission().advance(1. / 60.);
        let s = &game.mission().run.sim;
        assert_ne!(s.status, Status::Crashed);
        assert_eq!(s.display_group().instances.len(), layout.len());
        assert!(s.impact_damage().iter().all(|&d| d == 0));
        let v = s.horizontal_speed();
        travel += v / 60.;
        let pitch = s.direction().dot(s.up()).clamp(-1., 1.).asin().to_degrees();
        let rate = (pitch - last_pitch) * 60.;
        last_pitch = pitch;
        if s.altitude() > 1. {
            rotation_distance.get_or_insert(travel);
            consecutive += 1;
        } else {
            consecutive = 0;
        }
        if consecutive >= 120 {
            break;
        }
        let error = 3.4 - pitch - 0.4 * rate;
        let held = if v < 62. {
            None
        } else if error > 0.3 {
            Some(b'S')
        } else if error < -0.3 {
            Some(b'W')
        } else {
            None
        };
        if held != previous {
            input(&mut game, &mut frame, None, held);
            previous = held;
        }
    }
    let s = &game.mission().run.sim;
    println!(
        "Airborne for {consecutive} ticks; first meter clearance after {rotation_distance:?} m; altitude {:.2} m, speed {:.2} m/s",
        s.altitude(),
        s.horizontal_speed()
    );
    assert!(consecutive >= 120 && rotation_distance.unwrap() < 465. && s.altitude() > 5.);
    // A pitch-up stall can also clear the runway for two seconds.
    assert!((0.0..10.0).contains(&last_pitch));
    assert!(s.fuel_fraction() < fuel);
    let idle = s.fuel_fraction();
    input(&mut game, &mut frame, Some(b'X'), None);
    game.mission().advance(1.);
    let s = &game.mission().run.sim;
    assert_eq!(s.throttle, 0.);
    assert_eq!(s.fuel_fraction(), idle);
}

#[test]
fn caravan_pusher_clears_its_disk_without_stick_input_and_replays_the_climb() {
    use astral_explorers::{
        pilot::Command,
        recording::{Recording, Session, Start},
    };
    let mut game = Game::default();
    let mut frame = Frame::default();
    game.home();
    input(&mut game, &mut frame, Some(b'H'), None);
    let design = include_str!("../../examples/caravan-pusher.craft");
    let c = Craft::decode(design).unwrap();
    assert_eq!(c.encode(), design.trim());
    assert_eq!(c.part(3), Some(Part::CaravanTurboprop));
    let mut recorded = Session::recorded(c.clone(), Start::Runway).unwrap();
    game.editor.replace(c.clone());
    input(&mut game, &mut frame, Some(13), None);
    input(&mut game, &mut frame, Some(b'Z'), None);
    recorded.command(Command::Throttle(1.));
    let mut distance = 0.;
    let mut lift = None;
    for _ in 0..19 * 60 {
        game.mission().advance(1. / 60.);
        recorded.tick();
        let f = &game.mission().run.sim;
        assert_eq!(f.status, recorded.run().sim.status);
        assert_eq!(f.propeller_angle(3), recorded.run().sim.propeller_angle(3));
        assert_eq!(f.display_group().instances.len(), c.count());
        assert!(f.impact_damage().iter().all(|&d| d == 0));
        distance += f.horizontal_speed() / 60.;
        if f.altitude() > 1. {
            lift.get_or_insert(distance);
        }
    }
    let f = &game.mission().run.sim;
    println!(
        "First metre at {lift:?} m, then {:.2} m high at {:.2} m/s",
        f.altitude(),
        f.horizontal_speed()
    );
    assert!(lift.unwrap() < 410.);
    assert!(f.altitude() > 22. && f.horizontal_speed() > 42.);
    assert!(f.direction().dot(f.up()).asin().to_degrees() < 16.);
    recorded.command(Command::Suspend(true));
    let replay = Recording::decode(&recorded.recording().unwrap().encode().unwrap())
        .unwrap()
        .resume()
        .unwrap();
    assert_eq!(replay.run().sim.altitude(), f.altitude());
    assert_eq!(replay.run().sim.fuel_fraction(), f.fuel_fraction());
    assert!(replay.snapshot().unwrap() == recorded.snapshot().unwrap());
}

#[test]
fn ducted_turbine_neutral_roll_and_rotation_leave_the_pavement_intact() {
    let mut game = Game::default();
    let mut frame = Frame::default();
    game.home();
    input(&mut game, &mut frame, Some(b'H'), None);
    input(&mut game, &mut frame, Some(13), None);
    input(&mut game, &mut frame, Some(b'Z'), None);
    let mut distance = 0.;
    let mut lift = None;
    for _ in 0..630 {
        game.mission().advance(1. / 60.);
        let s = &game.mission().run.sim;
        assert!(s.impact_damage().iter().all(|&d| d == 0));
        assert_ne!(s.status, Status::Crashed);
        distance += s.horizontal_speed() / 60.;
        if s.altitude() > 1. {
            lift.get_or_insert(distance);
        }
    }
    let s = &game.mission().run.sim;
    let pitch = s.direction().dot(s.up()).asin().to_degrees();
    println!(
        "Neutral rotation {lift:?} m, pitch {pitch:.2} degrees, height {:.2} m",
        s.altitude()
    );
    assert!(lift.unwrap() < 465.);
    assert!((0.0..10.0).contains(&pitch) && s.altitude() > 3.);
}

// A short hop returns to the same strip. The strip is not long enough to
// brake to rest on the pavement; don't confuse touchdown with full rollout.
#[test]
fn survey_plane_short_hop_touchdown_and_rollout() {
    use astral_explorers::facilities::{RUNWAY_HALF_LENGTH, RUNWAY_HALF_WIDTH, RUNWAY_Z};
    let mut game = Game::default();
    let mut frame = Frame::default();
    game.home();
    input(&mut game, &mut frame, Some(b'H'), None);
    let count = game.editor.craft.count();
    input(&mut game, &mut frame, Some(13), None);
    input(&mut game, &mut frame, Some(b'Z'), None);
    let (mut last, mut previous, mut high) = (0., None, 0_f64);
    let (mut cutoff, mut touch) = (None, None);
    for _ in 0..60 * 40 {
        game.mission().advance(1. / 60.);
        let s = &game.mission().run.sim;
        let h = s.altitude();
        let v = s.horizontal_speed();
        let pitch = s.direction().dot(s.up()).clamp(-1., 1.).asin().to_degrees();
        let rate = (pitch - last) * 60.;
        last = pitch;
        assert_eq!(
            s.display_group().instances.len(),
            count,
            "separation at {}",
            s.time
        );
        assert!(
            s.impact_damage().iter().all(|&x| x == 0),
            "wear at {}",
            s.time
        );
        assert_ne!(s.status, Status::Crashed);
        if let Some(fuel) = cutoff {
            assert_eq!(s.fuel_fraction(), fuel);
        }
        high = high.max(h);
        if high > 0.6 && h < 0.04 && touch.is_none() {
            let (sn, cs) = (Body::Earth.angular_speed() * s.time).sin_cos();
            let (x, z) = (s.pos.x * cs - s.pos.y * sn, s.pos.z);
            assert!(
                x.abs() < f64::from(RUNWAY_HALF_LENGTH)
                    && (z - f64::from(RUNWAY_Z)).abs() < f64::from(RUNWAY_HALF_WIDTH),
                "not on strip: {x}, {z}"
            );
            touch = Some((s.time, x, z, v));
        }
        if s.status == Status::Landed {
            break;
        }
        let target = if touch.is_some() {
            2.46
        } else if high >= 0.05 {
            // Level off early with the elevons to stay inside the runway.
            0.
        } else {
            3.4
        };
        let error = target - pitch - 0.4 * rate;
        let held = if (cutoff.is_none() && v < 62.) || (touch.is_some() && v < 10.) {
            None
        } else if error > 0.3 {
            Some(b'S')
        } else if error < -0.3 {
            Some(b'W')
        } else {
            None
        };
        let cut = cutoff.is_none() && h >= 0.15;
        if cut {
            cutoff = Some(s.fuel_fraction());
        }
        if held != previous || cut {
            input(&mut game, &mut frame, cut.then_some(b'X'), held);
            previous = held;
        }
    }
    let s = &game.mission().run.sim;
    println!(
        "Short hop: peak clearance {high:.2} m; (time, runway X, Z, horizontal speed) {touch:?}; rest {:.3} s, fuel {:.5}",
        s.time,
        s.fuel_fraction()
    );
    assert!(high > 1. && touch.is_some() && cutoff.is_some());
    assert_eq!(s.status, Status::Landed);
    assert!(s.surface_velocity().len() < 0.05);
}

#[test]
fn caravan_delayed_start_keeps_the_disk_clear_and_climbs_at_full_power() {
    use astral_explorers::{
        facilities::{RUNWAY_HALF_LENGTH, RUNWAY_HALF_WIDTH, RUNWAY_Z},
        flight::{PartPose, Vec3},
        pilot::Command,
        recording::{Recording, Session, Start},
    };

    let craft = Craft::decode(include_str!("../../examples/caravan-pusher.craft")).unwrap();
    let mut session = Session::recorded(craft, Start::Runway).unwrap();
    let idle = session.run().sim.time;
    let fuel = session.run().sim.fuel_fraction();
    for _ in 0..180 {
        assert!(session.run().running());
        let f = &session.run().sim;
        let (before, status) = (f.time, f.status);
        session.tick();
        let f = &session.run().sim;
        // Settling onto the wheels can end one idle tick early.
        if f.time - before < 1. / 60. - 1e-8 {
            assert_eq!((status, f.status), (Status::Flying, Status::Landed));
        }
    }
    let f = &session.run().sim;
    let start = f.time;
    println!("Throttle after {:.6} s at idle", start - idle);
    assert!((179. / 60. ..=3. + 1e-8).contains(&(start - idle)));
    assert_eq!(f.status, Status::Landed);
    assert_eq!(f.fuel_fraction(), fuel);
    assert_eq!(f.propeller_hz(3), Some(0.));
    session.command(Command::Throttle(1.));
    let mut distance = 0.;
    let mut first_metre = None;
    let mut disk = f64::INFINITY;
    for tick in 1..=60 * 60 {
        assert!(session.run().running());
        session.tick();
        let f = &session.run().sim;
        assert_eq!(f.status, Status::Flying);
        assert_eq!(f.parts_lost, 0);
        assert!(!f.sas() && f.crew_strain() == 0.);
        assert_eq!(f.stress.damage, 0.);
        assert_eq!(f.heat_damage(), 0.);
        assert!(f.impact_damage().iter().all(|&d| d == 0));
        let elapsed = f.time - start;
        assert!((elapsed - f64::from(tick) / 60.).abs() < 1e-8);
        distance += f.horizontal_speed() / 60.;
        if f.altitude() > 1. {
            first_metre.get_or_insert(distance);
        }
        let x = f.pos.rotated(Vec3::Z, f.body.angular_speed() * f.time).x;
        if x <= f64::from(RUNWAY_HALF_LENGTH) {
            assert!((f.pos.z - f64::from(RUNWAY_Z)).abs() < f64::from(RUNWAY_HALF_WIDTH));
            // Enclose the swept cylinder in a sphere at its flexed hub.
            // This bounds the lowest blade through every phase and attitude.
            let p = f.display_group().instances[3];
            let prop = p.part.spec().prop_installation().unwrap();
            let [x, y, z] = p.point([0., -prop.depth, 0.]).map(f64::from);
            let pose = f.part_poses().get(3).copied().unwrap_or(PartPose::IDENTITY);
            let hub = pose.point(Vec3::new(x, y, z));
            let up = f.up();
            let vertical = Vec3::new(
                f.right().dot(up),
                f.direction().dot(up),
                f.right().cross(f.direction()).dot(up),
            );
            let height = f.center_altitude() + f.model_tip_offset().dot(up) + hub.dot(vertical);
            disk = disk.min(height - (0.5 * prop.diameter_m).hypot(f64::from(prop.half)));
        }
        if tick == 19 * 60 {
            println!(
                "First metre {first_metre:?} m, then {:.2} m high at {:.2} m/s, pitch {:.2}°, disk bound {disk:.3} m",
                f.altitude(),
                f.horizontal_speed(),
                90. - f.tilt()
            );
            assert!(disk.is_finite() && disk > 0.2);
            assert!(first_metre.unwrap() < 410.);
            assert!(f.altitude() > 22. && f.horizontal_speed() > 42.);
            assert!(90. - f.tilt() < 16.);
        }
    }
    let f = &session.run().sim;
    println!(
        "At 60 s: height {:.2} m, speed {:.2} m/s, climb {:.2} m/s",
        f.altitude(),
        f.horizontal_speed(),
        f.vertical_speed()
    );
    assert!(f.altitude() > 100. && f.vertical_speed() > 0.);
    assert!(f.fuel_fraction() < fuel && f.engine_output(3) > 0.);
    session.command(Command::Suspend(true));
    let bytes = session.recording().unwrap().encode().unwrap();
    let replay = Recording::decode(&bytes).unwrap().resume().unwrap();
    assert!(session.snapshot().unwrap() == replay.snapshot().unwrap());
}
