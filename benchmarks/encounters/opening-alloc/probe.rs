//! Diagnostic overlay. Only the outer, joined driver can open a recorder window.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::{Cell, UnsafeCell},
    collections::BTreeMap,
    io::Write,
    mem::MaybeUninit,
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};

type Name = &'static str;
type Site = (Name, u32);
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Tag {
    outer: Name,
    phase: Name,
    site: Site,
    lane: Name,
    attempt: usize,
}
const EMPTY: Tag = Tag {
    outer: "other",
    phase: "other",
    site: ("other", 0),
    lane: "untagged",
    attempt: 0,
};
thread_local! { static TAG: Cell<Tag> = const { Cell::new(EMPTY) }; }

pub(crate) struct Guard(Tag);
impl Drop for Guard {
    #[inline(always)]
    fn drop(&mut self) {
        TAG.set(self.0);
    }
}
#[inline(always)]
pub(crate) fn site(name: Name) -> Guard {
    line(name, 0)
}
#[inline(always)]
pub(crate) fn line(name: Name, at: u32) -> Guard {
    let old = TAG.get();
    TAG.set(Tag {
        site: (name, at),
        ..old
    });
    Guard(old)
}
pub(crate) fn phase(phase: Name, name: Name) -> Guard {
    let old = TAG.get();
    let outer = if old.outer == "other" {
        phase
    } else {
        old.outer
    };
    TAG.set(Tag {
        outer,
        phase,
        site: (name, 0),
        ..old
    });
    Guard(old)
}
pub(crate) fn parent() -> Tag {
    TAG.get()
}
pub(crate) fn lane(parent: Tag, lane: Name) -> Guard {
    Guard(TAG.replace(Tag { lane, ..parent }))
}

// A zero pointer and size is reserved for an observation, never a real
// allocation. Count even when no allocator callback occurs on the fit path.
pub(crate) fn destination(capacity: usize, required: usize) -> Guard {
    let guard = site(if required == 0 {
        "fragment.empty"
    } else if required == capacity {
        "fragment.fit"
    } else if required > capacity {
        "fragment.grow"
    } else {
        "fragment.shrink"
    });
    event(std::ptr::null_mut(), 0, capacity, required);
    guard
}

// Low bits encode a discarded (0), accepted (1), or mixed (2) attempt.
// The parent chain covers a private pilot reservation and internal reset passes.
const N: usize = 4096;
static ATTEMPTS: [AtomicUsize; N] = [const { AtomicUsize::new(0) }; N];
static NEXT: AtomicUsize = AtomicUsize::new(0);
pub(crate) struct Trial(usize, usize);
pub(crate) fn trial(kind: usize) -> Trial {
    if GATE.load(SeqCst) & 1 == 0 {
        return Trial(0, 0);
    }
    let mut tag = TAG.get();
    let parent = tag.attempt;
    let id = NEXT.fetch_add(1, SeqCst) + 1;
    ATTEMPTS[id].store((parent << 8) | (kind << 2), SeqCst);
    tag.attempt = id;
    TAG.set(tag);
    Trial(id, parent)
}
impl Trial {
    pub fn finish(self, result: usize) {
        if self.0 != 0 {
            ATTEMPTS[self.0].fetch_or(result, SeqCst);
        }
    }
}
impl Drop for Trial {
    fn drop(&mut self) {
        if self.0 == 0 {
            return;
        }
        let mut tag = TAG.get();
        assert_eq!(tag.attempt, self.0);
        tag.attempt = self.1;
        TAG.set(tag);
    }
}
fn verdict(mut id: usize) -> Name {
    if id == 0 {
        return "outside";
    }
    let mut status = "accepted";
    while id > 0 {
        let v = ATTEMPTS[id].load(SeqCst);
        match v & 3 {
            0 => return "discarded",
            2 => status = "mixed",
            _ => (),
        }
        id = v >> 8;
    }
    status
}

