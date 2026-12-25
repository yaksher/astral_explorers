//! Paired release measurement of numeric record batches in real KFR files.
//! Use the same collection of actual game captures for both builds.
#[path = "common/thread_clock.rs"]
mod thread_clock;
use astral_explorers::render::RecordedFrame;
use std::{fs, hint::black_box, path::Path};
fn sample(mut run: impl FnMut(), reps: usize) -> (u64, u64) {
    for _ in 0..3 {
        run();
    }
    let mut data = Vec::new();
    for _ in 0..31 {
        let t = thread_clock::thread_ns();
        for _ in 0..reps {
            run();
        }
        data.push((thread_clock::thread_ns() - t) / reps as u64);
    }
    data.sort_unstable();
    (
        data[data.len() / 2],
        data[(95 * data.len()).div_ceil(100) - 1],
    )
}
fn run(path: &Path) {
    let data = fs::read(path).unwrap();
    let loaded = RecordedFrame::load(path).unwrap();
    let decoded = RecordedFrame::decode(&data).unwrap();
    assert_eq!(loaded, decoded);
    assert_eq!(loaded.encode().unwrap(), data);
    let reps = if data.len() > 4 * 1024 * 1024 { 2 } else { 6 };
    let d = sample(
        || {
            black_box(RecordedFrame::decode(black_box(&data)).unwrap());
        },
        reps,
    );
    let l = sample(
        || {
            black_box(RecordedFrame::load(black_box(path)).unwrap());
        },
        reps,
    );
    println!(
        "{},{},{},{},{},{},{},{}",
        path.display(),
        data.len(),
        loaded.vertices.len(),
        loaded.terrain.len(),
        d.0,
        d.1,
        l.0,
        l.1
    );
}
fn main() {
    let paths: Vec<_> = std::env::args_os().skip(1).collect();
    assert!(!paths.is_empty(), "supply actual .kfr captures");
    println!(
        "file,bytes,hull_vertices,terrain_vertices,decode_p50_ns,decode_p95_ns,load_p50_ns,load_p95_ns"
    );
    for p in &paths {
        run(Path::new(p));
    }
}
