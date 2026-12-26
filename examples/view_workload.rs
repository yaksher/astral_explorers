//! Overlay a deterministic visibility workload on a captured flight camera.
//! The flight view and this fixture use the same camera-relative culling.
use astral_explorers::{
    flight::Vec3,
    render::{Draw, Header, HullVertex, RecordedFrame},
};
use std::{
    env, fs,
    hint::black_box,
    io::{self, Write},
    path::PathBuf,
    time::Instant,
};
#[path = "common/thread_clock.rs"]
mod thread_clock;
#[path = "../src/visibility.rs"]
mod visibility;
use visibility::Frustum;

const SIZES: [usize; 2] = [2048, 65536];
const RATES: [usize; 3] = [1, 50, 95];
const WARM: usize = 30;
const SAMPLES: usize = 120;

fn camera(h: &Header) -> io::Result<Frustum> {
    let s = h.scene;
    let axis = |i: usize| Vec3::new(s[i].into(), s[i + 1].into(), s[i + 2].into());
    let [forward, right, up] = [23, 26, 29].map(axis);
    if h.pixels != [3456, 2234]
        || h.viewport != [1728., 1117.]
        || s[2] != 1.
        || !(1.0..1e6).contains(&s[34])
        || [forward, right, up]
            .iter()
            .any(|v| (v.len() - 1.).abs() > 1e-5)
        || forward
            .dot(right)
            .abs()
            .max(forward.dot(up).abs())
            .max(right.dot(up).abs())
            > 1e-5
    {
        return Err(io::Error::other("expected a full-panel flight camera"));
    }
    Ok(Frustum {
        forward,
        right,
        up,
        center: (s[32], s[33]),
        focal: s[34].into(),
        // Canvas::scaled divides the window points by the UI scale.
        // The projection, focal length and culling use canvas units.
        viewport: [s[0], s[1]],
    })
}

#[test]
fn a_scaled_canvas_keeps_the_grid_inside_the_rendered_edges() {
    let mut h = Header {
        pixels: [3456, 2234],
        viewport: [1728., 1117.],
        revision: 1,
        active_count: 0,
        active_flex: 0,
        scene: [0.; 92],
    };
    h.scene[..3].copy_from_slice(&[1340., 866., 1.]);
    h.scene[23..35].copy_from_slice(&[0., 0., 1., 1., 0., 0., 0., 1., 0., 612., 402., 900.]);
    let c = camera(&h).unwrap();
    for p in population(&c, 2048, 2048) {
        let x = 612. + 900. * p.delta.x / p.delta.z;
        let y = 402. - 900. * p.delta.y / p.delta.z;
        assert!((0.0..1340.).contains(&x) && (0.0..866.).contains(&y));
    }
}

