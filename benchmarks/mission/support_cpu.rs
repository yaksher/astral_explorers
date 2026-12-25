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

fn check_recording(bytes: &[u8]) -> std::io::Result<()> {
    Recording::decode(bytes)
        .map(drop)
        .map_err(std::io::Error::other)
}

#[test]
#[ignore = "paired release timings for rotating checkpoint I/O"]
fn checkpoint_io_profile() {
    let road = Road::paired().checkpoint().unwrap();
    let mut session = Session::recorded(Craft::default(), Start::Pad).unwrap();
    session.command(Command::Suspend(true));
    for n in 0..8192 {
        session.command(Command::Throttle(f64::from(n % 2)));
    }
    let long = session.recording().unwrap().encode().unwrap();
    for n in 8192..131072 {
        session.command(Command::Throttle(f64::from(n % 2)));
    }
    let large = session.recording().unwrap().encode().unwrap();
    println!(
        "checkpoint_io_sizes,track={},long={},large={}",
        road.len(),
        long.len(),
        large.len()
    );
    let dir = std::env::temp_dir().join(format!("astral-checkpoint-io-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let out = std::env::var_os("ASTRAL_SUPPORT_BENCH_OUT").map(std::path::PathBuf::from);
    if let Some(out) = &out {
        fs::create_dir_all(out).unwrap();
        for (name, bytes) in [
            ("track.bin", &road),
            ("long.kmr", &long),
            ("large.kmr", &large),
        ] {
            fs::write(out.join(name), bytes).unwrap();
        }
    }
    // Actual track and recording validators; large_io isolates the storage
    // envelope with a complete byte comparison (same real KMR payload).
    for (name, data) in [
        ("track", &road),
        ("long", &long),
        ("large", &large),
        ("large_io", &large),
    ] {
        let validate = |bytes: &[u8]| match name {
            "track" => check_road(bytes),
            "large_io" => {
                if bytes == data {
                    Ok(())
                } else {
                    Err(std::io::ErrorKind::InvalidData.into())
                }
            }
            _ => check_recording(bytes),
        };
        let family = dir.join(name);
        let mut store = CheckpointStore::open(&family).unwrap();
        store.publish(data.len(), data, validate).unwrap();
        store.publish(data.len(), data, validate).unwrap();
        measure(&format!("{name}_publish"), 1, || {
            store.publish(data.len(), data, validate).unwrap();
        });
        measure(&format!("{name}_restore"), 1, || {
            store.restore(data.len(), validate).unwrap();
        });
        if let Some(out) = &out {
            for slot in ["0.kms", "1.kms"] {
                fs::copy(family.join(slot), out.join(format!("{name}-{slot}"))).unwrap();
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
