// Standalone harness compiled by bench_neutral_preview.py with exact source
// portions from the requested baseline and working candidate checkout.
extern crate self as astral_explorers;
mod render {
    pub const ALBEDO_BYTES: usize = 512 * 512 * 4;
}
#[derive(Clone, Copy)]
struct Vertex {
    pos: [f32; 3],
    normal: [f32; 3],
    color: u32,
    part: u32,
    logical: u32,
    slot: u32,
}
const HULL: u32 = 0xebece6ff;
mod baseline;
mod candidate;

use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    hint::black_box,
    path::Path,
};
struct Count;
thread_local! { static COUNTS: Cell<(u64,u64)> = const { Cell::new((0,0)) }; }
fn allocated(n: usize) {
    COUNTS.with(|c| {
        let (a, b) = c.get();
        c.set((a + 1, b + n as u64));
    });
}
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        allocated(l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        allocated(l.size());
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        allocated(n);
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOC: Count = Count;
#[repr(C)]
struct Timespec {
    sec: i64,
    nsec: i64,
}
unsafe extern "C" {
    fn clock_gettime(clock: i32, dest: *mut Timespec) -> i32;
}
fn ns() -> u64 {
    let mut t = Timespec { sec: 0, nsec: 0 };
    assert_eq!(unsafe { clock_gettime(3, &mut t) }, 0);
    t.sec as u64 * 1_000_000_000 + t.nsec as u64
}

fn exact(path: &Path) {
    let (mut a, mut b) = (baseline::Scratch::default(), candidate::Scratch::default());
    let (x, y) = (baseline::load(path, &mut a), candidate::load(path, &mut b));
    let (Some(x), Some(y)) = (x, y) else {
        panic!("expected valid decorative artwork: {path:?}")
    };
    assert_eq!(x.default, y.default, "default {path:?}");
    assert_eq!(x.map_bytes(), y.map_bytes(), "downsample {path:?}");
    assert_eq!(x.cache_bytes(), y.cache_bytes(), "cache budget {path:?}");
    let (mut pa, mut pb) = (Vec::new(), Vec::new());
    for phase in 0..120 {
        assert_eq!(
            x.phase_image(phase, &mut a, &mut pa),
            y.phase_image(phase, &mut b, &mut pb),
            "visibility {path:?} phase {phase}"
        );
        assert_eq!(pa, pb, "{path:?} phase {phase}");
    }
    println!(
        "EXACT {path:?} 120 phases, maps={} bytes, cache={} bytes",
        x.map_bytes().len(),
        x.cache_bytes()
    );
}
fn timing(path: &Path, arm: &str) {
    macro_rules! run {
        ($module:ident) => {{
            let mut scratch = $module::Scratch::default();
            for _ in 0..5 {
                black_box($module::load(path, &mut scratch).unwrap());
            }
            for i in 0..80 {
                COUNTS.with(|c| c.set((0, 0)));
                let start = ns();
                let preview = $module::load(black_box(path), &mut scratch).unwrap();
                let elapsed = ns() - start;
                let (count, bytes) = COUNTS.with(Cell::get);
                black_box(&preview.default);
                println!(
                    "SAMPLE,{arm},{},{i},{elapsed},{count},{bytes}",
                    path.display()
                );
            }
        }};
    }
    match arm {
        "baseline" => run!(baseline),
        "candidate" => run!(candidate),
        _ => panic!("unknown arm"),
    }
}
fn main() {
    let mut args = std::env::args().skip(1);
    let arm = args.next().expect("arm or exact");
    for path in args {
        let p = Path::new(&path);
        if arm == "exact" {
            exact(p);
        } else {
            timing(p, &arm);
        }
    }
}
