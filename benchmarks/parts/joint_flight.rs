//! Run at the repository root on both sides of a motor change.
//! The optional output file contains length-prefixed full flight states.
use astral_explorers::{
    craft::Craft,
    flight::{Body, DriveStatus, Status},
    pilot::Command,
    recording::{Session, Start},
};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufWriter, Write},
};

fn trace(out: &mut dyn Write, name: &str, craft: Craft, goals: &[(u32, u8)]) {
    let mut session = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
    let mut hash = DefaultHasher::new();
    let mut peak = 0_f64;
    let mut blocked = None;
    for tick in 0..480 {
        for &(id, angle) in goals {
            let goal = match tick {
                0 => Some(angle),
                32 if id == 3 => None,
                64 if id == 3 => Some(angle),
                240 => Some(0),
                _ => continue,
            };
            session.command(Command::Joint { id, goal });
        }
        session.tick();
        let flight = &session.run().sim;
        assert_eq!(flight.status, Status::Flying);
        for joint in flight.joints() {
            peak = peak.max(joint.position);
            if joint.status == DriveStatus::Blocked {
                blocked.get_or_insert(tick + 1);
            }
        }
        let state = bincode::serialize(flight).unwrap();
        state.hash(&mut hash);
        out.write_all(&(state.len() as u64).to_le_bytes()).unwrap();
        out.write_all(&state).unwrap();
    }
    let log = session.recording().unwrap();
    assert_eq!(log.ticks(), 480);
    assert!(peak > 0.);
    let end: Vec<_> = session.run().sim.joints().map(|j| j.position).collect();
    println!(
        "{name} {:016x} peak={peak:.7} block={blocked:?} end={end:?}",
        hash.finish()
    );
}

fn main() {
    let mut out: Box<dyn Write> = match std::env::args_os().nth(1) {
        Some(file) => Box::new(BufWriter::new(fs::File::create_new(file).unwrap())),
        None => Box::new(io::sink()),
    };
    let read = |name| Craft::decode(&fs::read_to_string(name).unwrap()).unwrap();
    trace(
        &mut out,
        "arm",
        read("examples/inspection-arm.craft"),
        &[(1, 100), (2, 100), (3, 48)],
    );
    trace(
        &mut out,
        "blocked",
        read("examples/elbow-fit.craft"),
        &[(1, 100)],
    );
    for (name, code) in [("turn", "~01C1a"), ("fold", "~01C2a"), ("lift", "~01C3a")] {
        let craft = Craft::decode(&format!(
            "KSP7 0 {}{code}{}~02F0a",
            "Ba".repeat(16),
            "Ba".repeat(14)
        ))
        .unwrap();
        trace(&mut out, name, craft, &[(16, 100)]);
    }
    out.flush().unwrap();
}
