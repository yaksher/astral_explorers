//! T08. The Mac helper transports the production host bytes to the GPU.
//! Keep the expected math and pixel coverage independent of its code.
use super::{SHADER, Vertex};
use crate::vehicle;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

const COUNT: usize = 65_537;
const SIDE: usize = 64;
const STRIDE: usize = 16 * 4;

#[repr(C)]
struct Instance {
    hull: vehicle::Vertex,
    // Metal aligns the matrix that follows to 16 bytes.
    padding: [u32; 2],
    // Contiguous columns, with different row and column increments.
    basis: [[f32; 4]; 4],
    tags: [u32; 4],
}

fn instance(i: u32) -> Instance {
    let a = i as f32;
    Instance {
        hull: vehicle::Vertex {
            pos: [a, a + 1., a * 2.],
            normal: [a + 10., a * 3., a + 15.],
            color: 0xd234_0000 ^ i,
            part: 0x10ab_0000 + i,
            logical: i + 341,
            slot: i * 7,
        },
        padding: [0; 2],
        basis: std::array::from_fn(|column| {
            std::array::from_fn(|row| a + (column * 21 + row * 5) as f32)
        }),
        tags: [
            !i,
            i.rotate_left(17),
            i.wrapping_mul(0x9e37_79b9),
            i ^ 0x5a5a_5a5a,
        ],
    }
}

fn validate_compute(bytes: &[u8], swapped: bool) {
    assert_eq!(bytes.len(), COUNT * STRIDE);
    let mut rejected = 0;
    for (id, row) in bytes.chunks_exact(STRIDE).enumerate() {
        let i = ((COUNT - id) % COUNT) as u32;
        // (1,2,4,8) sums to 15, and 0 + 2 + 8 + 24 = 34.
        let dot = i * 15 + 34 * 21;
        let mut expected = [
            i,
            i + 1,
            i * 2,
            0xd234_0000 ^ i,
            i + 10,
            i * 3,
            i + 15,
            0x10ab_0000 + i,
            dot,
            dot + 75,
            dot + 150,
            dot + 225,
            !i ^ (i + 341),
            i.rotate_left(17) ^ (i * 7),
            i.wrapping_mul(0x9e37_79b9),
            i ^ 0x5a5a_5a5a,
        ];
        let actual =
            std::array::from_fn(|k| u32::from_ne_bytes(row[4 * k..4 * k + 4].try_into().unwrap()));
        if swapped && i != 0 {
            assert_ne!(expected, actual, "undetected layout change at {id}");
            expected.swap(3, 7);
            rejected += 1;
        }
        assert_eq!(actual, expected, "record {id}");
    }
    assert_eq!(rejected, if swapped { COUNT - 1 } else { 0 });
}

const fn point(x: f32, y: f32, color: u32) -> Vertex {
    Vertex { x, y, color }
}

// No edge passes through a pixel center. Draw the nearer face first.
static TRIANGLES: [Vertex; 6] = [
    point(4., 6., 0xf51b_3780),
    point(56., 11., 0x11ef_218c),
    point(12., 54., 0x2529_fd61),
    point(7., 23., 0xf498_3caa),
    point(47., 5., 0xf498_3caa),
    point(55., 59., 0xf498_3caa),
];

fn shade(t: &[Vertex], x: f64, y: f64) -> Option<[u8; 4]> {
    let edges: [f64; 3] = std::array::from_fn(|i| {
        let a = t[(i + 1) % 3];
        let b = t[(i + 2) % 3];
        f64::from(b.x - a.x) * (y - f64::from(a.y)) - f64::from(b.y - a.y) * (x - f64::from(a.x))
    });
    assert!(!edges.contains(&0.));
    if edges.iter().any(|&e| e < 0.) {
        return None;
    }
    let area: f64 = edges.iter().sum();
    Some(std::array::from_fn(|channel| {
        let mut sum = 0.;
        for i in 0..3 {
            sum += edges[i] * f64::from(t[i].color.to_be_bytes()[channel]);
        }
        (sum / area).round() as u8
    }))
}

fn validate_draw(bytes: &[u8]) {
    assert_eq!(bytes.len(), SIDE * SIDE * 8);
    let (rgba, depth) = bytes.split_at(SIDE * SIDE * 4);
    let mut regions = [0; 4];
    let mut worst = 0;
    for (p, pixel) in rgba.chunks_exact(4).enumerate() {
        let x = (p % SIDE) as f64 + 0.5;
        let y = (p / SIDE) as f64 + 0.5;
        let front = shade(&TRIANGLES[..3], x, y);
        let back = shade(&TRIANGLES[3..], x, y);
        regions[usize::from(front.is_some()) + 2 * usize::from(back.is_some())] += 1;
        let (color, z) = match (front, back) {
            (Some(c), _) => (c, 0.75),
            (_, Some(c)) => (c, 0.25),
            _ => ([7, 17, 27, 255], 0.),
        };
        let actual = f32::from_ne_bytes(depth[p * 4..p * 4 + 4].try_into().unwrap());
        assert_eq!(actual, z, "depth at ({x},{y})");
        for (v, expected) in pixel.iter().zip(color) {
            let delta = v.abs_diff(expected);
            assert!(delta <= 1, "RGBA at ({x},{y}) {pixel:?} expected {color:?}");
            worst = worst.max(delta);
        }
    }
    assert!(regions.iter().all(|&n| n > 100));
    eprintln!("background, front, back, overlap = {regions:?}, maximum channel error {worst}");
}

