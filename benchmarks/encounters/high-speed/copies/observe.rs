//! Process-wide calls in each live advance, reusable flight and debris copy.
//! Keep this binary separate from the plain clocks.
#[path = "common/copy_cases.rs"]
mod cases;
#[path = "common/copy_counter.rs"]
mod counter;
#[path = "common/crash_trace.rs"]
mod crash_trace;
use astral_explorers::flight::Flight;
use std::{
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
    io::{BufWriter, Write},
};

use counter::count;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mut c = cases::Case::new(&args[0], args[1].parse().unwrap(), args[2].parse().unwrap());
    let mut out = BufWriter::new(File::create_new(&args[3]).unwrap());
    let mut dst = c.flight.clone();
    let mut debris = c.flight.debris().to_vec();
    println!(
        "step,start_s,end_s,trials,refinements,casts,coupled,hits,lost,debris,edits,status,altitude_m,surface_mps,digest,step_calls,step_bytes,flight_calls,flight_bytes,debris_calls,debris_bytes"
    );
    for i in 0..c.steps {
        let start = c.flight.time;
        let (calls, bytes) = count(|| c.advance(i));
        c.check(start);
        let f = &c.flight;
        let (fc, fb) = count(|| dst.clone_from(black_box(f)));
        let (dc, db) = count(|| black_box(f.debris()).clone_into(&mut debris));

        // Workspace::clone_from intentionally clears transient contact starts.
        // Compare persistent state and write the source starts separately.
        let encode = |root: &Flight| bincode::serialize(&root.ships().collect::<Vec<_>>()).unwrap();
        let ships = encode(f);
        assert!(ships == encode(&dst));
        assert!(bincode::serialize(f.debris()).unwrap() == bincode::serialize(&debris).unwrap());
        let terrain = f.terrain().encode();
        assert!(terrain == dst.terrain().encode());
        let starts = f.ships().map(Flight::collision_starts).collect::<Vec<_>>();
        bincode::serialize_into(&mut out, &(ships, starts, terrain)).unwrap();
        let state = digest(f);
        let w = f.encounters;
        println!(
            "{i},{start},{},{},{},{},{},{},{},{},{},{:?},{},{},{state:016x},{calls},{bytes},{fc},{fb},{dc},{db}",
            f.time,
            w.trials,
            w.refinements,
            w.casts,
            w.coupled_steps,
            f.collision_count,
            f.parts_lost,
            f.debris().len(),
            f.terrain().revision(),
            f.status,
            f.altitude(),
            f.surface_velocity().len()
        );
    }
    out.flush().unwrap();
}

// build.sh appends digest() from the pinned saturn_crash example.
