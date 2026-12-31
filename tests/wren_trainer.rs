//! Stock Wren Trainer, from the same serialized design used by the hangar.
use astral_explorers::{
    craft::{Craft, Part, WingControl},
    flight::{
        Flight, PanelClearance, PartPose, Status, Vec3,
        wind::{Tunnel, Wind},
    },
    pilot::{Command, Sticks},
    recording::{Recording, Session, Start},
};

fn wren() -> Craft {
    Craft::decode(include_str!("../examples/wren-trainer.craft")).unwrap()
}

#[test]
fn wren_has_clear_controls_and_a_working_port_hatch() {
    let c = wren();
    assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
    let report = c.check();
    let parts = report.instances();
    assert_eq!(parts[0].part, Part::WrenProp);
    assert_eq!(parts[1].part, Part::WrenCabin);
    assert!(parts[0].exposed && !c.stands().enabled());
    let mut moving = 0;
    for i in 0..c.logical_len() {
        if let Some(test) = PanelClearance::check(parts, i) {
            assert_eq!(test, PanelClearance::default(), "control {i}");
            moving += 1;
        }
    }
    assert_eq!(moving, 3);
    assert_eq!(c.struts().len(), 2);
    assert_eq!(c.strut_copies(parts, c.struts()[0]).unwrap(), c.struts());
    let door = parts[1].boarding_hatch().unwrap();
    let door_depth = -parts[1].point(door.threshold)[1];
    for brace in c.struts() {
        let [low, high] = brace.points(parts);
        let wing = parts[brace.slots[1]];
        let panel = wing.wing.unwrap();
        assert_eq!(
            (panel.preset, panel.control),
            (Part::SkyhawkWing, WingControl::Aileron)
        );
        assert!(low.z < 0. && high.z > 0. && high.x.abs() > 2.5);
        assert!(wing.wall_seat()[2] > 0.4);
        // The pilot stands taller than the hatch, so keep the leading
        // edge behind the suited pilot's 38 cm radius even at the root.
        let leading = wing.depth_bounds().0;
        assert!(leading > door_depth + 0.38);
        assert!(-low.y > f64::from(door_depth + door.panel.width * 0.5));
    }
    let mut s = Session::recorded(c, Start::Runway).unwrap();
    let f = &s.run().sim;
    assert_eq!(f.pilot_slot(), Some(1));
    let mass = f.mass();
    let center = f.center_and_spin().0.y;
    let (fore, aft): (Vec<&_>, Vec<&_>) = parts
        .iter()
        .filter(|p| p.part == Part::CaravanGear)
        .partition(|p| f64::from(p.center()[1]) > center);
    assert_eq!((fore.len(), aft.len()), (1, 2));
    let hatch = f.hatch().unwrap();
    assert!(hatch.out.dot(f.right()) < -0.99);
    s.command(Command::Eva);
    let f = &s.run().sim;
    assert!(f.can_board());
    let suit = f.suit().unwrap();
    assert!((f.mass() + suit.mass() - mass).abs() < 1e-7);
    s.command(Command::Board);
    assert!(s.run().sim.eva().is_none());
    assert!((s.run().sim.mass() - mass).abs() < 1e-7);
}

#[test]
fn wren_has_a_restoring_pitch_moment_with_stock_and_low_fuel() {
    let mut tunnel = Tunnel::new(&wren().check()).unwrap();
    for fuel in [1., 0.1] {
        let mut moment = |degrees: f64| {
            let sample = tunnel
                .sample(
                    0,
                    Wind {
                        mach: 0.12,
                        altitude: 0.,
                        gear_down: true,
                        roll: std::f64::consts::FRAC_PI_2,
                        incidence: degrees.to_radians(),
                        fuel,
                        ..Wind::default()
                    },
                )
                .unwrap();
            assert_eq!(sample.stalled, 0);
            sample.pitch
        };
        assert!(moment(2.) > 0. && moment(4.) < 0.);
    }
}

