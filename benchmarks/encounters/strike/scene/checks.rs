use astral_explorers::{
    pilot::Command,
    recording::{Recording, Session, Start, StrikeSpeed},
};
use std::io::Write;

#[test]
fn compare_parked() {
    let mut out = std::fs::File::create("parity.csv").unwrap();
    writeln!(
        out,
        "speed_mps,steps,time_s,dt_s,reference,live,physical,starts,hits,debris,lost,edits,mass_kg"
    )
    .unwrap();
    for speed in [StrikeSpeed::Mps500, StrikeSpeed::Mps250] {
        let v = speed.metres_per_second();
        let ship = Craft::lunar();
        let mut reference = Flight::try_new(&ship).unwrap();
        parked(&mut reference, &ship, f64::from(v)).unwrap();
        let mut live = Session::recorded(ship, Start::SaturnStrike(speed)).unwrap();
        assert!(live.run().paused());
        assert_eq!(live.vessels().len(), 2);
        let mut opening = live.checkpoint();
        let mut same_input = Session::new(Craft::lunar(), Start::SaturnStrike(speed)).unwrap();
        same_input.command(Command::Suspend(true));
        opening.command(Command::Suspend(true));
        let mut restored = Session::from_snapshot(&opening.snapshot().unwrap()).unwrap();
        assert!(same_input.snapshot().unwrap() == opening.snapshot().unwrap());
        assert!(restored.snapshot().unwrap() == opening.snapshot().unwrap());
        restored.command(Command::Suspend(false));
        opening.command(Command::Suspend(false));
        assert_eq!(digest(&opening.run().sim), digest(&restored.run().sim));
        let mut previous = reference.time;
        let mut digests = Vec::new();
        for step in 0..=181 {
            if step == 1 {
                live.command(Command::Pause);
                restored.command(Command::Pause);
            }
            if step != 0 {
                reference.step(DT);
                live.tick();
                restored.tick();
                assert!(reference.time > previous);
            }
            let flight = &live.run().sim;
            let digest_ref = digest(&reference);
            let digest_live = digest(flight);
            assert_eq!(flight.time, reference.time);
            assert!(!flight.encounters.limited);
            assert!(flight.debris().iter().all(|d| d.time == flight.time));
            assert!(flight.ships().all(|s| s.time == flight.time));
            assert_eq!(flight.ships().count(), reference.ships().count());
            assert_eq!(flight.debris().len(), reference.debris().len());
            for (a, b) in flight.ships().zip(reference.ships()) {
                assert!(bincode::serialize(a).unwrap() == bincode::serialize(b).unwrap());
                assert_eq!(a.collision_starts(), b.collision_starts());
                assert_eq!(crash_trace::digest(a), crash_trace::digest(b));
            }
            assert_eq!(flight.terrain().encode(), reference.terrain().encode());
            assert_eq!(digest_ref, digest_live, "speed={v} step={step}");
            if step == 0 {
                // Command::Suspend clears steering. At rest the only changed
                // serialized bit is negated zero yaw in Flight::steer.
                let mut neutral = reference.clone();
                neutral.steer(0., 0., 0.);
                assert_eq!(digest(&neutral), digest(&restored.run().sim));
                let old = bincode::serialize(&reference).unwrap();
                let new = bincode::serialize(&restored.run().sim).unwrap();
                assert_eq!(old.len(), new.len());
                let delta: Vec<_> = old.iter().zip(new).filter(|(a, b)| **a != *b).collect();
                assert_eq!(delta, vec![(&0u8, 128)]);
            } else {
                assert_eq!(digest(&restored.run().sim), digest_live);
            }
            digests.push(digest_ref);
            let mass = flight.ships().map(Flight::mass).sum::<f64>()
                + flight.debris().iter().map(|d| d.mass()).sum::<f64>();
            writeln!(out, "{v},{step},{:.17},{:.17},{digest_ref:016x},{digest_live:016x},{:016x},{},{},{},{},{},{mass:.6}",
                flight.time, flight.time - previous, crash_trace::digest(flight), flight.collision_starts().len(),
                flight.collision_count, flight.debris().len(), flight.parts_lost, flight.terrain().revision()).unwrap();
            if step == 1 || step == 33 {
                let mut copy = live.checkpoint();
                copy.command(Command::Suspend(true));
                restored = Session::from_snapshot(&copy.snapshot().unwrap()).unwrap();
                assert!(restored.snapshot().unwrap() == copy.snapshot().unwrap());
                restored.command(Command::Suspend(false));
            }
            previous = reference.time;
        }
        let bytes = live.recording().unwrap().encode().unwrap();
        std::fs::write(format!("strike-{v}.kmr"), &bytes).unwrap();
        let tape = Recording::decode(&bytes).unwrap();
        let mut replay = tape.playback().unwrap();
        let mut expected = Session::new(Craft::lunar(), Start::SaturnStrike(speed)).unwrap();
        expected.command(Command::Pause);
        assert_eq!(digest(&replay.run().sim), digests[0]);
        while replay.advance().unwrap() {
            expected.tick();
            assert_eq!(digest(&replay.run().sim), digests[replay.tick() as usize]);
            assert_eq!(digest(&expected.run().sim), digests[replay.tick() as usize]);
        }
        assert_eq!(replay.tick(), 181);
        assert_eq!(digest(&replay.run().sim), digest(&live.run().sim));
        eprintln!("speed={v} matched 182 states");
    }
}