fn packed(v: Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

// A unit octahedron with flat normals. One shared index range for
// all instances, independent of the vehicle's current pose block.
fn add_mesh(frame: &mut RecordedFrame) -> Draw {
    frame.header.revision = frame.header.revision.wrapping_add(1).max(1);
    let first = frame.indices.len() as u32;
    for i in 0..8u32 {
        let axis = |v: Vec3, bit: u32| if i & (1 << bit) == 0 { v } else { v * -1. };
        let mut face = [axis(Vec3::X, 0), axis(Vec3::Y, 1), axis(Vec3::Z, 2)];
        if i.count_ones() % 2 == 1 {
            face.swap(1, 2);
        }
        let normal = packed((face[0] + face[1] + face[2]).normalized());
        for v in face {
            frame.indices.push(frame.vertices.len() as u32);
            frame.vertices.push(HullVertex {
                pos: packed(v),
                normal,
                color: if i < 4 { 0xf5b547ff } else { 0xc6e9ffff },
                part: 0,
                logical: 0,
                slot: 0,
            });
        }
    }
    Draw {
        first,
        count: 24,
        pose: [0.; 12],
        flex_start: 0,
        flex_count: 0,
    }
}

struct Candidate {
    delta: Vec3,
    radius: f64,
    expected: bool,
}

fn population(c: &Frustum, count: usize, visible: usize) -> Vec<Candidate> {
    let [width, height] = c.viewport.map(f64::from);
    let cols = (count as f64 * width / height).sqrt().ceil() as usize;
    let rows = count.div_ceil(cols);
    // An odd multiplier permutes these power-of-two populations.
    // Interleave the misses instead of putting them all at the end.
    (0..count)
        .map(|i| {
            let rank = i.wrapping_mul(0x9e3779b1).wrapping_add(23) & (count - 1);
            let expected = rank < visible;
            let mut x = (0.5 + (i % cols) as f64) * width / cols as f64;
            let mut y = (0.5 + (i / cols) as f64) * height / rows as f64;
            let mut depth = 2. + (rank % 251) as f64 / 100.;
            let mut radius = depth * 1.25 / c.focal;
            if !expected {
                match rank % 6 {
                    0 => x = -32.,
                    1 => x = width + 32.,
                    2 => y = -32.,
                    3 => y = height + 32.,
                    4 => depth = -depth,
                    _ => radius *= 0.01,
                }
            }
            let delta = c.forward * depth
                + c.right * ((x - f64::from(c.center.0)) * depth / c.focal)
                + c.up * ((f64::from(c.center.1) - y) * depth / c.focal);
            Candidate {
                delta,
                radius,
                expected,
            }
        })
        .collect()
}

fn select(c: &Frustum, population: &[Candidate], selected: &mut Vec<usize>) {
    selected.clear();
    for (id, p) in population.iter().enumerate() {
        if c.visible(p.delta, p.radius) {
            selected.push(id);
        }
    }
}

#[test]
fn the_matrix_selects_exactly_the_prescribed_ids_after_a_camera_cut() {
    for (forward, right) in [(Vec3::Z, Vec3::X), (Vec3::X, Vec3::Z * -1.)] {
        let c = Frustum {
            forward,
            right,
            up: Vec3::Y,
            center: (650., 581.),
            focal: 1024.,
            viewport: [1728., 1117.],
        };
        let mut selected = Vec::new();
        for n in SIZES {
            for rate in RATES {
                let visible = (n * rate + 50) / 100;
                let candidates = population(&c, n, visible);
                select(&c, &candidates, &mut selected);
                let expected: Vec<_> = candidates
                    .iter()
                    .enumerate()
                    .filter_map(|(i, p)| p.expected.then_some(i))
                    .collect();
                assert_eq!(selected.len(), visible);
                assert_eq!(selected, expected);
                // Reverse the camera without moving the population or
                // clearing the retained output storage between calls.
                let back = Frustum {
                    forward: c.forward * -1.,
                    right: c.right * -1.,
                    ..c
                };
                select(&back, &candidates, &mut selected);
                assert!(!selected.is_empty());
                assert!(selected.iter().all(|&id| !candidates[id].expected));
                select(&c, &candidates, &mut selected);
                assert_eq!(selected, expected);
            }
        }
    }
}

fn instance(mut mesh: Draw, id: usize, p: &Candidate) -> Draw {
    let (s, c) = (id as f64 * 2.399963229728653).sin_cos();
    let vectors = [
        p.delta,
        Vec3::new(c, 0., s) * p.radius,
        Vec3::Y * p.radius,
        Vec3::new(-s, 0., c) * p.radius,
    ];
    for (out, v) in mesh.pose.chunks_exact_mut(3).zip(vectors) {
        out.copy_from_slice(&packed(v));
    }
    mesh
}

fn main() -> io::Result<()> {
    let [file, directory]: [PathBuf; 2] = env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| io::Error::other("usage: view_workload INPUT.kfr OUTPUT_DIRECTORY"))?;
    let mut frame = RecordedFrame::load(&file)?;
    let c = camera(&frame.header)?;
    let stem = file
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::other("expected a UTF-8 filename"))?;
    fs::create_dir_all(&directory)?;
    let base = frame.draws.len();
    let mesh = add_mesh(&mut frame);
    println!(
        "instances,percent,visible,draws,bytes,checksum,cpu_p50_us,cpu_p95_us,cpu_p99_us,wall_p50_us,wall_p95_us,wall_p99_us"
    );
    for n in SIZES {
        let mut selected = Vec::with_capacity(n);
        for rate in RATES {
            let visible = (n * rate + 50) / 100;
            let candidates = population(&c, n, visible);
            let mut cpu = Vec::with_capacity(SAMPLES);
            let mut wall = Vec::with_capacity(SAMPLES);
            for i in 0..WARM + SAMPLES {
                let thread = thread_clock::thread_ns();
                let start = Instant::now();
                select(black_box(&c), black_box(&candidates), &mut selected);
                black_box(&selected);
                let elapsed = start.elapsed();
                let work = thread_clock::thread_ns() - thread;
                if i >= WARM {
                    cpu.push(work as f64 / 1000.);
                    wall.push(elapsed.as_secs_f64() * 1e6);
                }
            }
            assert_eq!(selected.len(), visible);
            assert!(
                selected.iter().copied().eq(candidates
                    .iter()
                    .enumerate()
                    .filter_map(|(i, p)| p.expected.then_some(i)))
            );
            frame.draws.truncate(base);
            frame.draws.extend(
                selected
                    .iter()
                    .map(|&id| instance(mesh, id, &candidates[id])),
            );
            let bytes = frame.encode()?;
            assert!(RecordedFrame::decode(&bytes)? == frame);
            let path = directory.join(format!("{stem}-{n}-{rate}.kfr"));
            fs::File::create_new(path)?.write_all(&bytes)?;
            let checksum = u32::from_le_bytes(bytes.last_chunk().copied().unwrap());
            print!(
                "{n},{rate},{visible},{},{},{checksum:08x}",
                frame.draws.len(),
                bytes.len()
            );
            for mut samples in [cpu, wall] {
                samples.sort_unstable_by(f64::total_cmp);
                for p in [50, 95, 99] {
                    print!(",{:.3}", samples[(p * SAMPLES).div_ceil(100) - 1]);
                }
            }
            println!();
        }
    }
    Ok(())
}
