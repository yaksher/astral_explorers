// Narrow neutral-art check. Include the actual AEM1 loader and CPU thumbnail
// source, without compiling a game, simulation or native GPU host.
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
#[path = "../../../src/imported_mesh.rs"]
mod imported;

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let path = std::path::Path::new(&args[1]);
    let h: f32 = args[2].parse().unwrap();
    let mut assets = imported::Assets::default();
    let model = path.to_str().unwrap();
    assets.prepare(std::iter::once(model));
    let raw = std::fs::read(path.with_file_name("1.rgba")).unwrap();
    assert_eq!(assets.pixels, raw);
    let revision = assets.revision;
    assets.prepare(std::iter::once(model));
    assert_eq!(assets.revision, revision);

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    assert!(assets.append(model, &mut vertices, &mut indices, 0, h, 0));
    assert_eq!((vertices.len(), indices.len()), (1105, 6144));
    let lo = vertices
        .iter()
        .map(|v| v.pos[1])
        .fold(f32::INFINITY, f32::min);
    let hi = vertices
        .iter()
        .map(|v| v.pos[1])
        .fold(f32::NEG_INFINITY, f32::max);
    assert!((lo + h * 0.5).abs() < 1e-6);
    assert!((hi - h * 0.5).abs() < 1e-6);
    for v in &vertices {
        assert_eq!(v.part, imported::TEXTURED | 1 << 8);
        assert_eq!((v.logical, v.slot), (0, 0));
        assert!((v.normal.iter().map(|x| x * x).sum::<f32>() - 1.0).abs() < 1e-5);
    }
    assert!(indices.iter().all(|&i| (i as usize) < vertices.len()));

    let icon = imported::render_thumbnail(path).expect("actual thumbnail decoder");
    assert_eq!(icon.len(), 128 * 128 * 4);
    assert!(icon.chunks_exact(4).filter(|p| p[3] > 0).count() > 100);
    assert!(icon.chunks_exact(4).filter(|p| p[3] == 0).count() > 100);
    let corners = [0, 127, 128 * 127, 128 * 128 - 1];
    assert!(corners.into_iter().all(|i| icon[i * 4 + 3] == 0));
    std::fs::write(&args[3], icon).unwrap();
    println!(
        "Production AEM1 decoder, exact texture page, visual centering, indexed normals, texture flags and CPU thumbnail PASS"
    );
}
