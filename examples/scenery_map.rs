//! Neutral, camera-only map extraction. No Game, flight, trajectory or edit.
//! `--fingerprint` hashes ordered output including the sky/ring scene words.
//! A separate direct rustc build `--cfg scenery_alloc_counts` counts calls
//! during the exact same draws; normal timing builds have no allocator hooks.
#![allow(unexpected_cfgs)]
#[cfg(not(test))]
#[allow(dead_code)]
#[path = "../src/landscape.rs"]
mod landscape;
#[cfg(not(test))]
#[path = "common/thread_clock.rs"]
mod thread_clock;

#[cfg(all(not(test), scenery_alloc_counts))]
mod counts {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static NEW: AtomicU64 = AtomicU64::new(0);
    static REALLOC: AtomicU64 = AtomicU64::new(0);
    static FREE: AtomicU64 = AtomicU64::new(0);
    static BYTES: AtomicU64 = AtomicU64::new(0);
    struct Counting;
    #[global_allocator]
    static ALLOCATOR: Counting = Counting;
    // Only forwarded system allocator calls; no heap allocation by the counters.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let result = unsafe { System.alloc(layout) };
            if ACTIVE.load(Relaxed) && !result.is_null() {
                NEW.fetch_add(1, Relaxed);
                BYTES.fetch_add(layout.size() as u64, Relaxed);
            }
            result
        }
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            let result = unsafe { System.alloc_zeroed(layout) };
            if ACTIVE.load(Relaxed) && !result.is_null() {
                NEW.fetch_add(1, Relaxed);
                BYTES.fetch_add(layout.size() as u64, Relaxed);
            }
            result
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            let result = unsafe { System.realloc(ptr, layout, size) };
            if ACTIVE.load(Relaxed) && !result.is_null() {
                REALLOC.fetch_add(1, Relaxed);
                BYTES.fetch_add(size as u64, Relaxed);
            }
            result
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            if ACTIVE.load(Relaxed) {
                FREE.fetch_add(1, Relaxed);
            }
            unsafe { System.dealloc(ptr, layout) }
        }
    }
    pub(super) fn reset() {
        ACTIVE.store(false, Relaxed);
        for c in [&NEW, &REALLOC, &FREE, &BYTES] {
            c.store(0, Relaxed);
        }
    }
    pub(super) fn active(value: bool) {
        ACTIVE.store(value, Relaxed);
    }
    pub(super) fn report() -> [u64; 4] {
        [&NEW, &REALLOC, &FREE, &BYTES].map(|c| c.load(Relaxed))
    }
}
#[cfg(all(not(test), not(scenery_alloc_counts)))]
mod counts {
    pub(super) fn reset() {}
    pub(super) fn active(_: bool) {}
    pub(super) fn report() -> [u64; 4] {
        [0; 4]
    }
}

#[cfg(not(test))]
fn main() {
    use astral_explorers::{
        flight::{Body, Vec3},
        terrain::Terrain,
    };
    use landscape::{Landscape, View};
    use std::{hash::Hasher, hint::black_box};
    const WARM: usize = 8;
    const SAMPLES: usize = 32;
    let verify = std::env::args().any(|a| a == "--fingerprint");
    let selected = std::env::args().find_map(|a| a.strip_prefix("--case=").map(str::to_owned));
    for case in [
        "earth-cold",
        "saturn-cold",
        "earth-sweep",
        "moon-sweep",
        "earth-cuts",
        "paused",
    ] {
        if selected.as_deref().is_some_and(|s| s != case) {
            continue;
        }
        let terrain = Terrain::default();
        let mut landscape = Landscape::default();
        let mut cpu = [0; SAMPLES];
        let mut first = 0;
        let mut count = 0;
        let mut checksum = std::collections::hash_map::DefaultHasher::new();
        counts::reset();
        for i in 0..WARM + SAMPLES {
            let cold = case.ends_with("-cold");
            if cold {
                landscape = Landscape::default();
            }
            let body = match case {
                "saturn-cold" => Body::Saturn,
                "moon-sweep" => Body::Moon,
                _ => Body::Earth,
            };
            let radius = body.radius();
            // Fixed celestial scene at epoch zero; only the neutral camera changes.
            let j = if case == "paused" { 0. } else { i as f64 };
            let yaw = if case == "earth-cuts" {
                (i % 8) as f64 * std::f64::consts::TAU / 8.
            } else {
                0.11 * j
            };
            let pitch: f64 = 0.25;
            let range = match case {
                "earth-cuts" => radius + 30_000.,
                "saturn-cold" => radius * 2.4,
                _ => radius * 1.65,
            };
            let eye = Vec3::new(
                yaw.sin() * pitch.cos(),
                yaw.cos() * pitch.cos(),
                pitch.sin(),
            ) * range;
            let forward = eye.normalized() * -1.;
            let right = forward.cross(Vec3::Z).normalized();
            let view = View {
                axes: [right, right.cross(forward), forward],
                size: [1440., 900.],
                focal: 1200.,
                angle: 0.35_f64.to_radians(),
                map: true,
                time: 0.,
            };
            let mut eyes = [Vec3::Z * 1e14; Body::ALL.len()];
            eyes[body as usize] = eye;
            eyes[Body::Sun as usize] = Vec3::new(1.0e14, 2.0e14, -1.0e14);
            let mut scene = [0.; 92];
            let start = thread_clock::thread_ns();
            counts::active(i >= WARM);
            landscape.begin();
            if !cold {
                landscape.stream_map();
            }
            black_box(landscape.draw_system(&terrain, eyes, &view)).submit_map(&mut scene);
            black_box((&landscape.vertices, &landscape.trees, &scene));
            counts::active(false);
            let elapsed = thread_clock::thread_ns() - start;
            if i == 0 {
                first = elapsed;
            }
            if i >= WARM {
                cpu[i - WARM] = elapsed;
            }
            count += landscape.vertices.len();
            if verify {
                checksum.write_u64(landscape.output_revision());
                checksum.write_usize(landscape.vertices.len());
                for v in &landscape.vertices {
                    for f in v.view.into_iter().chain(v.normal).chain([v.material]) {
                        checksum.write_u32(f.to_bits());
                    }
                    checksum.write_i16(v.biome);
                    checksum.write_u16(v.cover);
                }
                for batch in [&landscape.trees.models, &landscape.trees.sprites] {
                    checksum.write_usize(batch.len());
                    for v in batch {
                        for f in v.view.into_iter().chain(v.up).chain([v.height]) {
                            checksum.write_u32(f.to_bits());
                        }
                        checksum.write_u32(v.style);
                    }
                }
                for f in scene {
                    checksum.write_u32(f.to_bits());
                }
            }
        }
        cpu.sort_unstable();
        let [alloc, realloc, free, requested] = counts::report();
        println!(
            "{case} first_us={} p50_us={} p95_us={} vertices={count} digest={:016x} alloc={alloc} realloc={realloc} free={free} requested={requested}",
            first / 1000,
            cpu[(SAMPLES - 1) / 2] / 1000,
            cpu[(SAMPLES * 95).div_ceil(100) - 1] / 1000,
            checksum.finish()
        );
    }
}
#[cfg(all(test, metal_host))]
use astral_explorers as _;
