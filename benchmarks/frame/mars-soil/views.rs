//! Near-flight views use the same rotating origin and terrain as Free Cam.
//! Export KFR inputs for the native --replay-frame path on the main thread.
use crate::{draw::Canvas, free_cam::Pose, spatial};
use astral_explorers::{
    craft::Craft,
    flight::{Body, Flight, Vec3},
    terrain::Terrain,
};

const SIZE: [u32; 2] = [1024, 640];
const LENS: f64 = 0.87;

fn view(name: &str, width: f32, height: f32) -> (Pose, Terrain) {
    use Body::*;
    let (body, lat, lon, altitude, pitch): (_, f64, f64, _, f64) = match name {
        "low" => (Mars, 10., 5., 1.25, 13.),
        "overhead" => (Mars, 10., 5., 7., 90.),
        "approach" => (Mars, 10., 5., 45., 55.),
        "slope" => (Mars, -13.095703125, -39.287109375, 6., 58.),
        "dusk" => (Mars, 47., 59., 1.6, 18.),
        "ice" => (Mars, 81.1, -5.5, 8., 72.),
        "frost" => (Mars, 79., 15., 8., 72.),
        "night" => (Mars, 10., -167., 7., 90.),
        "far" => (Mars, 10., 5., 2400., 70.),
        "seam-a" | "seam-b" | "cut" => (Mars, 0., 0., 8., 90.),
        "earth" => (Earth, 0., 0., 32., 62.),
        "moon" => (Moon, 0., 0., 7., 70.),
        "mercury" => (Mercury, 0., 0., 7., 70.),
        _ => panic!("unknown surface view {name}"),
    };
    let (s, c) = lon.to_radians().sin_cos();
    let (u, v) = lat.to_radians().sin_cos();
    let radial = Vec3::new(v * s, v * c, -u);
    let right = Vec3::new(c, -s, 0.);
    let (down, along) = pitch.to_radians().sin_cos();
    let forward = radial.cross(right) * along - radial * down;
    let mut terrain = Terrain::default();
    let mut eye = radial * (body.radius() + terrain.height(body, radial, 0.) + altitude);
    if name.starts_with("seam-") {
        // Exactly one pixel to the right on the tangent plane. The reduced
        // X coordinate must wrap from near +256 m to near -256 m.
        let step = altitude / (f64::from(SIZE[1]) * LENS);
        eye.x = 256. + if name == "seam-a" { -0.5 } else { 0.5 } * step;
        let up = eye.normalized();
        eye.y = body.radius() + terrain.height(body, up, 0.) + altitude;
    }
    if name == "cut" {
        // An impact record with the same radius/depth as a real crater.
        terrain.excavate(body, radial, 2.5, 0.55).unwrap();
        let mut data = terrain.encode();
        *data.last_mut().unwrap() = 1; // impact profile
        terrain = Terrain::decode(&data).unwrap();
        assert_eq!(terrain.surface(body, radial, 0.).scar, 1.);
    }
    let pose = Pose {
        body,
        eye,
        right,
        up: right.cross(forward),
        forward,
        center: (width / 2., height / 2.),
        focal: f64::from(height) * LENS,
    };
    (pose, terrain)
}

fn packet(name: &str) -> super::RecordedFrame {
    let mut i = super::test_input();
    i.dt = 0.;
    [i.width, i.height] = SIZE.map(|n| n as f32);
    let mut host = super::Host::new(Some(|i: &super::Input, f: &mut super::Frame| {
        let mut g = Canvas::new(f, i);
        let (pose, terrain) = view(name, g.w, g.h);
        let mut world = Flight::try_new(&Craft::default()).unwrap();
        world.set_terrain(terrain);
        spatial::free_scene(&mut g, &pose, Some(&world), false, false);
        assert!(!g.f.terrain.vertices.is_empty());
    }));
    host.draw(&i);
    host.into_record(super::Surface::new(i.width as u32, i.height as u32))
}

#[test]
fn seam_pair_straddles_reduced_origin() {
    let a = packet("seam-a").header.scene;
    let b = packet("seam-b").header.scene;
    assert!(a[84] > 255.9 && b[84] < -255.9);
    assert!((512. + b[84] - a[84] - 8. / (LENS as f32 * SIZE[1] as f32)).abs() < 0.00005);
}

#[test]
#[ignore = "set ASTRAL_SOIL_VIEWS to a fresh directory for native replay"]
fn export() {
    let dir = std::path::PathBuf::from(std::env::var_os("ASTRAL_SOIL_VIEWS").unwrap());
    std::fs::create_dir(&dir).unwrap();
    for name in [
        "low", "overhead", "approach", "slope", "dusk", "ice", "frost", "night", "far", "seam-a",
        "seam-b", "cut", "earth", "moon", "mercury",
    ] {
        let frame = packet(name);
        let scene = &frame.header.scene;
        println!(
            "{name}: origin {:?}, sun {:?}",
            &scene[84..87],
            &scene[39..42]
        );
        std::fs::write(dir.join(format!("{name}.kfr")), frame.encode().unwrap()).unwrap();
    }
}