#[derive(Clone, Copy)]
struct Event {
    tag: Tag,
    ptr: usize,
    bytes: usize,
    old: usize,
    moved: usize,
}
struct Slot(UnsafeCell<MaybeUninit<Event>>);
// SAFETY: Each callback reserves an exclusive index. The single driver closes
// the gate and waits for all admitted callbacks before reading or reusing slots.
unsafe impl Sync for Slot {}
const MAX: usize = 131072;
static RAW: [Slot; MAX] = [const { Slot(UnsafeCell::new(MaybeUninit::uninit())) }; MAX];
static LEN: AtomicUsize = AtomicUsize::new(0);
static GATE: AtomicUsize = AtomicUsize::new(0);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static REQUESTED: AtomicUsize = AtomicUsize::new(0);
static OWNER: AtomicUsize = AtomicUsize::new(0);

#[inline(always)]
fn event(ptr: *mut u8, bytes: usize, old: usize, moved: usize) {
    if GATE.load(SeqCst) & 1 == 0 {
        return;
    }
    if GATE.fetch_add(2, SeqCst) & 1 != 0 {
        if bytes > 0 {
            ALLOCS.fetch_add(1, SeqCst);
            REQUESTED.fetch_add(bytes, SeqCst);
        }
        let idx = LEN.fetch_add(1, SeqCst);
        if idx < MAX {
            let tag = TAG.try_with(Cell::get).unwrap_or(EMPTY);
            // SAFETY: unique slot until all admitted callbacks have completed.
            unsafe {
                (*RAW[idx].0.get()).write(Event {
                    tag,
                    ptr: ptr as usize,
                    bytes,
                    old,
                    moved,
                });
            }
        }
    }
    GATE.fetch_sub(2, SeqCst);
}

struct Probe;
#[global_allocator]
static GLOBAL: Probe = Probe;
// SAFETY: forward original layouts, pointers and sizes to System. Do not
// allocate, format, take locks or unwind from any callback. Log releases
// before free, acquisitions before exposing the new pointer to the caller.
unsafe impl GlobalAlloc for Probe {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        event(p, l.size(), 0, 0);
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        event(p, l.size(), 0, 0);
        p
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        event(p, 0, l.size(), 0);
        let q = unsafe { System.realloc(p, l, n) };
        event(q, n, l.size(), if q != p { l.size().min(n) } else { 0 });
        q
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        event(p, 0, l.size(), 0);
        unsafe { System.dealloc(p, l) }
    }
}

