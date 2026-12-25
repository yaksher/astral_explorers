// Pure neutral renderer matching benchmark; no stock/dynamics/control data.
#[path = "../src/visual_seams.rs"]
mod visual_seams;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    hint::black_box,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    time::Instant,
};
struct Count;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size(), Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, old: Layout, size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(size, Relaxed);
        unsafe { System.realloc(ptr, old, size) }
    }
}
#[global_allocator]
static A: Count = Count;

fn frame(scratch: &mut visual_seams::Scratch, n: usize, gap: bool) -> usize {
    scratch.clear();
    for slot in 0..n {
        let upper = -(slot as f32) * (if gap { 1.1 } else { 1. });
        scratch.register(
            slot,
            slot * 10,
            slot * 10 + 10,
            [[0., upper - 1., 0.], [0., upper, 0.]],
            [[0., -1., 0.], [0., 1., 0.]],
            [0.5; 2],
        );
    }
    scratch.solve();
    scratch
        .spans()
        .iter()
        .map(|span| {
            black_box((span.slot, span.first, span.end));
            usize::from(span.flags.lower) + usize::from(span.flags.upper)
        })
        .sum()
}

fn main() {
    for n in [2, 16, 128, 1024] {
        let mut scratch = visual_seams::Scratch::default();
        let count = if n >= 1024 { 60 } else { 300 };
        let mut samples = vec![0u64; count];
        for i in 0..16 {
            let hit = frame(&mut scratch, n, i % 2 == 0);
            assert_eq!(hit, if i % 2 == 0 { 0 } else { 2 * (n - 1) });
        }
        ALLOCS.store(0, Relaxed);
        BYTES.store(0, Relaxed);
        for (i, sample) in samples.iter_mut().enumerate() {
            let now = Instant::now();
            let hit = black_box(frame(&mut scratch, n, i % 2 == 0));
            *sample = now.elapsed().as_nanos() as u64;
            assert_eq!(hit, if i % 2 == 0 { 0 } else { 2 * (n - 1) });
        }
        let (alloc, bytes) = (ALLOCS.load(Relaxed), BYTES.load(Relaxed));
        assert_eq!((alloc, bytes), (0, 0), "warm visual matcher allocated");
        samples.sort_unstable();
        println!(
            "{} decorative spans, {} alternating gap/match rebuilds: p50 {:.3} µs p95 {:.3} µs, allocations={} bytes={}",
            n,
            count,
            samples[count / 2] as f64 / 1000.,
            samples[(count * 95 / 100).min(count - 1)] as f64 / 1000.,
            alloc,
            bytes
        );
    }
}
