//! Full-panel T08 map frames at conjunction. No ship, flight step or HUD.
#[cfg(not(test))]
#[allow(dead_code)]
#[path = "../src/landscape.rs"]
mod landscape;

#[cfg(not(test))]
fn main() -> std::io::Result<()> {
    use Body::{Earth, Moon, Sun};
    use astral_explorers::{
        flight::{Body, Vec3},
        render::{Header, RecordedFrame},
        terrain::Terrain,
    };
    use landscape::{Landscape, View};
    use std::{f64::consts::TAU, fs, path::PathBuf};
    let mut args = std::env::args_os().skip(1);
    let out = PathBuf::from(args.next().expect("new output directory"));
    let (degrees, range): (f64, f64) = match args.next() {
        None => (0.25, 3.),
        Some(flag) if flag == "--coarse" => (1.2, 3.),
        Some(flag) if flag == "--distant" => (0.25, 24.),
        Some(_) => panic!("expected --coarse, --distant or no flag"),
    };
    assert!(args.next().is_none());
    // Keep the same projected disc radius when testing per-fragment
    // shadows on a far globe with a narrower field of view.
    let zoom = ((range * range - 1.) / 8.).sqrt();
    fs::create_dir(&out)?;
    let moon = Moon.relative_position(Earth, 0.).normalized();
    let sun = Sun.relative_position(Earth, 0.).normalized();
    let speed = TAU / Moon.period() - TAU / Earth.period();
    let conjunction = |dir: Vec3| {
        dir.dot(moon.clockwise())
            .atan2(dir.dot(moon))
            .rem_euclid(TAU)
            / speed
    };
    let solar = conjunction(sun);
    let lunar = conjunction(sun * -1.);
    for (name, target, time) in [
        ("solar", Earth, solar),
        ("ingress", Earth, solar - 5300.),
        ("partial", Moon, lunar + 5800.),
        ("total", Moon, lunar),
    ] {
        let forward = Sun.relative_position(target, time).normalized() * -1.;
        let right = forward.cross(Vec3::Z);
        let eye = forward * (-range * target.radius());
        let eyes = Body::ALL.map(|b| eye - b.relative_position(target, time));
        let view = View {
            axes: [right, Vec3::Z, forward],
            size: [1728., 1117.],
            focal: 1360. * zoom,
            angle: degrees.to_radians() / zoom,
            map: true,
            time,
        };
        let mut mesh = Landscape::default();
        let mut scene = [0.; 92];
        mesh.draw_system(&Terrain::default(), eyes, &view)
            .submit_map(&mut scene);
        assert_eq!(scene[46], f32::from(landscape::terrain_key(target)));
        assert!(scene[59] > 0. && scene[63] > 0.);
        let [w, h] = view.size.map(|v| v as f32);
        scene[0..7].copy_from_slice(&[w, h, 2., 0., 0., w, h]);
        for (base, b) in [(8, Earth), (12, Moon)] {
            let center = eyes[b as usize] * -1.;
            for (i, axis) in view.axes.iter().enumerate() {
                scene[base + i] = center.dot(*axis) as f32;
            }
            scene[base + 3] = b.radius() as f32;
        }
        scene[16..19].copy_from_slice(&[w * 0.5, h * 0.5, view.focal as f32]);
        for (slot, a) in scene[19..28].chunks_exact_mut(3).zip(view.axes) {
            slot.copy_from_slice(&[a.x as f32, a.y as f32, a.z as f32]);
        }
        scene[30] = 3.;
        let mut record = RecordedFrame {
            header: Header {
                pixels: [3456, 2234],
                viewport: [w, h],
                revision: 0,
                active_count: 0,
                active_flex: 0,
                scene,
            },
            terrain: mesh.vertices,
            trees: mesh.trees.models,
            sprites: mesh.trees.sprites,
            shapes: vec![],
            glyphs: vec![],
            vertices: vec![],
            indices: vec![],
            poses: vec![],
            draws: vec![],
            effects: vec![],
            albedo: vec![],
            thumbnails: vec![],
            thumbnail_pixels: vec![],
            portraits: vec![],
            portrait_draws: vec![],
        };
        println!("{name} t={time:.6} s, {} vertices", record.terrain.len());
        fs::write(out.join(format!("{name}.kfr")), record.encode()?)?;
        // Hold mesh, normals, albedo, view and exposure fixed at both
        // endpoints for a linear-light comparison of the resolved image.
        record.header.scene[63] *= 12.;
        fs::write(out.join(format!("{name}-dark.kfr")), record.encode()?)?;
        record.header.scene[56..68].fill(0.);
        fs::write(out.join(format!("{name}-clear.kfr")), record.encode()?)?;
    }
    Ok(())
}

#[cfg(all(test, metal_host))]
use astral_explorers as _;