// Project the flexed propeller sweep, tail cap and neutral tail surfaces
// onto the level runway. Use the panel envelope, including skin thickness.
fn clearances(f: &Flight) -> (f64, f64) {
    let up = f.up();
    let vertical = Vec3::new(
        f.right().dot(up),
        f.direction().dot(up),
        f.right().cross(f.direction()).dot(up),
    );
    let origin = f.center_altitude() + f.model_tip_offset().dot(up);
    let vector = |[x, y, z]: [f32; 3]| Vec3::new(x.into(), y.into(), z.into());
    let mut disk = f64::INFINITY;
    let mut tail = f64::INFINITY;
    for (slot, p) in f.display_group().instances.iter().enumerate() {
        let pose = f
            .part_poses()
            .get(slot)
            .copied()
            .unwrap_or(PartPose::IDENTITY);
        let height = |point| origin + pose.point(vector(point)).dot(vertical);
        let axis = |a| pose.direction(vector(p.direction(a)));
        let chord = axis([0., 1., 0.]);
        let rim = |d: f32, r: f64| height(p.point([0., -d, 0.])) - r * chord.cross(vertical).len();
        if let Some(prop) = p.part.spec().prop_installation() {
            disk = rim(prop.depth, 0.5 * prop.diameter_m)
                - f64::from(prop.half) * chord.dot(vertical).abs();
        } else if p.part == Part::TailSpike {
            for &[d, r] in p.hardware().contour(&mut [[0.; 2]; 9]) {
                tail = tail.min(rim(d, f64::from(r)));
            }
        } else if let Some(w) = p.wing.filter(|w| w.control == WingControl::Movable) {
            let skin = axis([1., 0., 0.]).dot(vertical).abs() * w.width() * 0.5;
            let span = axis([0., 0., 1.]).dot(vertical);
            let y = chord.dot(vertical);
            let root = height(p.center()) - span * w.span() * 0.5 - skin;
            let tip = root + span * w.span() - y * w.sweep_offset();
            tail = tail
                .min(root - 0.5 * w.root() * y.abs())
                .min(tip - 0.5 * w.tip() * y.abs());
        }
    }
    assert!(disk.is_finite() && tail.is_finite());
    (disk, tail)
}

fn bank(f: &Flight) -> f64 {
    let up = f.up();
    f.right()
        .dot(up)
        .atan2(f.right().cross(f.direction()).dot(up))
        .to_degrees()
}

#[test]
fn wren_takes_off_before_the_end_of_the_strip_and_climbs() {
    use astral_explorers::facilities::{RUNWAY_HALF_LENGTH, RUNWAY_START, RUNWAY_Z};
    let mut s = Session::recorded(wren(), Start::Runway).unwrap();
    let f = &s.run().sim;
    assert_eq!(f.throttle, 0.);
    assert!(f.altitude() < 0.005);
    assert!((800.0..950.).contains(&f.mass()));
    let fuel = f.propellants(2).unwrap()[0];
    assert!((45.0..65.).contains(&fuel));
    let (mut disk, mut tail) = clearances(f);
    println!(
        "Wet {:.2} kg, fuel {fuel:.2} kg, disk {disk:.3} m, tail {tail:.3} m, pitch {:.2}°",
        f.mass(),
        90. - f.tilt()
    );
    let start = f.time;
    assert_eq!(f.propeller_output(0).unwrap().shaft_kw, 0.);
    s.command(Command::Throttle(1.));
    let mut airborne = false;
    let mut peak_bank = 0_f64;
    for tick in 1..=60 * 60 {
        assert!(s.run().running());
        s.tick();
        let f = &s.run().sim;
        assert_eq!(f.status, Status::Flying);
        assert_eq!(f.parts_lost, 0);
        assert!(!f.sas() && f.crew_strain() == 0.);
        assert_eq!(f.stress.damage, 0.);
        assert!(f.impact_damage().iter().all(|&d| d == 0));
        let shaft_kw = f.propeller_output(0).unwrap().shaft_kw;
        if tick <= 30 {
            // The 140 kW piston engine starts cold. At low Mach its only
            // derating during the 0.20 s exponential rise is air density.
            let elapsed = f.time - start;
            assert!((elapsed - f64::from(tick) / 60.).abs() < 1e-8);
            let air = f.air_data().unwrap();
            assert!(air.mach < 0.24);
            let expected = 140. * (1. - (-elapsed / 0.20).exp()) * (air.density / 1.225).min(1.);
            assert!(
                (shaft_kw - expected).abs() < 1e-6,
                "{elapsed} s: {shaft_kw} kW, expected {expected}"
            );
        }
        if tick >= 30 {
            assert!(shaft_kw > 125.);
        }
        // A panel can flag on the initial 2 mm drop onto the wheels,
        // when vertical motion still dominates the relative airflow.
        assert!(!f.panels_stalled() || f.horizontal_speed() < 2.);
        let track = f.pos.z - f64::from(RUNWAY_Z);
        peak_bank = peak_bank.max(bank(f).abs());
        // Undo Earth rotation before comparing with the strip markers.
        let east = f.pos.rotated(Vec3::Z, f.body.angular_speed() * f.time).x;
        if east <= f64::from(RUNWAY_HALF_LENGTH) {
            let (d, t) = clearances(f);
            disk = disk.min(d);
            tail = tail.min(t);
            assert!(track.abs() < 1.);
        }
        if !airborne && f.altitude() > 0.1 {
            println!(
                "Wheels clear at {:.2} s, {:.2} m/s after {:.1} m",
                f.time,
                f.horizontal_speed(),
                east - f64::from(RUNWAY_START[0])
            );
            assert!(east < f64::from(RUNWAY_HALF_LENGTH) - 75.);
            airborne = true;
        }
        if airborne {
            assert!(!f.panels_stalled() && f.altitude() > 0.1 && f.vertical_speed() > 0.);
        }
        if tick % 1200 == 0 {
            println!(
                "At {:.1} s, {:.1} m clear, {:.1} m/s forward, {:.2} m/s up, bank {:.3}°, cross-track {track:.2} m",
                f.time,
                f.altitude(),
                f.horizontal_speed(),
                f.vertical_speed(),
                bank(f)
            );
        }
    }
    let f = &s.run().sim;
    println!("Runway minima, disk {disk:.3} m and tail {tail:.3} m");
    assert!(disk > 0.2 && tail > 0.2);
    assert!(airborne && f.altitude() > 100. && peak_bank < 3.);
    assert!(f.propellants(2).unwrap()[0] < fuel);
    // Save at partial power. A restored session and a replay of the
    // original controls must agree, including the turning propeller.
    s.command(Command::Throttle(0.5));
    fly(&mut s, Sticks::default(), 30);
    s.command(Command::Suspend(true));
    let mut restored = Session::from_snapshot(&s.snapshot().unwrap()).unwrap();
    for flight in [&mut s, &mut restored] {
        flight.command(Command::Suspend(false));
        fly(flight, Sticks::default(), 30);
        flight.command(Command::Suspend(true));
    }
    let tape = s.recording().unwrap().encode().unwrap();
    let replay = Recording::decode(&tape).unwrap().resume().unwrap();
    let expected = s.snapshot().unwrap();
    assert!(restored.snapshot().unwrap() == expected);
    assert!(replay.snapshot().unwrap() == expected);
}

