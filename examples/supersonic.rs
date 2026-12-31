//! Fly the stock Spear Mach 2 from the runway with a single pitch-up input.
//! Use --cruise or --high-cruise to level off near 7.7 or 15 km.
//! Append --cycle to coast to Mach 0.75 and accelerate back to Mach 2.
//! An optional final path saves the verified inputs.
use astral_explorers::{
    craft::Craft,
    flight::{AeroProbe, Flight, Gear, Hold, Status},
    pilot::{Command, Sticks},
    recording::{Recording, Session, Start},
};
use std::{fs, path::PathBuf};

#[derive(Clone, Copy)]
struct LevelOff {
    earliest_s: u32,
    release_tilt: f64,
    expected_height: f64,
}

const CRUISE: LevelOff = LevelOff {
    earliest_s: 0,
    release_tilt: 89.5,
    expected_height: 7_700.,
};
const HIGH_CRUISE: LevelOff = LevelOff {
    earliest_s: 150,
    release_tilt: 88.5,
    expected_height: 15_000.,
};

fn climb(rotation: f64, release: f64, earliest_s: u32) -> Session {
    let craft = Craft::decode(include_str!("sonic-jet.craft")).unwrap();
    assert_eq!(Craft::decode(&craft.encode()).unwrap(), craft);
    let mut flight = Session::recorded(craft, Start::Runway).unwrap();
    assert_eq!(flight.run().sim.gear(), Gear::Deployed);
    flight.command(Command::Hold(Hold::Stability));
    flight.command(Command::Throttle(1.));

    let (mut pull, mut neutral) = (None, None);
    let (mut sonic, mut twice, mut sustained) = (None, None, 0);
    let (mut load, mut pressure, mut nose, mut frame) = (0_f64, 0_f64, 0_f64, 0_f64);
    for tick in 1..=60 * earliest_s.max(140) {
        assert!(flight.run().running());
        flight.tick();
        let s = &flight.run().sim;
        assert_ne!(s.status, Status::Crashed);
        assert!(!s.blacked_out() && s.crew_strain() == 0.);
        assert!(s.impact_damage().iter().all(|&d| d == 0));
        assert_eq!(s.heat_damage(), 0.);
        assert_eq!(s.stress.damage, 0.);
        let air = s.air_data().unwrap();
        load = load.max(s.load_g);
        pressure = pressure.max(air.pressure);
        nose = nose.max(s.part_heat(0).unwrap().kelvin);
        frame = frame.max(s.stress.utilization);

        if air.mach >= 1. {
            sonic.get_or_insert(s.time);
        }
        if air.mach >= 2. {
            twice.get_or_insert(s.time);
            sustained += 1;
            if sustained >= 5 * 60 && tick >= earliest_s * 60 {
                break;
            }
        } else {
            sustained = 0;
        }
        let pitch = s.direction().dot(s.up()).clamp(-1., 1.).asin().to_degrees();
        if neutral.is_some() && s.gear() == Gear::Deployed && s.altitude() > 30. {
            flight.command(Command::Gear);
        } else if pull.is_none() && s.horizontal_speed() >= rotation {
            pull = Some(tick);
            flight.command(Command::Sticks(Sticks {
                pitch: 1,
                ..Default::default()
            }));
        } else if pull.is_some() && neutral.is_none() && pitch >= release {
            neutral = Some(tick);
            flight.command(Command::Sticks(Sticks::default()));
        }
    }
    let s = &flight.run().sim;
    assert_eq!(s.status, Status::Flying);
    assert_eq!(s.hold(), Hold::Stability);
    assert_eq!(s.gear(), Gear::Stowed);
    assert!(sustained >= 5 * 60 && s.vertical_speed() > 0.);
    assert!(frame < 1. && s.fuel_fraction() > 0.);
    println!(
        "{rotation} m/s to {release} deg, S ticks {} to {}, Mach 1 at {:.2} s, Mach 2 at {:.2} s",
        pull.unwrap(),
        neutral.unwrap(),
        sonic.unwrap(),
        twice.unwrap()
    );
    println!(
        "After {:.2} s at {:.0} m ASL, {:.1}% fuel left. Peaks {load:.2} g, {:.1} kPa, {nose:.1} K nose, {:.1}% yield.",
        s.time,
        s.center_altitude(),
        100. * s.fuel_fraction(),
        pressure / 1000.,
        frame * 100.
    );
    flight
}

