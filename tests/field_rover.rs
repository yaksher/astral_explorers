// Ordinary flight on the rotating Earth runway, using the hangar's unmodified example.
use astral_explorers::{
    craft::{Craft, Part},
    flight::{EARTH_G, Flight, Status, Vec3},
    pilot::{Command, Sticks},
    recording::{Recording, Session, Start},
};

fn trail() -> Craft {
    Craft::decode(include_str!("../examples/trail-rover.craft")).unwrap()
}

fn runway_position(f: &Flight) -> Vec3 {
    f.pos.rotated(Vec3::Z, f.body.angular_speed() * f.time)
}

fn drive(s: &mut Session, turn: i8, travel: i8, ticks: usize) {
    s.command(Command::Sticks(Sticks {
        translation: [turn, travel, 0],
        ..Sticks::default()
    }));
    for _ in 0..ticks {
        assert!(s.run().running());
        s.tick();
        let f = &s.run().sim;
        assert_eq!(f.wheel_drive_input(), [turn, travel]);
        assert!(f.has_control() && f.parts_lost == 0);
        assert_eq!(f.stress.damage, 0.);
        assert_eq!(f.stress.permanent, 0.);
        assert!(f.stress.utilization < 1.);
        assert!(f.attachment_loads().all(|joint| joint.damage == 0.));
        assert!(
            f.impact_damage().iter().all(|&d| d == 0),
            "t={} {:?}",
            f.time,
            f.impact_damage()
        );
        assert!(f.right().dot(f.up()).abs() < 0.02);
        assert!(f.direction().dot(f.up()).abs() < 0.02);
    }
}

fn park(s: &mut Session) {
    let start = runway_position(&s.run().sim);
    drive(s, 0, 0, 120);
    let f = &s.run().sim;
    assert_eq!(f.status, Status::Landed);
    assert!(f.surface_velocity().len() < 1e-6);
    let distance = (runway_position(f) - start).len();
    println!("Braked in {distance:.2} m");
    assert!(distance < 4.);
}

#[test]
fn trail_mounts_carry_the_cabin_and_keep_the_hatch_clear() {
    let c = trail();
    assert_eq!(
        c.encode().trim(),
        include_str!("../examples/trail-rover.craft").trim()
    );
    let report = c.check();
    let parts = report.instances();
    let mut s = Session::new(c, Start::Runway).unwrap();
    assert!(s.practice_craft().is_none());
    drive(&mut s, 0, 0, 60);
    let f = &s.run().sim;
    let cabin = f.pilot_slot().unwrap();
    assert_eq!(parts[cabin].part, Part::WrenCabin);
    let hatch = parts[cabin].boarding_hatch().unwrap();
    let door = parts[cabin].point(hatch.threshold)[1];
    let cells = parts.iter().filter(|p| p.part == Part::BrickCell);
    assert_eq!(cells.clone().count(), 4);
    for p in cells {
        assert!((p.center()[1] - door).abs() > 0.5 * (hatch.panel.width + p.height()));
    }

    // Tread centres must straddle the loaded mass on both axes. Measure
    // each joint's actual upward load and elastic motion relative to its parent.
    let center = f.center_and_spin().0;
    let mut corners = [false; 4];
    for (wheel, p) in parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.part == Part::TrailWheel)
    {
        let [x, y, _] = p.center().map(f64::from);
        assert!((x - center.x).abs() > f.center_altitude());
        assert!((y - center.y).abs() > f.center_altitude());
        let corner = usize::from(x > center.x) * 2 + usize::from(y > center.y);
        assert!(!corners[corner]);
        corners[corner] = true;
        let joint = f.attachment_loads().find(|j| j.slots[1] == wheel).unwrap();
        let parent = joint.slots[0];
        assert_eq!(parts[parent].part, Part::BrickCell);
        assert!(joint.force.z > 0.05 * f.mass() * EARTH_G);
        let lift = f.deflection(wheel).unwrap().translation.z
            - f.deflection(parent).unwrap().translation.z;
        println!(
            "Wheel {wheel} supports {:.0} N at its mount, deflection {:.1} um",
            joint.force.z,
            lift * 1e6
        );
        assert!(lift > 0.);
    }
    assert!(corners.into_iter().all(|loaded| loaded));
    s.command(Command::Eva);
    assert!(s.run().sim.can_board());
    s.command(Command::Board);
    assert!(s.run().sim.eva().is_none() && s.run().sim.has_control());
}

#[test]
fn trail_drives_turns_brakes_and_reverses_with_snapshot_and_replay() {
    let mut s = Session::recorded(trail(), Start::Runway).unwrap();
    park(&mut s);
    let f = &s.run().sim;
    assert!(f.has_wheel_drive() && !f.rcs());
    let start = runway_position(f);
    let charge = f.electricity().charge;
    let departure = f.time;
    drive(&mut s, 0, 1, 600);
    let f = &s.run().sim;
    let delta = runway_position(f) - start;
    let used = charge - f.electricity().charge;
    let speed = f.surface_velocity().dot(f.direction());
    println!(
        "{:.1} kg, {:.1} m east in {:.2} s, {speed:.2} m/s, {used:.1} of {charge:.1} kJ used",
        f.mass(),
        delta.x,
        f.time - departure
    );
    assert!(delta.x > 50. && delta.z.abs() < 0.1 && f.time - departure < 10.01);
    assert!((5.9..6.1).contains(&speed));
    assert!(used > 0.5 * f.mass() * speed.powi(2) / 1000. && used < charge);
    assert_eq!(f.throttle, 0.);

    s.command(Command::Suspend(true));
    let mut restored = Session::from_snapshot(&s.snapshot().unwrap()).unwrap();
    for run in [&mut s, &mut restored] {
        run.command(Command::Suspend(false));
        park(run);
        // Start each curve at a jog. A full-lock command from 6 m/s
        // can exceed the tyres' lateral slip allowance.
        for turn in [1, -1] {
            drive(run, 0, 1, 20);
            let right = run.run().sim.right();
            drive(run, turn, 1, 36);
            let f = &run.run().sim;
            let change = f.direction().dot(right);
            let forward = f.surface_velocity().dot(f.direction());
            println!("Steer {turn:+}: heading projection {change:.3}, forward {forward:.2} m/s");
            assert!(f64::from(turn) * change > 0.1 && forward > 1.);
            park(run);
        }
        drive(run, 0, -1, 120);
        let f = &run.run().sim;
        assert!(f.surface_velocity().dot(f.direction()) < -5.);
        park(run);
        run.command(Command::Suspend(true));
    }
    let tape = s.recording().unwrap().encode().unwrap();
    let replay = Recording::decode(&tape).unwrap().resume().unwrap();
    let expected = s.snapshot().unwrap();
    assert!(restored.snapshot().unwrap() == expected);
    assert!(replay.snapshot().unwrap() == expected);
}
