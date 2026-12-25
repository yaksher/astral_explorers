use super::MotionStore;
use crate::{
    epoch::Epoch,
    flight::{
        Body, OrbitalState, Vec3,
        mechanism::{FrameKey, Mechanism, Rigid},
    },
};
use std::{fs, path::Path};

const KEY: FrameKey = FrameKey { id: 6, revision: 7 };

fn in_directory(name: &str, test: impl FnOnce(&Path)) {
    let root = std::env::temp_dir().join(format!("astral-explorers-{name}-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    test(&root.join("checkpoints"));
    fs::remove_dir_all(root).unwrap();
}

fn scene(n: u32) -> Mechanism {
    let mut rig = Mechanism::default();
    rig.insert(Rigid::sphere(Vec3::X * f64::from(n), 0.5, 3.).moving(Vec3::Y, Vec3::Z));
    rig
}

fn frame(n: u32) -> OrbitalState {
    OrbitalState {
        primary: Body::Vale,
        epoch: Epoch::new(1_000_000_000_000, n).unwrap(),
        position: Vec3::X * 150_000_000_000.,
        velocity: Vec3::X * 7500.,
    }
}

fn check(store: &MotionStore, generation: u64, n: u32) {
    let mut restored = scene(0);
    let (found, instant) = store.restore(&mut restored).unwrap();
    assert_eq!((found, instant), (generation, frame(n)));
    assert_eq!(
        restored.save_motion(KEY, instant).unwrap(),
        scene(n).save_motion(KEY, frame(n)).unwrap()
    );
}

fn check_rejected(store: &MotionStore) {
    let mut live = scene(42);
    let before = live.save_motion(KEY, frame(42)).unwrap();
    assert!(store.restore(&mut live).is_err());
    assert_eq!(live.save_motion(KEY, frame(42)).unwrap(), before);
}

#[test]
fn t09_crc32_handles_unaligned_words_and_every_tail() {
    // Reference values from zlib.crc32(bytes(range(256))[1:1+n]).
    let data: Vec<_> = (0..=255u8).collect();
    assert_eq!(super::checksum(&[]), 0);
    assert_eq!(super::checksum(&data), 0x29058c73);
    assert_eq!(super::checksum(b"123456789"), 0xcbf43926);
    for (n, answer) in (8..=16).zip([
        0x3fca88c5, 0x40efab9e, 0x2520577b, 0x8222bee6, 0x925fc655, 0xb720698d, 0xa6041d7e,
        0xf5a6aa3a, 0x094c80f1,
    ]) {
        assert_eq!(super::checksum(&data[1..1 + n]), answer);
    }
}

#[test]
fn t09_crc32_matches_independent_bitwise_reference_for_lengths_and_alignments() {
    fn reference(data: &[u8]) -> u32 {
        let mut crc = u32::MAX;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let polynomial = if crc & 1 != 0 { 0xedb8_8320 } else { 0 };
                crc = (crc >> 1) ^ polynomial;
            }
        }
        !crc
    }
    let mut seed = 1u32;
    let data: Vec<_> = (0..1_048_592)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        })
        .collect();
    for offset in 0..16 {
        for len in (0..=256).chain([1023, 1024, 1025, 4095, 4096, 4097, 1_048_576]) {
            let bytes = &data[offset..offset + len];
            assert_eq!(
                super::checksum(bytes),
                reference(bytes),
                "offset={offset} len={len}"
            );
        }
    }
}

#[test]
#[ignore = "release timing for a paired track checkpoint"]
fn checksum_timing() {
    let data = crate::flight::road::Road::paired().checkpoint().unwrap();
    let mut times = Vec::with_capacity(10_000);
    for _ in 0..10_000 {
        let start = std::time::Instant::now();
        std::hint::black_box(super::checksum(std::hint::black_box(&data)));
        times.push(start.elapsed().as_nanos());
    }
    times.sort_unstable();
    eprintln!(
        "{} bytes, CRC p50/p95/p99 {}/{}/{} ns",
        data.len(),
        times[5000],
        times[9500],
        times[9900]
    );
}

#[test]
fn t09_reopen_uses_the_last_publication_and_excludes_competing_writers() {
    in_directory("reopen", |dir| {
        let mut store = MotionStore::open(dir, KEY).unwrap();
        check_rejected(&store);
        assert!(MotionStore::open(dir, KEY).is_err());
        // Rewinding simulation time still publishes a newer generation.
        for (generation, n) in [(1, 8), (2, 9), (3, 5)] {
            assert_eq!(store.publish(&scene(n), frame(n)).unwrap(), generation);
        }
        let mut invalid = frame(6);
        invalid.position.x = f64::NAN;
        assert!(store.publish(&scene(6), invalid).is_err());
        drop(store);
        let other = FrameKey { revision: 8, ..KEY };
        let mut incompatible = MotionStore::open(dir, other).unwrap();
        check_rejected(&incompatible);
        assert!(incompatible.publish(&scene(7), frame(7)).is_err());
        drop(incompatible);
        check(&MotionStore::open(dir, KEY).unwrap(), 3, 5);
    });
}