// Remain at full throttle. Fly the same fine W command as the pilot
// and let Stability hold the new heading after the stick is released.
fn cruise(live: &mut Session, level: LevelOff) {
    let down = Sticks {
        pitch: -1,
        ..Default::default()
    }
    .fine_steering();
    live.command(Command::Sticks(down));
    let mut release = None;
    let (mut low, mut high, mut rate) = (f64::INFINITY, 0_f64, 0_f64);
    let (mut slow, mut fast) = (f64::INFINITY, 0_f64);
    let (mut peak, mut load) = (0_f64, 0_f64);
    let mut pressure = 0_f64;
    let mut start_fuel = None;
    for tick in 1..=70 * 60 {
        assert!(live.run().running());
        live.tick();
        let f = &live.run().sim;
        assert_eq!(f.hold(), Hold::Stability);
        assert_eq!(f.status, Status::Flying);
        assert!(f.crew_strain() == 0. && !f.blacked_out());
        assert_eq!(f.heat_damage(), 0.);
        assert_eq!(f.stress.damage, 0.);
        peak = peak.max(f.stress.utilization);
        load = load.max(f.load_g);
        let air = f.air_data().unwrap();
        assert!(air.mach > 2.);
        // Allow ten seconds for the push-over and settling, then measure
        // sixty seconds of hands-off flight in the actual atmosphere.
        if tick >= 600 {
            let h = f.center_altitude();
            low = low.min(h);
            high = high.max(h);
            rate = rate.max(f.vertical_speed().abs());
            slow = slow.min(air.mach);
            fast = fast.max(air.mach);
            pressure = pressure.max(air.pressure);
            start_fuel.get_or_insert_with(|| f.fuel_fraction());
        }
        if release.is_none() && f.tilt() >= level.release_tilt {
            release = Some(f.time);
            live.command(Command::Sticks(Sticks::default()));
        }
    }
    let fuel = live.run().sim.fuel_fraction() * 100.;
    let used = 100. * start_fuel.unwrap() - fuel;
    println!(
        "Fine W released at {:.2} s. Level-off peaks {load:.2} g and {:.1}% yield.",
        release.unwrap(),
        100. * peak
    );
    println!(
        "60 s cruise at Mach {slow:.3} to {fast:.3}, {low:.0} to {high:.0} m ASL. Peak vertical speed {rate:.1} m/s, {fuel:.1}% fuel remaining."
    );
    println!(
        "Cruise peak dynamic pressure {:.1} kPa, {used:.1}% of launch fuel used in that minute.",
        pressure * 0.001
    );
    assert!(peak < 1. && pressure > 0. && used > 0. && fuel > 0.);
    assert!(low > level.expected_height - 500. && high < level.expected_height + 500.);
    assert!(high - low < 150. && rate < 7.);
}

// Use drag area so a falling dynamic pressure cannot hide a jump.
fn mach_and_drag_area(probe: &mut AeroProbe, flight: &Flight) -> (f64, f64) {
    let sample = probe.sample(flight);
    let air = sample.air.unwrap();
    let drag = sample
        .loads()
        .map(|s| -s.drag.dot(sample.along))
        .sum::<f64>();
    let area = drag / air.pressure;
    assert!(area.is_finite() && area > 0.);
    (air.mach, area)
}

