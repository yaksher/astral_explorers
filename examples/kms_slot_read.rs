//! Actual KMS rotating-slot reads for suspended civilian fleet data.
use astral_explorers::{
    checkpoint::CheckpointStore,
    craft::Craft,
    flight::Body,
    pilot::Command,
    recording::{Edit, MAX_SNAPSHOT_BYTES, Session, Start},
};
use std::{fs, hint::black_box, io, path::Path, time::Instant};
#[path = "common/thread_clock.rs"]
mod thread_clock;
use thread_clock::thread_ns;

const BATCHES: usize = 31;
const MAGIC: &[u8; 4] = b"KMW\x02";
const LIMIT: usize = MAX_SNAPSHOT_BYTES + MAGIC.len();

fn sample(name: &str, count: usize, mut run: impl FnMut()) {
    for _ in 0..count {
        run();
    }
    let mut cpu = [0_u64; BATCHES];
    let mut wall = [0_u128; BATCHES];
    for i in 0..BATCHES {
        let start = thread_ns();
        let elapsed = Instant::now();
        for _ in 0..count {
            run();
        }
        wall[i] = elapsed.elapsed().as_nanos() / count as u128;
        cpu[i] = (thread_ns() - start) / count as u64;
    }
    cpu.sort_unstable();
    wall.sort_unstable();
    let p95 = (95 * BATCHES).div_ceil(100) - 1;
    println!(
        "kms_slot_read,{name},{count},{},{},{},{}",
        cpu[BATCHES / 2],
        cpu[p95],
        wall[BATCHES / 2],
        wall[p95]
    );
}

fn decode_world(bytes: &[u8]) -> io::Result<Session> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid persistent world");
    let data = bytes.strip_prefix(MAGIC).ok_or_else(invalid)?;
    let session = Session::from_snapshot(data).map_err(|_| invalid())?;
    if session.practice_craft().is_some() || !session.run().sim.can_edit_fleet() {
        return Err(invalid());
    }
    Ok(session)
}

fn benchmark(name: &str, session: &Session, dir: &Path, output: &Path) {
    let snapshot = session.snapshot().unwrap();
    let mut payload = MAGIC.to_vec();
    payload.extend_from_slice(&snapshot);
    assert_eq!(
        decode_world(&payload).unwrap().snapshot().unwrap(),
        snapshot
    );
    let path = dir.join(name);
    let mut store = CheckpointStore::open(&path).unwrap();
    let validate = |bytes: &[u8]| decode_world(bytes).map(drop);
    assert_eq!(store.publish(LIMIT, &payload, validate).unwrap(), 1);
    assert_eq!(store.publish(LIMIT, &payload, validate).unwrap(), 2);
    drop(store);
    println!(
        "kms_slot_read_size,{name},{},{}",
        session.vessels().len(),
        payload.len()
    );

    for (parity, generation) in [("even", 2), ("odd", 3)] {
        if generation == 3 {
            let mut store = CheckpointStore::open_existing(&path).unwrap();
            assert_eq!(
                store.publish(LIMIT, &payload, validate).unwrap(),
                generation
            );
        }
        // The generic storage cost includes the same lock/open and both
        // file/checksum validations, with only a trivial consumer.
        let count = if payload.len() < 200_000 { 8 } else { 1 };
        sample(&format!("{name}_{parity}_storage"), count, || {
            let store = CheckpointStore::open_existing(&path).unwrap();
            assert_eq!(
                store
                    .restore(LIMIT, |bytes| Ok(black_box(bytes.len())))
                    .unwrap(),
                (generation, payload.len())
            );
        });
        sample(&format!("{name}_{parity}_restore"), 1, || {
            let store = CheckpointStore::open_existing(&path).unwrap();
            let (n, value) = store.restore(LIMIT, decode_world).unwrap();
            assert_eq!(n, generation);
            black_box(value);
        });
        let store = CheckpointStore::open_existing(&path).unwrap();
        let (n, restored) = store.restore(LIMIT, decode_world).unwrap();
        assert_eq!(n, generation);
        assert_eq!(restored.snapshot().unwrap(), snapshot);
        assert_eq!(
            store.restore(LIMIT, |bytes| Ok(bytes.to_vec())).unwrap(),
            (generation, payload.clone())
        );
        drop(store);
        for slot in ["0.kms", "1.kms"] {
            fs::copy(
                path.join(slot),
                output.join(format!("{name}-{parity}-{slot}")),
            )
            .unwrap();
        }
    }
    fs::write(output.join(format!("{name}.kss")), snapshot).unwrap();
}

fn main() {
    let output = std::env::args_os().nth(1).expect("Expected OUTPUT_DIR");
    let output = Path::new(&output);
    fs::create_dir_all(output).unwrap();
    let dir = std::env::temp_dir().join(format!("astral-kms-slot-read-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let pod = Craft::decode("KSP7 0 Aa").unwrap();
    let mut session = Session::new(Craft::default(), Start::Orbit(Body::Vale)).unwrap();
    session.command(Command::Suspend(true));
    let bodies: Vec<_> = Body::ALL
        .into_iter()
        .filter(|body| *body != Body::Solis)
        .collect();
    for (name, count) in [
        ("single", 1),
        ("pods128", 128),
        ("pods512", 512),
        ("pods2048", 2048),
    ] {
        for i in session.vessels().len()..count {
            session
                .edit(Edit::Launch {
                    craft: Box::new(pod.clone()),
                    orbit: Some(bodies[i % bodies.len()]),
                    boarding: false,
                    name: format!("Craft {i}"),
                })
                .unwrap();
        }
        assert_eq!(session.vessels().len(), count);
        benchmark(name, &session, &dir, output);
    }
    fs::remove_dir_all(dir).unwrap();
}