#[test]
fn t09_unpublished_data_is_invisible_even_if_complete() {
    in_directory("pending", |dir| {
        let mut store = MotionStore::open(dir, KEY).unwrap();
        store.publish(&scene(1), frame(1)).unwrap();
        store.publish(&scene(2), frame(2)).unwrap();
        drop(store);
        let pending = dir.join("pending.kms");
        fs::rename(dir.join("0.kms"), &pending).unwrap();
        let mut store = MotionStore::open(dir, KEY).unwrap();
        check(&store, 1, 1);
        // Fail a write between validating the candidate and renaming it.
        fs::remove_file(&pending).unwrap();
        fs::create_dir(&pending).unwrap();
        assert!(store.publish(&scene(3), frame(3)).is_err());
        check(&store, 1, 1);
        fs::remove_dir(&pending).unwrap();
        fs::write(&pending, b"KMS").unwrap();
        assert_eq!(store.publish(&scene(4), frame(4)).unwrap(), 2);
        check(&store, 2, 4);
    });
}

#[test]
fn t09_damaged_newest_slot_can_be_replaced_without_losing_the_good_record() {
    in_directory("fallback", |dir| {
        let mut store = MotionStore::open(dir, KEY).unwrap();
        store.publish(&scene(1), frame(1)).unwrap();
        store.publish(&scene(2), frame(2)).unwrap();
        drop(store);

        // Flip a mantissa bit. The resulting velocity still passes finite checks.
        let newest = dir.join("0.kms");
        let mut bytes = fs::read(&newest).unwrap();
        let offset = bytes
            .windows(8)
            .position(|b| b == 7500_f64.to_le_bytes())
            .unwrap();
        bytes[offset] ^= 1;
        fs::write(&newest, bytes).unwrap();

        let mut store = MotionStore::open(dir, KEY).unwrap();
        check(&store, 1, 1);
        let replacement = store.publish(&scene(3), frame(3)).unwrap();
        check(&store, replacement, 3);
        drop(store);
        fs::write(newest, b"KMS").unwrap();
        check(&MotionStore::open(dir, KEY).unwrap(), 1, 1);
        fs::write(dir.join("1.kms"), b"KMS").unwrap();
        check_rejected(&MotionStore::open(dir, KEY).unwrap());
    });
}

#[test]
fn t09_variable_records_are_bounded_and_validate_both_generations() {
    in_directory("variable", |dir| {
        let mut store = super::CheckpointStore::open(dir).unwrap();
        let validate = |bytes: &[u8]| {
            if bytes.starts_with(b"A") {
                Ok(())
            } else {
                Err(std::io::ErrorKind::InvalidData.into())
            }
        };
        let read = |b: &[u8]| Ok(b.to_vec());
        assert_eq!(store.publish(8, b"A", validate).unwrap(), 1);
        assert_eq!(store.publish(8, b"Amber123", validate).unwrap(), 2);
        assert_eq!(store.restore(8, read).unwrap(), (2, b"Amber123".to_vec()));
        assert!(store.restore(7, read).is_err());
        assert!(store.restore(usize::MAX, read).is_err());
        assert!(store.publish(7, b"A", validate).is_err());
        assert!(store.publish(8, b"Amber1234", validate).is_err());
        assert!(store.publish(8, b"B", validate).is_err());
        // A complete file with a different schema cannot be replaced
        // through a reader that understands only the candidate.
        assert!(
            store
                .publish(8, b"A", |b| {
                    if b == b"A" {
                        Ok(())
                    } else {
                        Err(std::io::ErrorKind::InvalidData.into())
                    }
                })
                .is_err()
        );
        assert_eq!(store.restore(8, read).unwrap(), (2, b"Amber123".to_vec()));
        let mut bytes = fs::read(dir.join("0.kms")).unwrap();
        bytes.pop();
        fs::write(dir.join("0.kms"), bytes).unwrap();
        assert_eq!(store.restore(8, read).unwrap(), (1, b"A".to_vec()));
        assert_eq!(store.publish(8, b"Again", validate).unwrap(), 2);
        drop(store);
        let next = super::CheckpointStore::open(dir).unwrap();
        assert_eq!(next.restore(8, read).unwrap(), (2, b"Again".to_vec()));
    });
}