fn metal_helper(name: &str, extra_shader: &str) -> (Command, PathBuf) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "astral-explorers-t08-{name}-{}-{id}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    let program = dir.join("check");
    let shader = dir.join("shader.metal");
    fs::write(&shader, [SHADER, "\n", extra_shader].concat()).unwrap();
    let mut compiler = Command::new("clang");
    compiler.args(["-O3", "-Wall", "-Wextra", "-Werror", "-fobjc-arc"]);
    compiler.args(["-framework", "Foundation", "-framework", "Metal"]);
    if matches!(name, "turnover" | "lunar" | "window" | "reload") {
        // This fixture also compiles the AppKit host and its callbacks.
        compiler.args(["-fblocks", "-Wno-unused-parameter"]);
        for framework in [
            "Cocoa",
            "QuartzCore",
            "MetalKit",
            "CoreText",
            "CoreGraphics",
            "ImageIO",
        ] {
            compiler.args(["-framework", framework]);
        }
    }
    let compiled = compiler
        .arg(format!("benchmarks/frame/{name}.m"))
        .arg("-o")
        .arg(&program)
        .status()
        .unwrap();
    assert!(compiled.success());
    let mut command = Command::new(program);
    command.arg(shader);
    (command, dir)
}

// Co-translate the camera and the craft across a rounding boundary at
// planetary distance. A premature conversion of the craft origin to f32
// jumps by at least one metre for one centimetre of motion.
fn lunar_views(time: f64) -> (super::Frame, [super::Scene; 3]) {
    use crate::{
        draw::{Canvas, rect},
        spatial::{FlightCamera, pilot},
    };
    use astral_explorers::{
        craft::Craft,
        flight::{Body, Flight, MOON_RADIUS, Vec3, moon_pos},
    };

    let craft = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.orbit_test();
    f.body = Body::Moon;
    f.time = time;
    let center = moon_pos(f.time) + Vec3::Y * (MOON_RADIUS + 67_000.);
    let low = center.y as f32;
    let mid = (f64::from(low) + f64::from(low.next_up())) * 0.5;
    let (before, after) = (mid - 0.005, mid + 0.005);
    let rounded_step = after as f32 - before as f32;
    assert_eq!(rounded_step, low.next_up() - low);
    assert!(rounded_step >= 1.);
    let mut input = super::test_input();
    [input.width, input.height] = [1728., 1117.];
    input.dt = 0.;
    let mut frame = super::Frame::default();
    let mut camera = FlightCamera::default();
    camera.set_view("free", 1.4).unwrap();
    let mut view = |y| {
        f.pos = Vec3 { y, ..center };
        let mut g = Canvas::new(&mut frame, &input);
        let area = rect(0., 77., g.w, g.h - 330.);
        g.scene(1, area, 0.);
        let group = f.group(f.stages().len() - 1);
        let cam = pilot(&mut g, area, &mut camera, group, &f);
        (cam.project(0., 0., 0.), frame.scene)
    };
    let (tip_a, a) = view(before);
    let (tip_b, b) = view(after);
    assert_eq!(tip_a, tip_b);
    assert_eq!(a[20..35], b[20..35], "camera basis and projection");
    assert_eq!(a[56..68], b[56..68], "eye-relative model transform");
    let motion = (a[84] - b[84]).hypot(a[85] - b[85]);
    assert!((motion - 0.01).abs() < 0.00004, "ground moved {motion} m");
    assert!(frame.model.active_count > 0);
    assert!(!f.under_thrust());
    let mut early = b;
    // Leave camera tracking in double precision, but replace the true
    // subject displacement with the displacement of the rounded origins.
    early[57] += rounded_step - (after - before) as f32;
    (frame, [a, b, early])
}

#[test]
fn t08_centimeter_motion_near_lune() {
    // Full-scale Y here has a 32 m f32 spacing.
    lunar_views(24_000.);
    lunar_views(lunar_readback_time());
}

fn lunar_readback_time() -> f64 {
    use astral_explorers::flight::{Body, MOON_ORBIT, moon_pos};
    use std::f64::consts::TAU;
    // Keep the deliberately misrounded control inside the viewport.
    // Select a point on the real orbit with Y = 12 Mm (1 m f32 spacing).
    // The other axis still spans almost the full Earth–Moon distance.
    let start = moon_pos(0.);
    let phase = (12_000_000. / MOON_ORBIT).acos();
    let time = (phase - start.x.atan2(start.y)).rem_euclid(TAU) / TAU * Body::Moon.period();
    let y = moon_pos(time).y as f32;
    assert_eq!(y.next_up() - y, 1.);
    time
}

