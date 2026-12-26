//! Standalone, neutral formatting/allocator receipt; no catalogue or scene.
//! rustc --edition=2024 --test tools/bench_catalogue_badge.rs -o /tmp/badge-tests
//! rustc --edition=2024 -O tools/bench_catalogue_badge.rs -o /tmp/badge-bench
#[path = "../src/editor/catalogue/badge_text.rs"]
mod badge_text;

#[cfg(not(test))]
mod bench {
    use super::badge_text::BadgeText;
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        hint::black_box,
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
        time::Instant,
    };

    struct Count;
    static ALLOCS: AtomicUsize = AtomicUsize::new(0);
    static REALLOCS: AtomicUsize = AtomicUsize::new(0);
    static BYTES: AtomicUsize = AtomicUsize::new(0);
    // This allocator is confined to the standalone, single-threaded
    // benchmark executable, never the game. All requests are forwarded
    // unchanged to System; only counters are added.
    #[global_allocator]
    static GLOBAL: Count = Count;
    unsafe impl GlobalAlloc for Count {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(layout.size(), Relaxed);
            // SAFETY: the caller supplies the original allocation layout.
            unsafe { System.alloc(layout) }
        }
        unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
            // SAFETY: unchanged pointer/layout from the caller.
            unsafe { System.dealloc(p, layout) }
        }
        unsafe fn realloc(&self, p: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            REALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(new_size, Relaxed);
            // SAFETY: unchanged pointer/layout/size from the caller.
            unsafe { System.realloc(p, layout, new_size) }
        }
    }

    const N: usize = 20_000;
    const PAIRS: usize = 9;

    // Arbitrary synthetic decimal strings, not catalogue data.
    fn labels(i: usize) -> (f32, f32) {
        let i = black_box(i);
        ((i % 10_000) as f32 / 1000., (i % 731) as f32 / 100.)
    }
    fn baseline(i: usize) -> String {
        let (a, b) = labels(i);
        if i % 2 == 0 {
            format!("{a}m")
        } else {
            format!("{a}/{b}m")
        }
    }
    fn candidate(i: usize) -> BadgeText {
        let (a, b) = labels(i);
        if i % 2 == 0 {
            BadgeText::format(format_args!("{a}m"))
        } else {
            BadgeText::format(format_args!("{a}/{b}m"))
        }
    }

    fn consume(text: &str, hash: u64) -> u64 {
        black_box(text)
            .bytes()
            .fold(hash, |h, b| h.wrapping_mul(1099511628211) ^ u64::from(b))
    }
    fn snapshot() -> [usize; 3] {
        [
            ALLOCS.load(Relaxed),
            REALLOCS.load(Relaxed),
            BYTES.load(Relaxed),
        ]
    }

    fn run(inline: bool) -> ([usize; 3], u128, u64) {
        let before = snapshot();
        let begin = Instant::now();
        let mut hash = 0xcbf29ce484222325;
        for i in 0..N {
            hash = if inline {
                consume(candidate(i).as_str(), hash)
            } else {
                consume(&baseline(i), hash)
            }
        }
        let elapsed = begin.elapsed().as_nanos();
        let after = snapshot();
        (
            std::array::from_fn(|i| after[i] - before[i]),
            elapsed,
            black_box(hash),
        )
    }

    pub fn main() {
        println!(
            "storage bytes: String {}, BadgeText {}",
            std::mem::size_of::<String>(),
            std::mem::size_of::<BadgeText>()
        );
        for i in 0..N {
            assert_eq!(baseline(i), candidate(i).as_str());
        }
        for inline in [false, true] {
            let _ = run(inline);
        }
        let mut old = [0; PAIRS];
        let mut new = [0; PAIRS];
        for i in 0..PAIRS {
            let (a, b) = if i % 2 == 0 {
                (run(false), run(true))
            } else {
                let b = run(true);
                let a = run(false);
                (a, b)
            };
            assert_eq!(a.2, b.2);
            assert!(a.0[0] >= N);
            assert_eq!(b.0, [0; 3]);
            old[i] = a.1;
            new[i] = b.1;
            println!(
                "pair {i}: old alloc/realloc/bytes {:?}; inline {:?}; ns {} -> {}; hash {:016x}",
                a.0, b.0, a.1, b.1, a.2
            );
        }
        old.sort_unstable();
        new.sort_unstable();
        println!(
            "median ns per {N} badges: {} -> {}",
            old[PAIRS / 2],
            new[PAIRS / 2]
        );

        // Deliberately long Unicode fallback. Count only the candidate
        // formatting itself, not the oracle's allocation.
        let long = "abcdefghijklmnopqrstuvwx × arbitrary label";
        let expected = format!("{long}!");
        let before = snapshot();
        let actual = BadgeText::format(format_args!("{long}!"));
        let after = snapshot();
        assert_eq!(&*actual, expected);
        assert!(after[0] > before[0]);
        println!(
            "fallback exact, allocation/reallocation/bytes {:?}",
            std::array::from_fn::<_, 3, _>(|i| after[i] - before[i])
        );
    }
}

#[cfg(not(test))]
fn main() {
    bench::main();
}