fn fly(s: &mut Session, sticks: Sticks, ticks: usize) {
    s.command(Command::Sticks(sticks));
    for _ in 0..ticks {
        s.tick();
        let f = &s.run().sim;
        assert_eq!(f.status, Status::Flying);
        assert!(!f.sas() && f.parts_lost == 0);
    }
}

#[test]
fn wren_responds_on_all_axes_and_can_level_the_wings_again() {
    let mut s = Session::recorded(wren(), Start::Runway).unwrap();
    // Allow a few seconds to look around on the runway before pressing Z.
    for _ in 0..180 {
        s.tick();
    }
    s.command(Command::Throttle(1.));
    fly(&mut s, Sticks::default(), 60 * 20);
    assert!(s.run().sim.altitude() > 15.);
    for sign in [-1, 1] {
        let rate = |pitch, yaw, roll| {
            let mut run = s.clone();
            fly(
                &mut run,
                Sticks {
                    pitch,
                    yaw,
                    roll,
                    ..Sticks::default()
                },
                12,
            );
            run.run().sim.angular_velocity() * f64::from(sign)
        };
        assert!(rate(sign, 0, 0).x > 0.1);
        assert!(rate(0, sign, 0).z < -0.01);
        assert!(rate(0, 0, sign).y > 0.2);
        let mut run = s.clone();
        let roll = |roll| Sticks {
            roll,
            ..Sticks::default()
        };
        fly(&mut run, roll(sign), 6);
        fly(&mut run, roll(0), 54);
        let before = bank(&run.run().sim);
        // Tap the opposite key for the same 0.1 s, then allow the
        // rolling motion to settle over the next ten seconds.
        fly(&mut run, roll(-sign), 6);
        fly(&mut run, roll(0), 600);
        let f = &run.run().sim;
        println!(
            "Bank {before:.2}° then {:.2}° after the opposite tap",
            bank(f)
        );
        assert!(before.abs() > 2. && bank(f).abs() < 2.);
        assert!(f.vertical_speed() > 0. && !f.panels_stalled());
    }
}

enum Hop {
    Stock,
    ShortField,
}

