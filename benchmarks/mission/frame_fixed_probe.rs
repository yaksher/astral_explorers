mod after;
mod before;
mod checkpoint;
mod thread_clock;
use std::{fs, hint::black_box};
fn bench(mut run: impl FnMut(), reps: usize) -> (u64, u64) {
    for _ in 0..3 {
        run();
    }
    let mut v = Vec::new();
    for _ in 0..15 {
        let t = thread_clock::thread_ns();
        for _ in 0..reps {
            run();
        }
        v.push((thread_clock::thread_ns() - t) / reps as u64);
    }
    v.sort_unstable();
    (v[7], v[14])
}
fn main() {
    for file in std::env::args().skip(1) {
        let data = fs::read(&file).unwrap();
        let b = before::RecordedFrame::decode(&data).unwrap();
        let a = after::RecordedFrame::decode(&data).unwrap();
        assert_eq!(b.encode().unwrap(), data);
        assert_eq!(a.encode().unwrap(), data);
        println!(
            "fixture {file}, bytes {}, fields vertices {} indices {} terrain {} pixels {}",
            data.len(),
            b.vertices.len(),
            b.indices.len(),
            b.terrain.len(),
            b.albedo.len() + b.thumbnail_pixels.len()
        );
        let reps = if data.len() > 4 * 1024 * 1024 { 2 } else { 6 };
        for i in 0..5 {
            let mut a = || {
                black_box(after::RecordedFrame::decode(black_box(&data)).unwrap());
            };
            let mut b = || {
                black_box(before::RecordedFrame::decode(black_box(&data)).unwrap());
            };
            let (x, y) = if i % 2 == 0 {
                (bench(&mut b, reps), bench(&mut a, reps))
            } else {
                let y = bench(&mut a, reps);
                let x = bench(&mut b, reps);
                (x, y)
            };
            println!("{i} {} {} {} {}", x.0, x.1, y.0, y.1);
        }
    }
}
