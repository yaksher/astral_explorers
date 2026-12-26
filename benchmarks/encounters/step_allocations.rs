//! Optional allocation probe for a disposable copy of wreck_perf.
//! See README.md. Use a separate, uninstrumented binary for timings.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use super::{Flight, TICKS};

thread_local! {
    // Slot 3 counts requested bytes, including the full new size on realloc.
    static STATE: Cell<(bool, [u64; 4])> = const { Cell::new((false, [0; 4])) };
}

fn record(kind: usize, size: usize) {
    let _ = STATE.try_with(|state| {
        let (active, mut counts) = state.get();
        if active {
            counts[kind] = counts[kind].saturating_add(1);
            counts[3] = counts[3].saturating_add(size as u64);
            state.set((true, counts));
        }
    });
}

struct Counting;

// SAFETY: All allocation operations forward the original arguments to System.
// The counters use only fixed, constant-initialized thread-local storage.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(0, layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(1, layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        record(2, size);
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

pub(super) fn step(flight: &mut Flight, tick: usize) {
    STATE.with(|state| {
        state.set((true, if tick == 0 { [0; 4] } else { state.get().1 }));
        flight.step(1. / 60.);
        let counts = state.get().1;
        state.set((false, counts));
        if tick + 1 == TICKS {
            let [alloc, zeroed, realloc, bytes] = counts;
            eprintln!("{alloc},{zeroed},{realloc},{bytes}");
        }
    });
}