// Keep the pitch hold engaged. Test the pressure shift in both directions
// at changing lift, fuel mass and hinge angles, without imposing a trim.
fn power_cycle(live: &mut Session) {
    let mut probe = AeroProbe::default();
    for powered in [false, true] {
        let start = &live.run().sim;
        let (time, fuel) = (start.time, start.fuel_fraction());
        let (mut peak_mach, first) = mach_and_drag_area(&mut probe, start);
        let (mut peak, mut previous) = (first, first);
        let mut sonic = None;
        let (mut jump, mut rotation, mut load, mut frame) = (0_f64, 0_f64, 0_f64, 0_f64);
        live.command(Command::Throttle(if powered { 1. } else { 0. }));
        loop {
            assert!(live.run().running());
            live.tick();
            let f = &live.run().sim;
            assert!(f.time - time < 150., "failed to reach the target Mach");
            assert_eq!(f.status, Status::Flying);
            assert_eq!(f.hold(), Hold::Stability);
            assert_eq!(f.under_thrust(), powered);
            assert!(f.crew_strain() == 0. && !f.blacked_out());
            assert!(f.heat_damage() == 0. && f.stress.damage == 0.);
            load = load.max(f.load_g);
            frame = frame.max(f.stress.utilization);
            rotation = rotation.max(f.angular_velocity().len());

            let (mach, area) = mach_and_drag_area(&mut probe, f);
            jump = jump.max((area - previous).abs());
            previous = area;
            if area > peak {
                peak = area;
                peak_mach = mach;
            }
            if (mach >= 1.) == powered {
                sonic.get_or_insert(f.time - time);
            }
            if (powered && mach >= 2.) || (!powered && mach <= 0.75) {
                break;
            }
        }
        let f = &live.run().sim;
        let phase = if powered {
            "Full throttle"
        } else {
            "Power off"
        };
        println!(
            "{phase}, Mach 1 after {:.2} s, target after {:.2} s. Peaks {load:.2} g, {:.1}% yield, {rotation:.5} rad/s. {:.1}% fuel left.",
            sonic.unwrap(),
            f.time - time,
            100. * frame,
            100. * f.fuel_fraction()
        );
        println!("Peak D/q {peak:.4} m² at Mach {peak_mach:.3}, largest step {jump:.6} m².");
        // This swept aircraft must have a distinct drag rise on each pass.
        assert!((1.2..1.65).contains(&peak_mach) && peak > 1.1 * first.max(previous));
        assert!(frame < 1. && load < 5. && rotation < 0.02 && jump < 0.005);
        assert!(f.fuel_fraction() > 0.);
        if powered {
            assert!(f.fuel_fraction() < fuel);
        } else {
            assert_eq!(f.fuel_fraction(), fuel);
        }
    }
}

fn verify(level: Option<LevelOff>, cycle: bool) -> Vec<u8> {
    let mut live = climb(95., 11., level.map_or(0, |l| l.earliest_s));
    if let Some(target) = level.or(cycle.then_some(CRUISE)) {
        cruise(&mut live, target);
    }
    if cycle {
        power_cycle(&mut live);
    }
    let bytes = live.recording().unwrap().encode().unwrap();
    let mut replay = Recording::decode(&bytes).unwrap().resume().unwrap();
    live.command(Command::Suspend(true));
    replay.command(Command::Suspend(true));
    assert_eq!(live.snapshot().unwrap(), replay.snapshot().unwrap());
    bytes
}

fn main() {
    let mut args = std::env::args_os().skip(1).peekable();
    let level = if args.next_if(|arg| arg == "--high-cruise").is_some() {
        Some(HIGH_CRUISE)
    } else {
        args.next_if(|arg| arg == "--cruise").map(|_| CRUISE)
    };
    let cycle = args.next_if(|arg| arg == "--cycle").is_some();
    let bytes = verify(level, cycle);
    println!("Replay matched the live flight.");
    if let Some(path) = args.next() {
        fs::write(PathBuf::from(path), bytes).unwrap();
    }
}

#[test]
fn runway_to_mach_two_replays_exactly() {
    verify(None, false);
}

#[test]
fn fine_steering_pilot_cruise_replays_exactly() {
    verify(Some(CRUISE), false);
}

#[test]
fn high_cruise_replays_exactly() {
    verify(Some(HIGH_CRUISE), false);
}

#[test]
#[ignore = "two cruise, power-off and reacceleration recordings"]
fn cross_mach_one_in_both_directions() {
    for level in [CRUISE, HIGH_CRUISE] {
        verify(Some(level), true);
    }
}