// X when the upper-left airspeed first rounds to the cue, plus a reaction delay.
fn short_hop(setup: Hop, idle: u32, delay: u32) -> (Vec<u8>, Vec<u8>) {
    use astral_explorers::{
        facilities::{RUNWAY_HALF_LENGTH, RUNWAY_HALF_WIDTH, RUNWAY_START, RUNWAY_Z},
        flight::{Body, Cue},
    };
    let fixed = |p: Vec3, time: f64| {
        p.normalized()
            .rotated(Vec3::Z, Body::Earth.angular_speed() * time)
            * Body::Earth.radius()
    };
    let end = f64::from(RUNWAY_HALF_LENGTH);
    let in_lane = |p: Vec3| (p.z - f64::from(RUNWAY_Z)).abs() <= f64::from(RUNWAY_HALF_WIDTH);
    let mut c = wren();
    let cue = match setup {
        Hop::Stock => 37.,
        Hop::ShortField => {
            // The editor test makes this same edit via six Shift+A presses.
            c.tilt(4, [0, 0, 6]).unwrap();
            assert!(c.mirror_group(4) && c.struts().len() == 2);
            let report = c.check();
            let parts = report.instances();
            assert_eq!(
                parts.iter().filter(|p| p.part == Part::CaravanGear).count(),
                3
            );
            for i in [4, 5, 6] {
                assert_eq!(
                    PanelClearance::check(parts, i),
                    Some(PanelClearance::default())
                );
            }
            32.
        }
    };
    let mut s = Session::recorded(c, Start::Runway).unwrap();
    for _ in 0..idle {
        s.tick();
    }
    let start = s.run().sim.time;
    s.command(Command::Throttle(1.));
    let (mut cut_tick, mut fuel, mut exit) = (None, None, None);
    let mut touched = false;
    let (mut far_margin, mut side_margin) = (f64::INFINITY, f64::INFINITY);
    let (mut peak, mut rebound, mut disk) = (0_f64, 0_f64, f64::INFINITY);
    for tick in 1..=30 * 60 {
        let prior = &s.run().sim;
        let (across, sink) = (prior.horizontal_speed(), -prior.vertical_speed());
        let previous_time = prior.time;
        let last_touch = prior.touchdown_speed;
        assert!(s.run().running());
        s.tick();
        let f = &s.run().sim;
        assert_ne!(f.status, Status::Crashed);
        assert_eq!(f.parts_lost, 0);
        assert_eq!(f.stress.damage, 0.);
        assert!(f.impact_damage().iter().all(|&d| d == 0));
        assert!(!f.overheated(0) && !f.jammed(0) && !f.blacked_out());
        let p = fixed(f.pos, f.time);
        assert!(in_lane(p));
        if matches!(setup, Hop::ShortField) {
            // Enclose the whole flexed model, including gear and rotor sweep,
            // in a sphere about its current mass centre at every tick.
            let radius = f.model_frame().1.len();
            assert!(p.x.abs() + radius < end);
            far_margin = far_margin.min(end - p.x - radius);
            side_margin = side_margin
                .min(f64::from(RUNWAY_HALF_WIDTH) - (p.z - f64::from(RUNWAY_Z)).abs() - radius);
            assert!(!f.panels_stalled() || f.horizontal_speed() < 2.);
        }
        if p.x.abs() <= end {
            disk = disk.min(clearances(f).0);
        } else if exit.is_none() {
            assert!(touched && p.x > end);
            exit = Some(f.horizontal_speed());
        }
        let h = f.altitude();
        if peak < 0.01 && h >= 0.01 {
            println!(
                "1 cm clear after {:.2} s, {:.1} m",
                f.time - start,
                p.x - f64::from(RUNWAY_START[0])
            );
        }
        peak = peak.max(h);
        // A runway start also touches the wheels. Require a new physical
        // impact after liftoff and use its own position, time and closing speed.
        if peak > 0.1 && !touched && f.touchdown_speed != last_touch {
            let (e, closing) = f
                .events()
                .iter()
                .filter(|e| e.time >= previous_time)
                .find_map(|e| match e.cue {
                    Cue::Impact {
                        part: Part::CaravanGear,
                        other: None,
                        closing,
                        ..
                    } => Some((e, closing)),
                    _ => None,
                })
                .expect("wheel touchdown");
            let wheel = fixed(e.pos, e.time);
            assert!(wheel.x.abs() <= end && in_lane(wheel));
            assert!(f.terrain().paved(e.pos.normalized(), e.time));
            assert!(sink > 0. && closing < 2.5);
            touched = true;
            println!(
                "Wheel at {:.3} s x={:.2} z={:.2}, approach {across:.2} m/s across, {sink:.2} down, closing {closing:.3}",
                e.time - start,
                wheel.x,
                wheel.z
            );
        }
        if touched {
            rebound = rebound.max(h);
        }
        if let Some(remaining) = fuel {
            assert_eq!(f.fuel_fraction(), remaining);
            assert_eq!(f.propeller_output(0).unwrap().shaft_kw, 0.);
        } else {
            let speed = f.air_data().unwrap().speed;
            if speed >= cue - 0.05 && cut_tick.is_none() {
                cut_tick = Some(tick + delay);
            }
            if cut_tick == Some(tick) {
                println!("Idle {idle}, delay {delay}, X at tick {tick}, {speed:.3} m/s");
                fuel = Some(f.fuel_fraction());
                s.command(Command::Throttle(0.));
            }
        }
        if s.run().sim.status == Status::Landed {
            break;
        }
    }
    let f = &s.run().sim;
    assert_eq!(f.status, Status::Landed);
    assert!(f.surface_velocity().len() < 0.05);
    let stop = fixed(f.pos, f.time);
    assert!(peak > 0.15 && rebound < 0.001 && disk > 0.5);
    assert!(fuel.is_some() && touched);
    match setup {
        Hop::Stock => {
            assert!(stop.x > end && !f.terrain().paved(f.up(), f.time));
            println!("Exit {:.2} m/s", exit.unwrap());
        }
        Hop::ShortField => {
            assert!(exit.is_none() && f.terrain().paved(f.up(), f.time));
            assert!(far_margin > 10. && side_margin > 1.);
            println!("Margins {far_margin:.2} m far end, {side_margin:.2} m side");
        }
    }
    println!(
        "Peak {peak:.3} m, rebound {rebound:.6} m, disk {disk:.3} m, stop {:.3} s at x={:.2} z={:.2}",
        f.time - start,
        stop.x,
        stop.z
    );
    s.command(Command::Suspend(true));
    let tape = s.recording().unwrap().encode().unwrap();
    let snapshot = s.snapshot().unwrap();
    let replay = Recording::decode(&tape).unwrap().resume().unwrap();
    assert!(snapshot == replay.snapshot().unwrap());
    (tape, snapshot)
}

