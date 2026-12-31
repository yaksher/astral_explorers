//! Single-process diagnostic only. Sample on the writer at joined call boundaries.
use super::{Arc, Bucket, Cut, Journal, Terrain};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    mem::size_of_val,
    sync::atomic::{AtomicU64, Ordering::Relaxed},
};

macro_rules! counters {
    ($($name:ident),*) => {
        #[allow(non_camel_case_types)]
        enum Key { $($name,)* length }
        static COUNTS: [AtomicU64; Key::length as usize] =
            [const { AtomicU64::new(0) }; Key::length as usize];
        pub fn header() -> String { [$(stringify!($name)),*].join(",") }
    };
}
counters!(
    handles, empty, retry_handles, commits, marks, pushes, extensions,
    shared, unique, weak_only, shared_with_weak, owners, earth_clones, other_clones,
    journal, prior, substrate, sub_prior, seeded, chunks, cut_bytes, bucket, id_bytes,
    bounds_bytes, shallow_bytes, edit_alloc, edit_grow, edit_requested, grow_moved,
    cow_alloc, cow_grow, cow_requested, sub_alloc, sub_grow, sub_requested,
    step_alloc, step_grow, step_requested, encodes, ter_bytes
);
use Key::*;

fn add(k: Key, n: usize) {
    COUNTS[k as usize].fetch_add(n as u64, Relaxed);
}
pub fn read() -> String {
    let row = std::array::from_fn::<_, {Key::length as usize}, _>(|i| COUNTS[i].swap(0, Relaxed));
    row.map(|n| n.to_string()).join(",")
}

thread_local! {
    static EDIT: Cell<bool> = const { Cell::new(false) };
    static SUB: Cell<bool> = const { Cell::new(false) };
    static COW: Cell<bool> = const { Cell::new(false) };
    static EARTH: Cell<bool> = const { Cell::new(false) };
    static RETRY: Cell<bool> = const { Cell::new(false) };
}

pub(crate) struct Guard(&'static std::thread::LocalKey<Cell<bool>>, bool);
impl Drop for Guard {
    fn drop(&mut self) { self.0.set(self.1); }
}
fn flag(k: &'static std::thread::LocalKey<Cell<bool>>) -> Guard {
    Guard(k, k.replace(true))
}
pub(super) fn edit() -> Guard { flag(&EDIT) }
pub(super) fn sub() -> Guard { flag(&SUB) }
pub(super) fn seed() -> Guard { add(seeded, 1); sub() }
pub(super) fn write(j: &mut Arc<Journal>) -> &mut Journal {
    let refs = Arc::strong_count(j);
    let cached = Arc::weak_count(j) > 0;
    add(owners, refs);
    if refs > 1 {
        add(shared, 1);
        add(shared_with_weak, cached as usize);
    } else {
        add(if cached { weak_only } else { unique }, 1);
    }
    let _copy = flag(&COW);
    Arc::make_mut(j)
}
pub(crate) fn earth() -> Guard { add(commits, 1); flag(&EARTH) }
pub(crate) fn mark() { add(marks, 1); }
pub(crate) fn retry<T>(f: impl FnOnce() -> T) -> T {
    let _retry = flag(&RETRY);
    f()
}
pub(super) fn encoded(n: usize) { add(encodes, 1); add(ter_bytes, n); }
pub(super) fn extend() { add(extensions, 1); }
pub(super) fn push() { if !SUB.get() { add(pushes, 1); } }
pub(super) fn copied(cuts: &[Cut]) {
    add(chunks, 1);
    add(cut_bytes, size_of_val(cuts));
}
pub(super) fn index(b: &Bucket) {
    add(bucket, 1);
    add(id_bytes, size_of_val(b.ids.as_slice()));
    add(bounds_bytes, size_of_val(b.blocks.as_slice()));
}
pub(super) fn cloned(j: &Journal) {
    if SUB.get() {
        add(substrate, 1);
        add(sub_prior, j.cuts.len());
    } else {
        add(journal, 1);
        add(prior, j.cuts.len());
        add(if EARTH.get() { earth_clones } else { other_clones }, 1);
    }
    add(shallow_bytes, size_of_val(j) + size_of_val(j.manual_shores.as_slice())
        + size_of_val(j.grids.as_slice()) + j.grids.iter()
        .map(|g| g.cells.len() * size_of::<([i32;4], Bucket)>()).sum::<usize>());
}

impl Clone for Terrain {
    fn clone(&self) -> Self {
        add(handles, 1);
        add(empty, self.0.is_none() as usize);
        add(retry_handles, RETRY.get() as usize);
        Self(self.0.clone())
    }
}

// SAFETY: System receives every original argument. No allocator callbacks take
// locks or allocate. The TLS keys are const-initialized cells with no destructor.
struct Probe;
#[global_allocator]
static ALLOCATOR: Probe = Probe;

fn record(bytes: usize, grow: bool, moved: usize) {
    add(if grow { step_grow } else { step_alloc }, 1);
    add(step_requested, bytes);
    if EDIT.get() {
        add(if grow { edit_grow } else { edit_alloc }, 1);
        add(edit_requested, bytes);
        add(grow_moved, moved);
        if COW.get() {
            add(if grow { cow_grow } else { cow_alloc }, 1);
            add(cow_requested, bytes);
        }
        if SUB.get() {
            add(if grow { sub_grow } else { sub_alloc }, 1);
            add(sub_requested, bytes);
        }
    }
}

unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        record(l.size(), false, 0);
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        record(l.size(), false, 0);
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, n) };
        record(n, true, if p != q && !q.is_null() { l.size().min(n) } else { 0 });
        q
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { unsafe { System.dealloc(p,l) } }
}
pub fn reset() { for n in &COUNTS { n.store(0, Relaxed); } }
pub fn published() -> (u64,u64) {
    let count = |k: Key| COUNTS[k as usize].load(Relaxed);
    (count(handles), count(journal) + count(substrate))
}
