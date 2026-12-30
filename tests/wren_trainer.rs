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
        assert!(f.propeller_output(0).unwrap().shaft_kw > 125.);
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
