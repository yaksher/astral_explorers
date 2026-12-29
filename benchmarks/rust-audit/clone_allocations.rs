//! Count assignment requests only. See research/rust-audit-f3ccbff8.md.
//! Run as a standalone headless example, never in a timing build.
use astral_explorers::{craft::Craft, flight::Flight};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    fs::File,
    hint::black_box,
    io::Write,
};

thread_local! {
    // alloc, alloc_zeroed, realloc, requested bytes (full new size on realloc).
    static COUNTS: Cell<Option<[u64; 4]>> = const { Cell::new(None) };
}

fn record(kind: usize, size: usize) {
    let _ = COUNTS.try_with(|cell| {
        if let Some(mut counts) = cell.get() {
            counts[kind] = counts[kind].saturating_add(1);
            counts[3] = counts[3].saturating_add(size as u64);
            cell.set(Some(counts));
        }
    });
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;
struct Counting;

// SAFETY: Forward the original pointers, sizes and layouts to System. Accounting
// uses only constant-initialized, fixed-size thread-local data and never unwinds.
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

fn encode<T: serde::Serialize>(item: &T) -> Vec<u8> {
    bincode::serialize(item).unwrap()
}

fn flight_bytes(f: &Flight) -> Vec<u8> {
    assert_eq!(f.ships().count(), 1);
    encode(&(f, f.terrain().encode(), f.collision_starts()))
}

fn compare<T: Clone>(out: &mut File, name: &str, a: &T, b: &T, serialize: fn(&T) -> Vec<u8>) {
    const COPIES: usize = 16;
    let inputs = [a, b];
    let bytes = inputs.map(serialize);
    assert!(bytes[0] != bytes[1], "identical inputs for {name}");
    for reuse in [false, true] {
        let mut dst = a.clone();
        let mut counts = [0; 4];
        // One warm pair then eight alternating pairs of assignments.
        for i in 0..COPIES + 2 {
            let index = (i + 1) % 2;
            let src = black_box(inputs[index]);
            if i >= 2 {
                COUNTS.set(Some(counts));
            }
            if reuse {
                dst.clone_from(src);
            } else {
                dst = src.clone();
            }
            counts = COUNTS.take().unwrap_or_default();
            let actual = serialize(black_box(&dst));
            assert!(
                actual == bytes[index],
                "{name} mismatch at assignment {i} with reuse={reuse}"
            );
            out.write_all(&(actual.len() as u64).to_le_bytes()).unwrap();
            out.write_all(&actual).unwrap();
        }
        let mode = if reuse { "clone_from" } else { "clone" };
        let [alloc, zeroed, realloc, requested] = counts;
        println!("{name},{mode},{COPIES},{alloc},{zeroed},{realloc},{requested}");
    }
}

fn main() {
    let pad = Flight::try_new(&Craft::lunar()).unwrap();
    let mut launched = pad.clone();
    launched.set_autopilot(true);
    launched.launch();
    launched.step(1. / 60.);
    assert_eq!(pad.stages().len(), launched.stages().len());
    let mut staged = launched.clone();
    assert!(staged.stage());
    assert!(staged.stages().len() < launched.stages().len());
    assert!(staged.debris().len() > launched.debris().len());

    let out = &mut File::create_new(std::env::args_os().nth(1).expect("output path")).unwrap();
    println!("subject,mode,assignments,alloc,alloc_zeroed,realloc,requested_bytes");
    compare(out, "control", &vec![0_u8; 64], &vec![1_u8; 64], encode);
    for (shape, a, b) in [("fixed", &pad, &launched), ("cut", &launched, &staged)] {
        compare(
            out,
            &format!("{shape}_stages"),
            &a.stages().to_vec(),
            &b.stages().to_vec(),
            encode,
        );
        compare(out, &format!("{shape}_flight"), a, b, flight_bytes);
    }
}