#[test]
#[ignore = "two 90 second runway climbs"]
fn swift_gear_speed_at_ninety_seconds() {
    let release = 11.;
    // The five-second Mach 2 hold can finish before the comparison.
    let flight = climb(95., release, 90);
    let mut up = flight.recording().unwrap().playback().unwrap();
    // Playback dispatches the release on reaching the pitch cue. With a
    // cold engine the pilot can still be pulling at five seconds.
    while 90. - up.run().sim.tilt() < release {
        assert!(up.advance().unwrap());
    }
    let mut down = up.branch();
    // Releasing the stick again on a copy must leave the pilot and
    // aircraft unchanged. Neither trajectory gets an extra command.
    let mut neutral = up.run().clone();
    neutral.command(Command::Sticks(Sticks::default()));
    let expected = bincode::serialize(&neutral).unwrap();
    for branch in [up.run(), down.run()] {
        assert_eq!(branch.sim.gear(), Gear::Deployed);
        assert!(
            bincode::serialize(branch).unwrap() == expected,
            "expected neutral controls at tick {}",
            up.tick()
        );
    }
    for _ in up.tick()..90 * 60 {
        assert!(up.advance().unwrap());
        assert!(down.run().running());
        down.tick();
    }
    assert_eq!(up.run().sim.gear(), Gear::Stowed);
    assert_eq!(down.run().sim.gear(), Gear::Deployed);
    assert_eq!(up.run().sim.time, down.run().sim.time);
    let fast = up.run().sim.air_data().unwrap().mach;
    let slow = down.run().sim.air_data().unwrap().mach;
    println!("At 90 s, Mach {fast:.3} wheels up and Mach {slow:.3} wheels down.");
    assert!(fast > 2. && slow > 1. && fast - slow > 0.4);
}

#[test]
#[ignore = "branch the powered climb for opposite roll inputs at four speeds"]
fn bank_through_the_sound_barrier() {
    let flight = climb(95., 11., 0);
    let mut playback = flight.recording().unwrap().playback().unwrap();
    for mach in [0.6, 1., 1.5, 2.] {
        while playback.run().sim.air_data().unwrap().mach < mach {
            assert!(playback.advance().unwrap());
        }
        let start = &playback.run().sim;
        let right = start.right();
        // Project into the plane perpendicular to the initial heading.
        // This excludes most of the pitch change as the climb continues.
        let tangent = start.direction().cross(right);
        let bank = |roll| {
            let mut branch = playback.branch();
            branch.command(Command::Sticks(Sticks {
                roll,
                ..Default::default()
            }));
            let mut deflection = 0_f64;
            for tick in 0..198 {
                if tick == 18 {
                    branch.command(Command::Sticks(Sticks::default()));
                }
                branch.tick();
                let f = &branch.run().sim;
                assert_eq!(f.status, Status::Flying);
                assert_eq!(f.hold(), Hold::Stability);
                assert!(f.stress.utilization < 1. && f.stress.damage == 0.);
                assert_eq!(f.crew_strain(), 0.);
                assert_eq!(f.heat_damage(), 0.);
                for surface in f.control_surfaces().filter(|s| s.aileron) {
                    deflection = deflection.max(surface.angle.abs());
                }
            }
            assert!(deflection > 0.);
            let f = &branch.run().sim;
            assert!(f.angular_velocity().y.abs() < 0.01);
            let wing = f.right();
            wing.dot(tangent).atan2(wing.dot(right)).to_degrees()
        };
        let [left, right] = [-1, 1].map(bank);
        println!("Mach {mach:.1}, bank after release {left:.2} and {right:.2} deg");
        assert!(left < -2. && right > 2.);
        assert!((left + right).abs() < 0.1);
    }
}

#[test]
#[ignore = "twelve full runway climbs"]
fn rotation_envelope() {
    for speed in [75., 85., 95., 105.] {
        for pitch in [10., 11., 12.] {
            climb(speed, pitch, 0);
        }
    }
}
