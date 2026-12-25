// Narrow source-linked check of all optional desktop artwork files.
// No application, vehicle assembly, simulation or native graphics setup.
extern crate self as astral_explorers;
mod render {
    pub const ALBEDO_BYTES: usize = 512 * 512 * 4;
}
#[derive(Clone, Copy)]
struct Vertex {
    pos: [f32; 3],
    normal: [f32; 3],
    color: u32,
    part: u32,
    logical: u32,
    slot: u32,
}
const HULL: u32 = 0xebece6ff;
#[path = "../src/imported_mesh.rs"]
mod imported;
fn main() {
    let mut count = 0;
    for path in std::env::args().skip(1) {
        let p = std::path::Path::new(&path);
        let mesh = imported::visual_mesh(p).expect("bounded independent visual mesh");
        let icon = imported::render_visual_thumbnail(p).expect("actual visual thumbnail");
        assert_eq!(icon.len(), 128 * 128 * 4);
        let covered = icon.chunks_exact(4).filter(|rgba| rgba[3] > 0).count();
        assert!(covered > 24 && covered < 128 * 128);
        assert!(!mesh.vertices.is_empty() && !mesh.indices.is_empty());
        assert_eq!(mesh.pixels.len() % render::ALBEDO_BYTES, 0);
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.vertices.len())
        );
        assert!(mesh.vertices.iter().all(|v| {
            v.pos.iter().all(|x| x.is_finite())
                && (0.99..=1.01).contains(&v.normal.iter().map(|x| x * x).sum::<f32>())
        }));
        println!(
            "{}: {} vertices, {} indices, {} page(s), {} covered icon pixels PASS",
            path,
            mesh.vertices.len(),
            mesh.indices.len(),
            mesh.pixels.len() / render::ALBEDO_BYTES,
            covered
        );
        count += 1;
    }
    println!("{count} mapped artwork checks passed");
}