#[test]
fn wren_short_hop_touches_down_on_runway_and_stops_beyond_it() {
    short_hop(Hop::Stock, 180, 12);
}

#[test]
#[ignore = "full reaction-delay and wheel-settling sweep"]
fn wren_short_hop_cutoff_window() {
    for idle in [0, 180] {
        for delay in [0, 12, 24, 36] {
            let first = short_hop(Hop::Stock, idle, delay);
            if (idle, delay) == (180, 12) {
                assert!(first == short_hop(Hop::Stock, idle, delay));
            }
        }
    }
}

#[test]
fn wren_short_field_stops_on_the_runway() {
    short_hop(Hop::ShortField, 180, 24);
}

#[test]
#[ignore = "full short-field reaction-delay and wheel-settling sweep"]
fn wren_short_field_cutoff_window() {
    for idle in [0, 180] {
        for delay in [0, 6, 12, 18, 24] {
            short_hop(Hop::ShortField, idle, delay);
        }
    }
}

#[test]
fn wren_hard_nose_strike_releases_the_cabin_and_replays() {
    use astral_explorers::flight::Cue;

    let mut s = Session::recorded(wren(), Start::Runway).unwrap();
    s.command(Command::Throttle(1.));
    for _ in 0..1140 {
        s.tick();
    }
    let f = &s.run().sim;
    assert!(f.altitude() > 10. && f.has_control() && f.parts_lost == 0);
    let mut mass = f.mass();
    let start = f.time;
    s.command(Command::Sticks(Sticks {
        pitch: -1,
        ..Default::default()
    }));
    s.command(Command::Throttle(0.));
    for _ in 0..300 {
        s.tick();
        if s.run().sim.parts_lost != 0 {
            break;
        }
        mass = s.run().sim.mass();
    }
    let f = &s.run().sim;
    assert!(f.events().iter().any(|e| e.time >= start
        && matches!(e.cue,
        Cue::Impact { part: Part::WrenProp, other: None, closing, .. } if closing > 20.)));
    // This design's root is the motor. A single torn seam leaves the
    // cabin and its attached wings together in the released assembly.
    assert_eq!(f.status, Status::Crashed);
    assert_eq!(f.parts_lost, 11);
    assert!(!f.has_control() && f.pilot_slot().is_none());
    assert_eq!(f.impact_damage()[0], 100);
    assert_eq!(f.debris().len(), 1);
    assert_eq!(f.debris()[0].instances()[0].part, Part::WrenCabin);
    assert!((f.mass() + f.debris()[0].mass() - mass).abs() < 1e-5);
    s.command(Command::Suspend(true));
    let tape = s.recording().unwrap().encode().unwrap();
    let replay = Recording::decode(&tape).unwrap().resume().unwrap();
    assert!(s.snapshot().unwrap() == replay.snapshot().unwrap());
}
