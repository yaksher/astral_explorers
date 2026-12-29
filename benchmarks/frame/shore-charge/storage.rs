// Standalone layout probe only. No game code, renderer, timing or payload allocations.
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, DefaultHasher};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

struct Meter;
#[global_allocator]
static ALLOC: Meter = Meter;
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static TOTAL: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: pass the unchanged caller's layout to the system allocator.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            TOTAL.fetch_add(layout.size(), Relaxed);
            let now = CURRENT.fetch_add(layout.size(), Relaxed) + layout.size();
            PEAK.fetch_max(now, Relaxed);
        }
        ptr
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        CURRENT.fetch_sub(layout.size(), Relaxed);
        // SAFETY: all allocations come from System with the same layout.
        unsafe { System.dealloc(ptr, layout) };
    }
}

// 12-byte Tile (align 4), 160-byte Patch (align 8), zero-sized hash builder.
// Keys, values and hashing differ, bucket layout and growth must agree.
type Table = HashMap<[u32; 3], [u64; 20], BuildHasherDefault<DefaultHasher>>;
fn main() {
    assert_eq!(size_of::<([u32; 3], [u64; 20])>(), 176);
    let mut map = Table::default();
    let mut rows = [[0; 5]; 6];
    let mut grow = 0;
    let baseline = CURRENT.load(Relaxed);
    TOTAL.store(0, Relaxed);
    PEAK.store(baseline, Relaxed);
    for i in 1..=96 {
        let capacity = map.capacity();
        map.insert([i, 0, 0], [0; 20]);
        if capacity != map.capacity() {
            rows[grow] = [
                i as usize, map.capacity(), CURRENT.load(Relaxed) - baseline,
                PEAK.load(Relaxed) - baseline, TOTAL.load(Relaxed),
            ];
            grow += 1;
        }
    }
    drop(map);
    assert_eq!(CURRENT.load(Relaxed), baseline);
    assert_eq!(grow, rows.len());
    println!("entries,capacity,live,peak,cumulative");
    for [n, cap, live, peak, total] in rows {
        println!("{n},{cap},{live},{peak},{total}");
    }
}
