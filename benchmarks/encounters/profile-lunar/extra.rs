// Untimed tests linked against the inspected release library.
use astral_explorers::flight::{Approach, LunarApproach};

fn compare_ships(a: &Flight, b: &Flight) {
    assert_eq!(a.ships().count(), b.ships().count());
    for (left, right) in a.ships().zip(b.ships()) {
        assert!(bincode::serialize(left).unwrap() == bincode::serialize(right).unwrap());
        assert!(
            bincode::serialize(left.collision_starts()).unwrap()
                == bincode::serialize(right.collision_starts()).unwrap()
        );
    }
    assert!(a.terrain().encode() == b.terrain().encode());
    assert_eq!(digest(a), digest(b));
}

fn difference(a: &Flight, b: &Flight) -> Vec<(usize, u8, u8)> {
    let (a, b) = (
        bincode::serialize(a).unwrap(),
        bincode::serialize(b).unwrap(),
    );
    assert_eq!(a.len(), b.len());
    a.into_iter()
        .zip(b)
        .enumerate()
        .filter_map(|(i, (x, y))| (x != y).then_some((i, x, y)))
        .collect()
}

fn restored(session: &Session, out: &std::path::Path, label: &str) -> Session {
    let mut snapshot = session.checkpoint();
    snapshot.command(Command::Suspend(true));
    let bytes = snapshot.snapshot().unwrap();
    assert_eq!(&bytes[4..8], &453u32.to_le_bytes());
    fs::write(out.join(format!("{label}.kss")), &bytes).unwrap();
    let mut recovered = Session::from_snapshot(&bytes).unwrap();
    assert!(recovered.snapshot().unwrap() == bytes);
    snapshot.command(Command::Suspend(false));
    recovered.command(Command::Suspend(false));
    let initial = &session.run().sim;
    let loaded = &recovered.run().sim;
    compare_ships(&snapshot.run().sim, loaded);
    let mut steer = initial.clone();
    steer.steer(0., 0., 0.);
    compare_ships(&steer, loaded);
    let mut minus_zero = initial.clone();
    minus_zero.steer(0., -0., 0.);
    let changes = difference(initial, loaded);
    if label == "pair-preset" {
        assert!(changes.is_empty());
    } else {
        compare_ships(&minus_zero, initial);
        assert_eq!(changes.len(), 1);
        assert_eq!((changes[0].1, changes[0].2), (0, 128));
    }
    assert!(initial.ships().all(|s| s.collision_starts().is_empty()));
    println!(
        "checkpoint {label} before {:016x} suspended {:016x} restored {:016x} steer_only {:016x} bytes {changes:?} ships {}",
        digest(initial),
        digest(&snapshot.run().sim),
        digest(loaded),
        digest(&steer),
        initial.ships().count()
    );
    recovered
}

fn observe(label: &str, i: u32, stop: bool, f: &Flight) {
    assert!(!f.encounters.limited);
    assert!(f.ships().all(|s| s.time == f.time));
    assert!(f.debris().iter().all(|d| d.time == f.time));
    println!(
        "events {label} {i} {:.17} {stop} {:016x} {:?}",
        f.time,
        digest(f),
        f.collision_starts()
    );
}

