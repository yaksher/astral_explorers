//! Flight can run its entire interval in the debris pool. Count all threads
//! in this otherwise idle process, including pool startup on the first use.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst},
};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);

fn request(size: usize) {
    if ACTIVE.load(SeqCst) {
        CALLS.fetch_add(1, SeqCst);
        BYTES.fetch_add(size as u64, SeqCst);
    }
}

pub(super) fn count(action: impl FnOnce()) -> (u64, u64) {
    CALLS.store(0, SeqCst);
    BYTES.store(0, SeqCst);
    ACTIVE.store(true, SeqCst);
    action();
    ACTIVE.store(false, SeqCst);
    (CALLS.load(SeqCst), BYTES.load(SeqCst))
}

struct Counting;
#[global_allocator]
static ALLOCATOR: Counting = Counting;

// SAFETY: Only atomic counters are accessed, without allocation or unwinding.
// Forward each original pointer, layout and size unchanged to System.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        request(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        request(layout.size());
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        request(size);
        unsafe { System.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
