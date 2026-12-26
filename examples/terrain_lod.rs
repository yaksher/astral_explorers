//! Time the production landscape draw path (not the exhaustive cfg(test)
//! uniform-morph oracle). Hash the ordered submit buffers outside timing.
#[cfg(not(test))]
#[allow(dead_code)]
#[path = "../src/landscape.rs"]
mod landscape;
#[cfg(not(test))]
#[path = "common/thread_clock.rs"]
mod thread_clock;

#[cfg(not(test))]
fn main() {
    use astral_explorers::{
        flight::{Body, Vec3},
        terrain::Terrain,
    };
    use landscape::{Landscape, View};
    use std::{hash::Hasher, hint::black_box};
    const WARM: usize = 12;
    const SAMPLES: usize = 64;
    let verify = std::env::args().any(|a| a == "--fingerprint");
    for case in [
        "flight", "orbit", "map", "jump", "edit", "paused", "disc", "distant", "vesta", "descent",
        "braking",
    ] {
        let mut landscape = Landscape::default();
        let base = Terrain::default();
        let mut changed = base.clone();
        let cut = Vec3::new(19., Body::Earth.radius(), -150.).normalized();
        changed.excavate(Body::Earth, cut, 32., 0.5).unwrap();
        let mut cpu = Vec::new();
        let mut checksum = std::collections::hash_map::DefaultHasher::new();
        let mut count = 0;
        let mut cold = 0;
        for i in 0..WARM + SAMPLES {
            let j = if case == "paused" { 0. } else { i as f64 };
            let body = match case {
                "orbit" | "distant" | "descent" | "braking" => Body::Moon,
                "vesta" => Body::Vesta,
                "disc" => Body::Mars,
                _ => Body::Earth,
            };
            let (eye, direction) = match case {
                "descent" | "braking" => {
                    // Cross the equatorial stereo crop and its coarser surround.
                    let (east, prime) = (-98.21458938_f64).to_radians().sin_cos();
                    let up = Vec3::new(east, prime, 0.);
                    let along = Vec3::new(prime, -east, 0.);
                    if case == "descent" {
                        let h = base.height(body, up, 0.);
                        (
                            up * (body.radius() + h + 35. - j * 0.14) + along * (j * 0.17),
                            (along - up * 0.25).normalized(),
                        )
                    } else {
                        (
                            up * (body.radius() + 8200.) + along * (j * 210. - 8000.),
                            up * -1.,
                        )
                    }
                }
                "orbit" | "map" => (
                    Vec3::new(1000. * j, body.radius() * 1.15, 0.),
                    Vec3::Y * -1.,
                ),
                "distant" => (Vec3::new(1000. * j, 384_400_000., 0.), Vec3::Y * -1.),
                "disc" => (Vec3::new(1000. * j, body.radius() * 6., 0.), Vec3::Y * -1.),
                "vesta" => (
                    Vec3::new(0.2 * j, body.radius() + 28_000., 0.),
                    Vec3::Y * -1.,
                ),
                "jump" if i % 2 == 1 => (Vec3::X * (body.radius() + 3000.), Vec3::X * -1.),
                _ => (
                    Vec3::new(
                        19. + j * 0.1,
                        body.radius() + 20. + j * 0.02,
                        -80. - j * 0.3,
                    ),
                    Vec3::Z * -1.,
                ),
            };
            let right = if direction.x != 0. { Vec3::Z } else { Vec3::X };
            let view = View {
                axes: [right, right.cross(direction), direction],
                size: [1440., 900.],
                focal: 1200.,
                angle: 0.5_f64.to_radians(),
                map: matches!(case, "map" | "disc"),
                time: j / 60.,
            };
            let mut eyes = [Vec3::Z * 1e14; Body::ALL.len()];
            eyes[body as usize] = eye;
            let terrain = if case == "edit" && i % 16 < 8 {
                &changed
            } else {
                &base
            };
            let start = thread_clock::thread_ns();
            landscape.begin();
            if view.map {
                landscape.stream_map();
            }
            black_box(landscape.draw_system(terrain, eyes, &view));
            black_box((&landscape.vertices, &landscape.trees));
            let elapsed = thread_clock::thread_ns() - start;
            if i == 0 {
                cold = elapsed;
            }
            if i >= WARM {
                cpu.push(elapsed);
            }
            count += landscape.vertices.len();
            if verify {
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
            }
        }
        cpu.sort_unstable();
        println!(
            "{case} cold_us={} p50_us={} p95_us={} vertices={count} digest={:016x}",
            cold / 1000,
            cpu[(SAMPLES - 1) / 2] / 1000,
            cpu[(SAMPLES * 95).div_ceil(100) - 1] / 1000,
            checksum.finish()
        );
    }
}

// The test harness omits Landscape, but the desktop build still links host.o.
// Keep the library's native framework dependencies in this target on macOS.
#[cfg(all(test, metal_host))]
use astral_explorers as _;
