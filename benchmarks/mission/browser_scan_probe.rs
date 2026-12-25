mod after;
mod before;
mod thread_clock;
use std::{
    alloc::{GlobalAlloc, Layout, System},
    fs,
    hint::black_box,
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
};
struct Count;
static ON: AtomicBool = AtomicBool::new(false);
static N: AtomicUsize = AtomicUsize::new(0);
static B: AtomicUsize = AtomicUsize::new(0);
fn add(b: usize) {
    if ON.load(Relaxed) {
        N.fetch_add(1, Relaxed);
        B.fetch_add(b, Relaxed);
    }
}
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        add(l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        add(n);
        unsafe { System.realloc(p, l, n) }
    }
}
#[global_allocator]
static ALLOC: Count = Count;
fn count(mut run: impl FnMut() -> Vec<String>) -> (usize, usize) {
    N.store(0, Relaxed);
    B.store(0, Relaxed);
    ON.store(true, Relaxed);
    let r = run();
    ON.store(false, Relaxed);
    black_box(r);
    (N.load(Relaxed), B.load(Relaxed))
}
fn bench(mut run: impl FnMut() -> Vec<String>, reps: usize) -> (u64, u64) {
    for _ in 0..3 {
        black_box(run());
    }
    let mut v = Vec::new();
    for _ in 0..15 {
        let t = thread_clock::thread_ns();
        for _ in 0..reps {
            black_box(run());
        }
        v.push((thread_clock::thread_ns() - t) / reps as u64);
    }
    v.sort_unstable();
    (v[7], v[14])
}
fn fixture(n: usize, long: bool) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "astral-browser-scan-{}-{n}-{long}",
        std::process::id()
    ));
    fs::create_dir(&p).unwrap();
    for j in 0..n {
        let i = (j * 8191) % n;
        let name = if long {
            format!("Astral Workshop Orbital Archive slot {i:06}")
        } else {
            format!("Design {i:05}")
        };
        fs::write(p.join(format!("{name}.craft")), b"").unwrap();
        if j % 4 == 0 {
            fs::write(p.join(format!("other{i}.txt")), b"").unwrap();
        }
    }
    fs::create_dir(p.join("Folder.craft")).unwrap();
    fs::write(p.join(".hidden.craft"), b"").unwrap();
    fs::write(p.join("nonASCIIé.craft"), b"").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("Folder.craft", p.join("link.craft")).unwrap();
    p
}
fn main() {
    for long in [false, true] {
        for n in [32, 256, 4096] {
            let p = fixture(n, long);
            let a = before::Library(Some(p.clone()));
            let b = after::Library(Some(p.clone()));
            let ex = a.names().unwrap();
            assert_eq!(ex.len(), n);
            assert_eq!(ex, b.names().unwrap());
            let ca = count(|| a.names().unwrap());
            let cb = count(|| b.names().unwrap());
            println!(
                "fixture {n} {long}: allocs {}→{}, bytes {}→{}",
                ca.0, cb.0, ca.1, cb.1
            );
            let reps = if n == 32 {
                200
            } else if n == 256 {
                40
            } else {
                4
            };
            for pair in 0..7 {
                let (x, y) = if pair % 2 == 0 {
                    (
                        bench(|| a.names().unwrap(), reps),
                        bench(|| b.names().unwrap(), reps),
                    )
                } else {
                    let y = bench(|| b.names().unwrap(), reps);
                    let x = bench(|| a.names().unwrap(), reps);
                    (x, y)
                };
                println!("{pair} {} {} {} {}", x.0, x.1, y.0, y.1);
            }
            fs::remove_dir_all(p).unwrap();
        }
    }
}