fn collisions(out: &std::path::Path) {
    for (label, speed) in [("500", StrikeSpeed::Mps500), ("250", StrikeSpeed::Mps250)] {
        let mut s = Session::recorded(Craft::lunar(), Start::SaturnStrike(speed)).unwrap();
        assert!(s.run().paused());
        let mut copy = restored(&s, out, label);
        s.command(Command::Pause);
        copy.command(Command::Pause);
        for i in 0..181 {
            let stop = s.tick();
            assert_eq!(stop, copy.tick());
            observe(label, i, stop, &s.run().sim);
            compare_ships(&s.run().sim, &copy.run().sim);
        }
    }
    for (label, angle) in [
        ("ground-normal", LunarApproach::Vertical),
        ("ground-oblique", LunarApproach::Angled),
    ] {
        let mut s = Session::recorded(LunarApproach::craft(), Start::LunarImpact(angle)).unwrap();
        let mut copy = restored(&s, out, label);
        copy.command(Command::Pause);
        for tick in 1..=4 {
            let start = s.run().sim.time;
            assert!(s.run().can_step_paused());
            s.command(Command::Pause);
            let stopped = s.tick();
            s.command(Command::Pause);
            assert_eq!(stopped, copy.tick());
            let f = &s.run().sim;
            observe(label, tick, stopped, f);
            assert_eq!(stopped, tick == 1);
            compare_ships(f, &copy.run().sim);
            let stats = f.encounters;
            let total = f.mass() + f.debris().iter().map(|d| d.mass()).sum::<f64>();
            assert_eq!(total, 1050.);
            println!(
                "{label},{tick},{start},{},{},{stopped},{:?},{},{},{total},{},{},{},{},{},{}",
                start + 1. / 60.,
                f.time,
                f.status,
                f.terrain().revision(),
                f.debris().len(),
                stats.batches,
                stats.trials,
                stats.casts,
                stats.refinements,
                stats.candidates,
                stats.limited
            );
            let bytes = s.recording().unwrap().encode().unwrap();
            let replay = Recording::decode(&bytes).unwrap().resume().unwrap();
            assert_eq!(digest(f), digest(&replay.run().sim));
            fs::write(
                out.join(format!("{label}-{tick}.bin")),
                bincode::serialize(f).unwrap(),
            )
            .unwrap();
            if tick == 4 {
                fs::write(out.join(format!("{label}.kmr")), bytes).unwrap();
            }
        }
    }

    let mut s = Session::recorded(
        Craft::rcs_trainer(),
        Start::Rendezvous(Craft::rcs_target(), Approach::Hypervelocity),
    )
    .unwrap();
    let mut direct = Flight::try_new(&Craft::rcs_trainer()).unwrap();
    direct
        .rendezvous_test(&Craft::rcs_target(), Approach::Hypervelocity)
        .unwrap();
    let mut resumed = None;
    for i in 0..490 {
        if i == 479 {
            assert_eq!(s.run().sim.collision_count, 0);
            resumed = Some(restored(&s, out, "pair-preset"));
        }
        let start = s.run().sim.time;
        let stopped = s.tick();
        let f = &s.run().sim;
        observe("pair-preset", i, stopped, f);
        if let Some(copy) = &mut resumed {
            assert_eq!(copy.tick(), stopped);
            compare_ships(f, &copy.run().sim);
        }
        direct.step(1. / 60.);
        let changes = difference(&direct, f);
        if i < 479 {
            let mut steer = direct.clone();
            steer.steer(0., 0., 0.);
            assert_eq!(changes.len(), 1);
            assert_eq!((changes[0].1, changes[0].2), (0, 128));
            compare_ships(&steer, f);
            if i == 0 {
                println!("precontact bytes {changes:?}");
            }
        } else {
            compare_ships(&direct, f);
        }
        let f = &direct;
        let mut hash = DefaultHasher::new();
        hash.write(&bincode::serialize(f).unwrap());
        let w = f.encounters;
        println!(
            "pair-preset,{i},{start},{},{},{:?},{},{},{},{},{},{},{},{},{},{:016x},",
            start + 1. / 60.,
            f.time,
            f.status,
            w.limited,
            f.ships().count() + f.debris().len(),
            f.collision_starts().len(),
            f.collision_count,
            w.trials,
            w.casts,
            w.refinements,
            w.candidates,
            w.coupled_steps,
            hash.finish()
        );
    }
    assert!(s.run().sim.collision_count > 0);
    let tape = s.recording().unwrap().encode().unwrap();
    fs::write(out.join("pair-preset.kmr"), &tape).unwrap();
    let replay = Recording::decode(&tape).unwrap().resume().unwrap();
    assert_eq!(digest(&s.run().sim), digest(&replay.run().sim));
}
