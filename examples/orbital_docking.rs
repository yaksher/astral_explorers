//! Record two solo launches, a turn to retrograde, a powered approach
//! and release. Use public pilot commands and readings throughout.
use astral_explorers::{
    craft::Craft,
    flight::{Body, DockState, Hold},
    pilot::{Command, Sticks},
    recording::{Edit, Recording, Session, Start},
};
use std::{fs, path::PathBuf};

fn pulse(error: f64) -> i8 {
    // One tick of the visitor's paired jets changes speed by ~4 mm/s.
    if error.abs() > 0.003 {
        error.signum() as i8
    } else {
        0
    }
}

fn fly() -> Vec<u8> {
    let mut s = Session::recorded(Craft::solar_station(), Start::Orbit(Body::Earth)).unwrap();
    s.command(Command::Dock(DockState::Armed));
    s.command(Command::Suspend(true));
    s.edit(Edit::Name("Solar Laboratory".into())).unwrap();
    s.edit(Edit::Launch {
        name: "Mercury visitor".into(),
        craft: Box::new(Craft::station_visitor()),
        orbit: Some(Body::Earth),
        boarding: false,
    })
    .unwrap();
    s.command(Command::Suspend(false));
    s.command(Command::Dock(DockState::Armed));

    // Adjacent berths on the test orbit point the same way. The new ship
    // is ahead. Face back along the orbit and hold the resulting attitude.
    let p = s.run().sim.port_alignment().unwrap();
    assert!(p.behind() && p.nearby_ship == Some(1));
    println!(
        "Initial gap {:.2} m, tilt {:.2} deg",
        p.gap,
        p.tilt().to_degrees()
    );
    s.command(Command::Hold(Hold::Retrograde));
    let mut previous = [0; 3];
    let mut turned = false;
    for tick in 0..120 * 60 {
        let f = &s.run().sim;
        assert!(f.last_collision.is_none(), "ordinary impact on tick {tick}");
        if f.docked() {
            println!("Captured at tick {tick}, T+{:.2} s", f.time);
            break;
        }
        let p = f.port_alignment().unwrap();
        if !turned && p.tilt().to_degrees() < 2.5 && p.spin < 0.005 {
            s.command(Command::Hold(Hold::Stability));
            turned = true;
        }

        if turned {
            // Close faster at range. Reduce approach speed to 15 cm/s
            // for the last metre and brake both transverse axes.
            let side = |i: usize| pulse(p.lateral[i] + (0.25 * p.offset[i]).clamp(-0.45, 0.45));
            let axial = pulse((0.15 * p.gap).clamp(0.15, 1.5) - p.closing);
            let translation = [side(0), axial, side(1)];
            if translation != previous {
                s.command(Command::Sticks(Sticks {
                    translation,
                    ..Sticks::default()
                }));
                previous = translation;
            }
        }
        s.tick();
    }
    s.command(Command::Sticks(Sticks::default()));
    for _ in 0..300 {
        assert!(s.run().sim.ships().all(|f| f.docked()));
        s.tick();
    }
    assert!(s.run().sim.port_alignment().unwrap().gap < 1e-6);
    s.command(Command::Dock(DockState::Release));
    for _ in 0..120 {
        s.tick();
    }
    assert!(
        s.run()
            .sim
            .ships()
            .all(|f| !f.docked() && f.impact_damage().iter().all(|&d| d == 0))
    );
    assert!(s.run().sim.last_collision.is_none());
    s.command(Command::Suspend(true));
    let tape = s.recording().unwrap().encode().unwrap();
    let replay = Recording::decode(&tape).unwrap().resume().unwrap();
    assert!(replay.snapshot().unwrap() == s.snapshot().unwrap());
    tape
}

fn main() {
    let path = std::env::args_os().nth(1).map_or_else(
        || PathBuf::from("target/orbital-docking.kmr"),
        PathBuf::from,
    );
    fs::write(&path, fly()).unwrap();
    println!("Verified release and replay, wrote {}", path.display());
}

#[test]
fn pilot_two_launches_through_capture_and_release() {
    fly();
}
