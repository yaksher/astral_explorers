// Neutral artwork receipt: invoke the actual repository AEM1 loader and CPU
// thumbnail, without constructing a game or interacting with a physical part.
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
    for path in std::env::args().skip(1) {
        let p = std::path::Path::new(&path);
        let blob = std::fs::read(p).unwrap();
        let count = u32::from_le_bytes(blob[4..8].try_into().unwrap()) as usize;
        let n = u32::from_le_bytes(blob[8..12].try_into().unwrap()) as usize;
        let mut assets = imported::Assets::default();
        assets.prepare(std::iter::once(path.as_str()));
        let page = std::fs::read(p.with_file_name("1.rgba")).unwrap();
        assert_eq!(assets.pixels, page);
        let rev = assets.revision;
        assets.prepare(std::iter::once(path.as_str()));
        assert_eq!(assets.revision, rev);
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        // One normalized art height, exclusively a visual center transform.
        assert!(assets.append(&path, &mut vertices, &mut indices, 0, 1., 0));
        assert_eq!((vertices.len(), indices.len()), (count, n));
        assert!(indices.iter().all(|&i| (i as usize) < count));
        let low = vertices
            .iter()
            .map(|v| v.pos[1])
            .fold(f32::INFINITY, f32::min);
        let high = vertices
            .iter()
            .map(|v| v.pos[1])
            .fold(f32::NEG_INFINITY, f32::max);
        assert_eq!(low, -0.5);
        assert_eq!(high, 0.5);
        for v in &vertices {
            assert_eq!(v.part, imported::TEXTURED | 1 << 8);
            assert_eq!((v.logical, v.slot), (0, 0));
            assert!((v.normal.iter().map(|x| x * x).sum::<f32>() - 1.).abs() < 1e-5);
        }
        let icon = imported::render_thumbnail(p).expect("thumbnail decoder");
        assert_eq!(icon.len(), 128 * 128 * 4);
        let opaque = icon.chunks_exact(4).filter(|p| p[3] > 0).count();
        assert!(opaque > 100 && opaque < 128 * 128 - 100);
        assert!(
            [0, 127, 128 * 127, 128 * 128 - 1]
                .into_iter()
                .all(|i| icon[i * 4 + 3] == 0)
        );
        println!(
            "{}: loader, exact page, visual centre, flags, indices, cached revision and CPU thumbnail PASS ({opaque} covered pixels)",
            p.parent().unwrap().file_name().unwrap().to_string_lossy()
        );
    }
}
