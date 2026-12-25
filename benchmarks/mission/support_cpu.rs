//! Thread-CPU and wall timing for actual support operations; no rendering,
//! time integration, mutation of a flight model or filesystem benchmark
//! claims outside this local temporary-store workload.
use super::{CheckpointStore, checksum};
use crate::{
    craft::Craft,
    flight::road::Road,
    pilot::Command,
    recording::{Recording, Session, Start},
    thread_clock::thread_ns,
};
use std::{fs, hint::black_box, path::Path, time::Instant};

const BATCHES: usize = 31;

fn measure(name: &str, count: usize, mut run: impl FnMut()) {
    let mut cpu = Vec::with_capacity(BATCHES);
    let mut wall = Vec::with_capacity(BATCHES);
    for _ in 0..count {
        run();
    }
    for _ in 0..BATCHES {
        let begin = thread_ns();
        let wall_begin = Instant::now();
        for _ in 0..count {
            run();
        }
        wall.push(wall_begin.elapsed().as_nanos() / count as u128);
        cpu.push(u128::from(thread_ns() - begin) / count as u128);
    }
    cpu.sort_unstable();
    wall.sort_unstable();
    println!(
        "support_cpu,{name},{count},{},{},{},{}",
        cpu[BATCHES / 2],
        cpu[(95 * BATCHES).div_ceil(100) - 1],
        wall[BATCHES / 2],
        wall[(95 * BATCHES).div_ceil(100) - 1],
    );
}

fn check_road(bytes: &[u8]) -> std::io::Result<()> {
    Road::from_checkpoint(bytes)
        .map(drop)
        .map_err(|e| std::io::Error::other(format!("{e:?}")))
}

#[test]
#[ignore = "paired release timings for ordinary support operations"]
fn support_cpu_profile() {
    // Actual paired-track checkpoint and a regular parked stock craft.
    let road = Road::paired().checkpoint().unwrap();
    let mut session = Session::recorded(Craft::default(), Start::Pad).unwrap();
    session.command(Command::Suspend(true));
    let mut view = session.run().clone();
    let small = session.recording().unwrap().encode().unwrap();
    // Controlled long input-log shape: repeated ordinary throttle edges
    // while parked, no artificial checksum padding or time integration.
    // This is a stress workload, not a typical mission trace.
    for n in 0..8192 {
        session.command(Command::Throttle(f64::from(n % 2)));
    }
    let tape = session.recording().unwrap();
    let long = tape.encode().unwrap();
    println!(
        "support_sizes,track={},short={},long={}",
        road.len(),
        small.len(),
        long.len()
    );

    measure("snapshot", 128, || {
        view.clone_from(black_box(session.run()))
    });
    measure("crc_track", 128, || {
        black_box(checksum(black_box(&road)));
    });
    measure("crc_long", 16, || {
        black_box(checksum(black_box(&long)));
    });
    measure("record_encode_long", 16, || {
        black_box(black_box(tape).encode().unwrap());
    });
    measure("record_decode_long", 16, || {
        black_box(Recording::decode(black_box(&long)).unwrap());
    });
    measure("record_decode_short", 128, || {
        black_box(Recording::decode(black_box(&small)).unwrap());
    });

    let dir = std::env::temp_dir().join(format!("astral-support-profile-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut store = CheckpointStore::open(&dir).unwrap();
    store.publish(road.len(), &road, check_road).unwrap();
    store.publish(road.len(), &road, check_road).unwrap();
    measure("track_restore", 16, || {
        let (_, restored) = store
            .restore(road.len(), |bytes| {
                check_road(bytes)?;
                Ok(bytes.to_vec())
            })
            .unwrap();
        assert_eq!(restored, road);
    });
    measure("track_publish", 1, || {
        store.publish(road.len(), &road, check_road).unwrap();
    });

    if let Some(out) = std::env::var_os("ASTRAL_SUPPORT_BENCH_OUT") {
        let out = Path::new(&out);
        fs::create_dir_all(out).unwrap();
        fs::write(out.join("track.bin"), &road).unwrap();
        fs::write(out.join("short.kmr"), &small).unwrap();
        fs::write(out.join("long.kmr"), &long).unwrap();
        for slot in ["0.kms", "1.kms"] {
            fs::copy(dir.join(slot), out.join(slot)).unwrap();
        }
    }
    drop(store);
    fs::remove_dir_all(dir).unwrap();
}
