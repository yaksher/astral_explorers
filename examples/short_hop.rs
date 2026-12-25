//! Regenerate the civilian short hop from the runway using player controls.
use astral_explorers::{
    craft::Craft,
    flight::{Body, Status},
    pilot::{Command, Sticks},
    recording::{Recording, Session, Start},
};
use std::{fs, path::PathBuf};

fn main() {
    let output = std::env::args_os().nth(1).map_or_else(
        || PathBuf::from("benchmarks/spaceplane/short-hop.kmr"),
        PathBuf::from,
    );
    let craft = Craft::decode(include_str!("ducted-jet.craft")).unwrap();
    let mut live = Session::recorded(craft, Start::Runway).unwrap();
    live.command(Command::Throttle(1.));

    let (mut last, mut previous, mut high) = (0., None, 0_f64);
    let (mut cutoff, mut touch, mut peak_tick) = (None, None, 0);
    for tick in 1..=60 * 40 {
        assert!(live.run().running());
        live.tick();
        let s = &live.run().sim;
        let h = s.altitude();
        let v = s.horizontal_speed();
        let pitch = s.direction().dot(s.up()).clamp(-1., 1.).asin().to_degrees();
        let rate = (pitch - last) * 60.;
        last = pitch;
        assert_ne!(s.status, Status::Crashed);
        assert!(s.impact_damage().iter().all(|&d| d == 0));
        if let Some(fuel) = cutoff {
            assert_eq!(s.fuel_fraction(), fuel);
        }
        if h > high {
            high = h;
            peak_tick = tick;
        }
        if high > 0.6 && h < 0.04 && touch.is_none() {
            let (sn, cs) = (Body::Earth.angular_speed() * s.time).sin_cos();
            let (x, z) = (s.pos.x * cs - s.pos.y * sn, s.pos.z);
            assert!(
                x.abs() < f64::from(astral_explorers::facilities::RUNWAY_HALF_LENGTH)
                    && (z - f64::from(astral_explorers::facilities::RUNWAY_Z)).abs()
                        < f64::from(astral_explorers::facilities::RUNWAY_HALF_WIDTH)
            );
            touch = Some((s.time, x, z, v));
        }
        if s.status == Status::Landed {
            break;
        }
        let target = if touch.is_some() {
            2.46
        } else if high >= 0.05 {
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
            if held != previous {
                live.command(Command::Sticks(Sticks {
                    pitch: match held {
                        Some(b'S') => 1,
                        Some(b'W') => -1,
                        _ => 0,
                    },
                    ..Default::default()
                }));
            }
            if cut {
                live.command(Command::Throttle(0.));
            }
            previous = held;
        }
    }
    let s = &live.run().sim;
    println!(
        "Peak {high:.2} m at tick {peak_tick}; touchdown {touch:?}; roll-out {:.3} s, fuel {:.5}",
        s.time,
        s.fuel_fraction()
    );
    assert!(high > 1. && touch.is_some() && cutoff.is_some());
    assert_eq!(s.status, Status::Landed);
    assert!(s.surface_velocity().len() < 0.05);

    let bytes = live.recording().unwrap().encode().unwrap();
    let mut replay = Recording::decode(&bytes).unwrap().resume().unwrap();
    live.command(Command::Suspend(true));
    replay.command(Command::Suspend(true));
    assert_eq!(live.snapshot().unwrap(), replay.snapshot().unwrap());
    fs::write(&output, bytes).unwrap();
    println!("Verified replay and wrote {}", output.display());
}
