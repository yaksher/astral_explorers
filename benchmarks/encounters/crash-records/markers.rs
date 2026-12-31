//! Call on the writer immediately after a completed step, before any clone or next request.
//! The parent module is examples/saturn_crash.rs, including its original digest.
use super::{crash_trace, digest};
use astral_explorers::flight::{EncounterStats, Flight};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
};

fn without_counts(flight: &Flight) -> u64 {
    let mut hash = DefaultHasher::new();
    for ship in flight.ships() {
        let mut copy = ship.clone();
        assert!(bincode::serialize(ship).unwrap() == bincode::serialize(&copy).unwrap());
        let work = ship.encounters;
        // Keep the physical quantities and the limit flag. Only integer
        // work counters are allowed to differ in the secondary comparison.
        copy.encounters = EncounterStats {
            coupled_peak_force: work.coupled_peak_force,
            coupled_peak_ratio: work.coupled_peak_ratio,
            release: work.release,
            limited: work.limited,
            ..Default::default()
        };
        bincode::serialize(&copy).unwrap().hash(&mut hash);
        // A clone drops the transient start batch.
        crash_trace::digest(ship).hash(&mut hash);
    }
    flight.terrain().encode().hash(&mut hash);
    hash.finish()
}

pub fn write(out: &mut impl Write, tick: usize, before: f64, flight: &Flight) {
    if tick == 0 {
        writeln!(out, "tick,start_s,end_s,state,without_counts,starts_hash,events_hash,starts,first_s,last_s,first_closing_m_s,reversals,limited").unwrap();
    }
    let mut starts = DefaultHasher::new();
    let mut events = DefaultHasher::new();
    let mut reversals = 0;
    for ship in flight.ships() {
        assert_eq!(ship.time, flight.time);
        let batch = ship.collision_starts();
        for c in batch {
            assert!(c.time >= before && c.time <= flight.time);
        }
        reversals += batch.windows(2).filter(|p| p[1].time < p[0].time).count();
        bincode::serialize(batch).unwrap().hash(&mut starts);
        bincode::serialize(ship.events()).unwrap().hash(&mut events);
    }
    let root = flight.collision_starts();
    let first = root.first();
    let number = |value: Option<f64>| value.map(|v| v.to_string()).unwrap_or_default();
    writeln!(
        out,
        "{tick},{before},{},{:016x},{:016x},{:016x},{:016x},{},{},{},{},{reversals},{}",
        flight.time,
        digest(flight),
        without_counts(flight),
        starts.finish(),
        events.finish(),
        root.len(),
        number(first.map(|c| c.time)),
        number(root.last().map(|c| c.time)),
        number(first.map(|c| c.closing_speed)),
        flight.encounters.limited,
    ).unwrap();
}
