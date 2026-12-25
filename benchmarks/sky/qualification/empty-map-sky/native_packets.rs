//! Exact frozen neutral map scenery geometry and uniform packets for native probe.
#[allow(dead_code)]
#[path = "src/landscape.rs"]
mod landscape;
use astral_explorers::{
    flight::{Body, Vec3},
    terrain::Terrain,
};
use landscape::{Landscape, View};
use std::io::{self, Write};
fn main() {
    let centers = Body::ALL.map(|b| b.position(0.));
    let selected = [
        (288usize, true),
        (290, true),
        (864, true),
        (298, false),
        (4896, false),
        (0, false),
    ];
    let mut out = io::BufWriter::new(io::stdout().lock());
    out.write_all(&(selected.len() as u32).to_le_bytes())
        .unwrap();
    let terrain = Terrain::default();
    for (id, eligible) in selected {
        let body = Body::ALL[id / 288];
        let rel = id % 288;
        let zoom = [2., 3., 8.][rel / 96];
        let yaw = (rel % 96 / 8) as f64 * std::f64::consts::TAU / 12.;
        let pitch = [-0.8_f64, -0.3, 0.3, 0.8][rel % 8 / 2];
        let pivot = [[720.0_f64, 450.], [800., 460.]][rel % 2];
        let delta = Vec3::new(
            yaw.sin() * pitch.cos(),
            yaw.cos() * pitch.cos(),
            pitch.sin(),
        ) * body.radius()
            * zoom;
        let eye = centers[body as usize] + delta;
        let forward = delta.normalized() * -1.;
        let right = forward.cross(Vec3::Z).normalized();
        let up = right.cross(forward);
        let eyes = centers.map(|c| eye - c);
        let w = 1440_f64;
        let h = 900_f64;
        let focal = h * 3_f64.sqrt() * 0.5;
        let view = View {
            axes: [right, up, forward],
            size: [
                2. * pivot[0].max(w - pivot[0]),
                2. * pivot[1].max(h - pivot[1]),
            ],
            focal,
            angle: 0.35_f64.to_radians(),
            map: true,
            time: 0.,
        };
        let mut mesh = Landscape::default();
        mesh.begin();
        let sky = mesh.draw_system(&terrain, eyes, &view);
        let mut scene = [0.; 92];
        scene[0] = w as f32;
        scene[1] = h as f32;
        // Neutral full-view rectangle, as Canvas::scene sets in the game.
        scene[2..7].copy_from_slice(&[2., 0., 0., w as f32, h as f32]);
        scene[16..19].copy_from_slice(&[pivot[0] as f32, pivot[1] as f32, focal as f32]);
        for (i, v) in [(19, right), (22, up), (25, forward)] {
            scene[i..i + 3].copy_from_slice(&[v.x as f32, v.y as f32, v.z as f32]);
        }
        for (i, b) in [(8, Body::Earth), (12, Body::Moon)] {
            let d = centers[b as usize] - eye;
            scene[i..i + 4].copy_from_slice(&[
                d.dot(right) as f32,
                d.dot(up) as f32,
                d.dot(forward) as f32,
                b.radius() as f32,
            ]);
        }
        scene[30] = 2.;
        sky.submit_map(&mut scene);
        assert!(
            mesh.vertices.len() > 0
                && mesh.vertices.len() % 81 == 0
                && mesh.trees.models.is_empty()
                && mesh.trees.sprites.is_empty()
        );
        let patches = (mesh.vertices.len() / 81) as u32;
        eprintln!("fixture {id} guard={eligible} body={body:?} patches={patches}");
        for value in [id as u32, eligible as u32, patches] {
            out.write_all(&value.to_le_bytes()).unwrap();
        }
        for f in scene {
            out.write_all(&f.to_le_bytes()).unwrap();
        }
        for v in &mesh.vertices {
            for f in v.view.into_iter().chain(v.normal).chain([v.material]) {
                out.write_all(&f.to_le_bytes()).unwrap();
            }
            out.write_all(&v.biome.to_le_bytes()).unwrap();
            out.write_all(&v.cover.to_le_bytes()).unwrap();
        }
    }
}