// Reduction, formatting and pointer bookkeeping happen after step_to,
// with the recording gate closed. No pointer is exported.
#[derive(Default)]
struct Count {
    alloc: usize,
    grow: usize,
    bytes: usize,
    growth: usize,
    moved: usize,
    max: usize,
    at_end: usize,
    freed: usize,
    copies: usize,
    prior: usize,
    copied: usize,
    largest: usize,
}
#[derive(Default)]
struct Live {
    current: usize,
    peak: usize,
    before: usize,
}
type Key = (Name, Name, Site, Name, Name);
#[derive(Default)]
pub struct Ledger {
    live: BTreeMap<usize, (Site, usize, usize, Key)>,
    sites: BTreeMap<Site, Live>,
    step: usize,
    armed: bool,
}
impl Ledger {
    pub fn measure(&mut self, f: impl FnOnce()) {
        assert_eq!(OWNER.swap(1, SeqCst), 0);
        self.armed = true;
        self.step += 1;
        LEN.store(0, SeqCst);
        NEXT.store(0, SeqCst);
        ALLOCS.store(0, SeqCst);
        REQUESTED.store(0, SeqCst);
        let _owner = lane(EMPTY, "driver");
        assert_eq!(GATE.fetch_or(1, SeqCst) & 1, 0);
        f();
        GATE.fetch_and(!1, SeqCst);
        while GATE.load(SeqCst) != 0 {
            std::hint::spin_loop();
        }
        assert_eq!(TAG.get().attempt, 0);
    }
    pub fn drain(
        &mut self,
        tick: usize,
        call: usize,
        trials: usize,
        counts: &mut impl Write,
        retention: &mut impl Write,
        attempts: &mut impl Write,
    ) -> (usize, usize, usize) {
        assert!(std::mem::take(&mut self.armed));
        assert_eq!(GATE.load(SeqCst) & 1, 0);
        let n = LEN.load(SeqCst);
        assert!(n <= MAX);
        let mut data = BTreeMap::<Key, Count>::new();
        let mut ids = BTreeMap::<(usize, Name), usize>::new();
        let mut scored = 0;
        for i in 1..=NEXT.load(SeqCst) {
            let v = ATTEMPTS[i].load(SeqCst);
            let kind = (v >> 2) & 63;
            if kind == 1 && verdict(v >> 8) != "discarded" {
                scored += 1;
            }
            *ids.entry((kind, verdict(i))).or_default() += 1;
        }
        assert_eq!(trials, scored, "pair trial ledger at {tick}/{call}");
        for ((kind, status), num) in ids {
            writeln!(attempts, "{tick},{call},{kind},{status},{num}").unwrap();
        }
        for slot in &RAW[..n] {
            // SAFETY: recorder is closed and each index below LEN was written.
            let e = unsafe { (*slot.0.get()).assume_init_read() };
            let t = e.tag;
            let key = (t.outer, t.phase, t.site, t.lane, verdict(t.attempt));
            if e.ptr == 0 && e.bytes == 0 {
                let c = data.entry(key).or_default();
                c.copies += 1;
                c.prior += e.old;
                c.copied += e.moved;
                c.largest = c.largest.max(e.moved);
                continue;
            }
            assert_ne!(e.ptr, 0);
            if e.bytes == 0 {
                if let Some((site, size, born, key)) = self.live.remove(&e.ptr) {
                    assert_eq!(size, e.old);
                    self.sites.get_mut(&site).unwrap().current -= size;
                    if born == self.step {
                        let c = data.get_mut(&key).unwrap();
                        c.at_end -= size;
                        c.freed += size;
                    }
                }
                continue;
            }
            let c = data.entry(key).or_default();
            c.alloc += usize::from(e.old == 0);
            c.grow += usize::from(e.old != 0);
            c.bytes += e.bytes;
            if e.old != 0 {
                c.growth += e.bytes;
            }
            c.moved += e.moved;
            c.max = c.max.max(e.bytes);
            c.at_end += e.bytes;
            assert!(
                self.live
                    .insert(e.ptr, (t.site, e.bytes, self.step, key))
                    .is_none()
            );
            let s = self.sites.entry(t.site).or_default();
            s.current += e.bytes;
            s.peak = s.peak.max(s.current);
        }
        let mut requests = 0;
        let mut bytes = 0;
        for ((outer, phase, (site, line), lane, status), c) in data {
            assert_eq!(c.bytes, c.freed + c.at_end);
            requests += c.alloc + c.grow;
            bytes += c.bytes;
            writeln!(counts,"{tick},{call},{outer},{phase},{site},{line},{lane},{status},{},{},{},{},{},{},{},{},{},{},{},{}",
                     c.alloc,c.grow,c.bytes,c.growth,c.moved,c.max,c.at_end,c.freed,
                     c.copies,c.prior,c.copied,c.largest).unwrap();
        }
        assert_eq!(requests, ALLOCS.load(SeqCst));
        assert_eq!(bytes, REQUESTED.load(SeqCst));
        for ((site, line), s) in self.sites.iter_mut() {
            if s.peak > 0 {
                writeln!(
                    retention,
                    "{tick},{call},{site},{line},{},{},{}",
                    s.before, s.peak, s.current
                )
                .unwrap();
            }
            s.before = s.current;
            s.peak = s.current;
        }
        OWNER.store(0, SeqCst);
        (requests, bytes, n)
    }
}
