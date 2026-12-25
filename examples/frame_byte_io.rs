//! Paired headless diagnostic for existing civilian KFR capture data.
use astral_explorers::render::{ALBEDO_BYTES, RecordedFrame, THUMBNAIL_BYTES};
use std::{fs, hint::black_box, path::Path, time::Instant};
#[path = "common/thread_clock.rs"]
mod thread_clock;
use thread_clock::thread_ns;

const BATCHES: usize = 31;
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
        "frame_byte_io,{name},{count},{},{},{},{}",
        cpu[BATCHES / 2],
        cpu[p95],
        wall[BATCHES / 2],
        wall[p95]
    );
}

fn run(name: &str, frame: RecordedFrame, dir: &Path, expected: Option<&[u8]>) {
    let bytes = frame.encode().unwrap();
    if let Some(expected) = expected {
        assert_eq!(bytes, expected);
    }
    let path = dir.join(format!("{name}.kfr"));
    fs::write(&path, &bytes).unwrap();
    assert_eq!(RecordedFrame::decode(&bytes).unwrap(), frame);
    assert_eq!(RecordedFrame::load(&path).unwrap(), frame);
    println!(
        "frame_byte_size,{name},{},{},{}",
        bytes.len(),
        frame.albedo.len(),
        frame.thumbnail_pixels.len()
    );
    let repeats = if bytes.len() < 2 * 1024 * 1024 { 4 } else { 1 };
    sample(&format!("{name}_encode"), repeats, || {
        black_box(black_box(&frame).encode().unwrap());
    });
    sample(&format!("{name}_decode"), repeats, || {
        black_box(RecordedFrame::decode(black_box(&bytes)).unwrap());
    });
    sample(&format!("{name}_load"), repeats, || {
        black_box(RecordedFrame::load(black_box(&path)).unwrap());
    });
}

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    assert_eq!(args.len(), 3, "Expected STOCK.kfr PARCEL.kfr OUTPUT_DIR");
    let dir = Path::new(&args[2]);
    fs::create_dir_all(dir).unwrap();
    let stock = fs::read(&args[0]).unwrap();
    let parcel = fs::read(&args[1]).unwrap();
    run(
        "stock",
        RecordedFrame::decode(&stock).unwrap(),
        dir,
        Some(&stock),
    );
    run(
        "parcel",
        RecordedFrame::decode(&parcel).unwrap(),
        dir,
        Some(&parcel),
    );
    for (name, thumbnails, albedo) in [
        ("thumb8", 8, 0),
        ("thumb32", 32, 0),
        ("albedo8_thumb32", 32, 8),
    ] {
        let mut frame = RecordedFrame::decode(&parcel).unwrap();
        assert!(!frame.thumbnail_pixels.is_empty());
        assert!(frame.thumbnail_pixels.len() <= thumbnails * THUMBNAIL_BYTES);
        let page = frame.thumbnail_pixels[..THUMBNAIL_BYTES].to_vec();
        // Preserve every active descriptor/page of the real frame. Extend
        // its data arrays using existing civilian RGBA bytes. Additional
        // pages are valid, unreferenced stress data, not extra draw calls.
        while frame.thumbnail_pixels.len() < thumbnails * THUMBNAIL_BYTES {
            frame.thumbnail_pixels.extend_from_slice(&page);
        }
        assert!(frame.albedo.is_empty());
        while frame.albedo.len() < albedo * ALBEDO_BYTES {
            frame.albedo.extend_from_slice(&page);
        }
        run(name, frame, dir, None);
    }
}
