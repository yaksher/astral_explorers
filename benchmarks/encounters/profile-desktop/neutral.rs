// Standalone correctness helper. Never run it as the desktop measurement.
use astral_explorers::{
    craft::Craft,
    flight::{Body, Flight, Status},
    pilot::Command,
    recording::{Recording, Session, Start, StrikeSpeed},
};
use std::{
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufWriter, Write},
    path::PathBuf,
};

mod crash_trace {
    // Replaced by an absolute #[path] in the private helper copy.
}

// Same complete tick digest as the original command-line benchmark.
fn digest(flight: &Flight) -> u64 {
    let mut hash = DefaultHasher::new();
    for ship in flight.ships() {
        bincode::serialize(ship).unwrap().hash(&mut hash);
        crash_trace::digest(ship).hash(&mut hash);
    }
    flight.terrain().encode().hash(&mut hash);
    hash.finish()
}

fn row(out: &mut impl Write, tick: u32, f: &Flight) {
    writeln!(
        out,
        "{tick},{:.17},{:?},{:?},{},{},{},{},{},{},{},{:016x},{}",
        f.time,
        f.body,
        f.status,
        f.stages().len(),
        f.under_thrust(),
        f.display_group().instances.len(),
        f.debris().len(),
        f.topology_revision(),
        f.collision_count,
        f.collision_starts().len(),
        digest(f),
        f.terrain().revision()
    )
    .unwrap();
}

fn main() {
    let out = PathBuf::from(env::args_os().nth(1).unwrap());
    let tapes = PathBuf::from(env::args_os().nth(2).unwrap());
    for (case, speed, take) in [
        ("500", Some(StrikeSpeed::Mps500), 181),
        ("250", Some(StrikeSpeed::Mps250), 181),
        ("lune", None, 181),
        ("impact", None, 68),
    ] {
        let mut live = Vec::new();
        let raw = if let Some(speed) = speed {
            let mut s = Session::recorded(Craft::lunar(), Start::SaturnStrike(speed)).unwrap();
            assert!(s.run().paused());
            assert_eq!(s.vessels().len(), 2);
            s.command(Command::Pause);
            assert!(!s.run().paused());
            live.push(digest(&s.run().sim));
            for _ in 0..take {
                s.tick();
                live.push(digest(&s.run().sim));
            }
            s.recording().unwrap().encode().unwrap()
        } else {
            fs::read(tapes.join(format!("{case}.kmr"))).unwrap()
        };
        let tape = Recording::decode(&raw).unwrap();
        assert_eq!(tape.encode().unwrap(), raw);
        assert_eq!(tape.ticks(), if case == "lune" { 123469 } else { take });
        if speed.is_some() {
            fs::write(out.join(format!("{case}.kmr")), &raw).unwrap();
        }
        let mut player = tape.playback().unwrap();
        let mut w = BufWriter::new(fs::File::create(out.join(format!("{case}.csv"))).unwrap());
        writeln!(w, "tick,seconds,body,status,stages,thrust,parts,debris,revision,contacts,starts,state,edits").unwrap();
        let mut time = player.run().sim.time;
        for tick in 0..=take {
            if tick > 0 {
                assert!(player.advance().unwrap());
                assert!(player.run().sim.time > time);
            }
            let f = &player.run().sim;
            time = f.time;
            assert_eq!(player.tick(), tick);
            if speed.is_some() {
                assert_eq!(live[tick as usize], digest(f));
                assert!(!f.encounters.limited);
                assert!(f.ships().all(|s| s.time == time));
                assert!(f.debris().iter().all(|s| s.time == time));
            }
            row(&mut w, tick, f);
        }
        w.flush().unwrap();
        if case == "lune" {
            while player.advance().unwrap() {}
            let f = &player.run().sim;
            assert_eq!((f.body, f.status), (Body::Moon, Status::Landed));
            assert!(f.touchdown_speed < 2. && f.fuel_fraction() > 0. && f.tilt() < 12.);
            println!(
                "landing {:.16} fuel {:.16} tilt {:.16}",
                f.touchdown_speed,
                f.fuel_fraction(),
                f.tilt()
            );
        }
        assert_eq!(player.tick(), tape.ticks());
        assert!(!player.advance().unwrap());
        println!(
            "{case} {} {:.17} {:016x}",
            player.tick(),
            player.run().sim.time,
            digest(&player.run().sim)
        );
    }
}