#[test]
#[ignore = "needs a Metal device and the macOS SDK"]
fn t08_metal_centimeter_motion_near_lune() {
    let (frame, scenes) = lunar_views(lunar_readback_time());
    let model = &frame.model;
    let hull = &model.mesh.vertices[..];
    let indices = &model.mesh.indices[..model.active_count];
    let flex = &model.flex[..model.active_flex];
    let mut bytes = Vec::new();
    for n in [hull.len(), indices.len(), flex.len()] {
        bytes.extend(u32::try_from(n).unwrap().to_ne_bytes());
    }
    // No terrain, debris or interface. Only the vehicle writes depth.
    for v in hull {
        for x in v.pos.into_iter().chain(v.normal) {
            bytes.extend(x.to_ne_bytes());
        }
        bytes.extend(v.color.to_ne_bytes());
        bytes.extend(v.part.to_ne_bytes());
        bytes.extend(v.logical.to_ne_bytes());
        bytes.extend(v.slot.to_ne_bytes());
    }
    for i in indices {
        bytes.extend(i.to_ne_bytes());
    }
    for x in flex.iter().flatten().chain(scenes.iter().flatten()) {
        bytes.extend(x.to_ne_bytes());
    }
    let (mut helper, dir) = metal_helper("lunar", "");
    let mut child = helper.stdin(Stdio::piped()).spawn().unwrap();
    let written = child.stdin.take().unwrap().write_all(&bytes);
    let status = child.wait().unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(status.success(), "Metal lunar helper exited with {status}");
    written.unwrap();
}

fn reload_shaders(mode: &str) {
    let (mut helper, dir) = metal_helper("reload", "");
    // Edit a private copy. The sources in the checkout remain untouched.
    let root = dir.join("shaders");
    fs::create_dir(&root).unwrap();
    for file in fs::read_dir("native").unwrap() {
        let file = file.unwrap();
        if file.path().extension().is_some_and(|ext| ext == "metal") {
            fs::copy(file.path(), root.join(file.file_name())).unwrap();
        }
    }
    let status = helper.arg(root).arg(mode).status().unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(status.success(), "Metal reload helper exited with {status}");
}

#[test]
#[ignore = "needs a Metal device and the macOS SDK"]
fn t08_metal_shader_replacement() {
    reload_shaders("faults");
}

#[test]
#[ignore = "Metal shader exercise with 100 clean reference processes"]
fn t09_shader_replacement_stress() {
    reload_shaders("repeat");
}

#[test]
#[ignore = "requires Metal and compiles 100 distinct sources twice"]
fn t09_shader_library_residency() {
    reload_shaders("libraries");
}

#[test]
#[ignore = "requires an awake display, opens a temporary AppKit window"]
fn t08_window_presentation_resize_and_minimize() {
    let (mut helper, dir) = metal_helper("window", "");
    let status = helper.status().unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(status.success(), "Metal window helper exited with {status}");
}

#[test]
#[ignore = "needs a Metal device and the macOS SDK"]
fn t08_metal_resource_turnover() {
    let (mut helper, dir) = metal_helper("turnover", "");
    let status = helper.status().unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(
        status.success(),
        "Metal turnover helper exited with {status}"
    );
}

#[test]
#[ignore = "needs a Metal device and the macOS SDK"]
fn t08_metal_draw_and_layout() {
    let (mut helper, dir) = metal_helper(
        "contract",
        include_str!("../benchmarks/frame/contract.metal"),
    );
    let records: Vec<_> = (0..COUNT as u32).map(instance).collect();
    const {
        assert!(size_of::<Instance>() == 128);
        assert!(size_of::<Vertex>() == 12);
    }
    // SAFETY: repr(C) records consist entirely of initialized 4-byte
    // words. The size checks rule out all padding. Both arrays stay live
    // and immutable until the bytes have been written to the pipe.
    let (draw, inputs) = unsafe {
        (
            std::slice::from_raw_parts(TRIANGLES.as_ptr().cast::<u8>(), size_of_val(&TRIANGLES)),
            std::slice::from_raw_parts(records.as_ptr().cast::<u8>(), size_of_val(&records[..])),
        )
    };
    let mut child = helper
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let written = input.write_all(draw).and_then(|()| input.write_all(inputs));
    drop(input);
    let result = child.wait_with_output().unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(
        result.status.success(),
        "Metal helper exited with {}",
        result.status
    );
    written.unwrap();
    let (ok, rest) = result.stdout.split_at(COUNT * STRIDE);
    let (wrong, pixels) = rest.split_at(COUNT * STRIDE);
    validate_compute(ok, false);
    validate_compute(wrong, true);
    validate_draw(pixels);
}
