//! Private driver for the released renderer, with thread and process CPU split.
#[allow(dead_code)]
mod landscape;
use astral_explorers::{
    flight::{Body, Vec3},
    terrain::Terrain,
};
use landscape::{Landscape, View};
use std::{hash::Hasher, hint::black_box, time::Instant};

fn cpu(clock: u32) -> u64 {
    unsafe extern "C" {
        fn clock_gettime_nsec_np(clock: u32) -> u64;
    }
    // SAFETY: Darwin exposes numeric process (12) and thread (16) CPU clocks.
    // Neither call dereferences memory.
    unsafe { clock_gettime_nsec_np(clock) }
}

fn main() {
    let verify = std::env::args().any(|s| s == "--verify");
    let n = std::env::var("SAMPLES")
        .ok()
        .map(|s| s.parse().unwrap())
        .unwrap_or(96);
    let base = Terrain::default();
    let mut edit = base.clone();
    edit.excavate(
        Body::Earth,
        Vec3::new(19., Body::Earth.radius(), -150.).normalized(),
        32.,
        0.5,
    )
    .unwrap();
    let mut alternate = base.clone();
    alternate
        .excavate(
            Body::Earth,
            Vec3::new(32., Body::Earth.radius(), -121.).normalized(),
            20.,
            3.,
        )
        .unwrap();
    println!("case,frame,wall_ns,main_ns,process_ns,patches,trees,sprites,hash");
    for case in std::env::args().skip(1).filter(|s| s != "--verify") {
        let mut landscape = Landscape::default();
        for frame in 0..n {
            let j = frame as f64;
            let mut body = Body::Earth;
            let mut map = false;
            let mut angle = 0.5_f64;
            let mut altitude = 30.;
            let mut longitude = 0.;
            let mut latitude = 0.0_f64;
            let mut pitch = -0.12;
            let mut terrain = &base;
            match case.as_str() {
                "flight" => longitude = j * 0.3,
                "hold" => {}
                "cut" => {
                    longitude = 0.14 * (frame / 10) as f64 * body.radius();
                    altitude = if frame / 10 % 2 == 0 { 200. } else { 500. };
                    angle = 0.35;
                }
                "fast" => {
                    altitude = 2800.;
                    longitude = 300. * j;
                    pitch = -0.45;
                }
                "camera" => {
                    altitude = [30., 20000., 400., 1.4e6][frame / 8 % 4];
                    longitude = 40. * j;
                    pitch = -0.5;
                }
                "forest" => {
                    longitude = 0.11_f64.to_radians() * body.radius() + j * 2.;
                    angle = 0.35;
                }
                "orbit" => {
                    body = Body::Moon;
                    altitude = 90000.;
                    longitude = j * 900.;
                    pitch = -1.15;
                }
                "seam" => {
                    longitude = std::f64::consts::FRAC_PI_4 * body.radius() + j * 20.;
                    latitude = (1. / 3f64.sqrt()).asin();
                    altitude = 1000.;
                }
                "map" => {
                    map = true;
                    altitude = [40., 200000., 400., 1200000.][frame / 12 % 4];
                    longitude = 700. * j;
                    pitch = -1.5;
                }
                "edits" => {
                    terrain = [&base, &edit, &alternate, &base][frame / 6 % 4];
                    angle = [0.35, 0.5, 0.8, 1.2][frame / 8 % 4];
                }
                _ => panic!("unknown scene"),
            }
            let (sl, cl) = (longitude / body.radius()).sin_cos();
            let (a, b) = latitude.sin_cos();
            let up = Vec3::new(sl * b, cl * b, -a);
            let right = Vec3::new(cl, -sl, 0.);
            let direction = (up.cross(right) + up * pitch).normalized();
            let mut eyes = [Vec3::Z * 1e14; Body::ALL.len()];
            eyes[body as usize] = up * (body.radius() + terrain.height(body, up, 0.) + altitude);
            let view = View {
                axes: [right, right.cross(direction), direction],
                size: [1728., 1117.],
                focal: 1320.,
                angle: angle.to_radians(),
                map,
                time: 0.,
            };
            let (process, thread) = (cpu(12), cpu(16));
            let start = Instant::now();
            landscape.begin();
            if map {
                landscape.stream_map()
            } else {
                landscape.stream_flight()
            }
            black_box(landscape.draw_system(terrain, eyes, &view));
            let elapsed = start.elapsed().as_nanos();
            let thread = cpu(16) - thread;
            let process = cpu(12) - process;
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            if verify {
                for v in &landscape.vertices {
                    for x in v.view.into_iter().chain(v.normal).chain([v.material]) {
                        hash.write_u32(x.to_bits());
                    }
                    hash.write_i16(v.biome);
                    hash.write_u16(v.cover);
                }
                for batch in [&landscape.trees.models, &landscape.trees.sprites] {
                    for t in batch {
                        for x in t.view.into_iter().chain(t.up).chain([t.height]) {
                            hash.write_u32(x.to_bits());
                        }
                        hash.write_u32(t.style);
                    }
                }
            }
            println!(
                "{case},{frame},{elapsed},{thread},{process},{},{},{},{:016x}",
                landscape.vertices.len() / 81,
                landscape.trees.models.len(),
                landscape.trees.sprites.len(),
                hash.finish()
            );
        }
    }
}
