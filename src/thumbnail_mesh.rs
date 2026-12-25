//! Some catalogues omit the PNG for a part. Render its AEM1 mesh once
//! without changing the assembly's resident geometry or texture layers.
use super::{ALBEDO_BYTES, MAX_BYTES, Model, Vertex, read};
use std::path::Path;

const SIDE: usize = 128;
const N: usize = 2 * SIDE; // four depth samples per output pixel

// Orthographic three-quarter view, looking down 15 degrees. Screen Y
// increases downwards and greater Z is nearer the viewer.
fn view([x, y, z]: [f32; 3]) -> [f32; 3] {
    let (s, c) = 30_f32.to_radians().sin_cos();
    let (t, d) = 15_f32.to_radians().sin_cos();
    let front = s * x + c * z;
    [c * x - s * z, t * front - d * y, d * front + t * y]
}

pub(crate) fn render(path: &Path) -> Option<Vec<u8>> {
    let model = Model::decode(path, &read(path, MAX_BYTES).ok()?).ok()?;
    // Bound temporary map storage even for an excessive material count.
    let maps: Vec<_> = model
        .maps
        .iter()
        .take(MAX_BYTES / ALBEDO_BYTES)
        .map(|p| {
            read(p, ALBEDO_BYTES)
                .ok()
                .filter(|v| v.len() == ALBEDO_BYTES)
        })
        .collect();
    rasterize(model, &maps)
}

fn frame(vertices: &mut [Vertex]) -> Option<()> {
    let mut lo = [f32::INFINITY; 2];
    let mut hi = [f32::NEG_INFINITY; 2];
    for v in &mut *vertices {
        v.pos = view(v.pos);
        for i in 0..2 {
            lo[i] = lo[i].min(v.pos[i]);
            hi[i] = hi[i].max(v.pos[i]);
        }
    }
    // Leave the same four-pixel margin as the converted icons.
    let scale = (N - 16) as f32 / (hi[0] - lo[0]).max(hi[1] - lo[1]);
    if !scale.is_finite() || scale <= 0. {
        return None;
    }
    for v in vertices {
        for i in 0..2 {
            v.pos[i] = (v.pos[i] - 0.5 * (lo[i] + hi[i])) * scale + SIDE as f32;
        }
    }
    Some(())
}

pub(super) fn rasterize(mut model: Model, maps: &[Option<Vec<u8>>]) -> Option<Vec<u8>> {
    frame(&mut model.vertices)?;
    let mut depth = vec![f32::NEG_INFINITY; N * N];
    let mut pixels = vec![[0_u8; 4]; N * N];
    // Bound overdraw for malformed meshes with many full-frame triangles.
    let mut budget = 256 * N * N;
    for tri in model.indices.as_chunks::<3>().0 {
        let vertices = tri.map(|i| model.vertices[i as usize]);
        let [[ax, ay, az], [bx, by, bz], [cx, cy, cz]] = vertices.map(|v| v.pos);
        let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
        if area.abs() < 1e-6 {
            continue;
        }
        let span = |a: f32, b: f32, c: f32| {
            (a.min(b).min(c) as usize)..(a.max(b).max(c).ceil() as usize).min(N)
        };
        let xs = span(ax, bx, cx);
        let ys = span(ay, by, cy);
        budget = budget.checked_sub(xs.len() * ys.len())?;
        let map = (vertices[0].part as usize)
            .checked_sub(1)
            .and_then(|i| maps.get(i))
            .and_then(Option::as_ref);
        let attrs = vertices.map(|v| {
            let [x, y, z] = view(v.normal);
            let light = 0.65 + 0.68 * (0.58 * x - 0.65 * y + 0.48 * z).max(0.);
            // As in the hull shader, convert signed fixed-point UVs before
            // interpolation. A texel spans two fixed-point units.
            [
                v.color as i16 as f32 * 0.5,
                (v.color >> 16) as i16 as f32 * 0.5,
                light,
            ]
        });
        for y in ys {
            for x in xs.clone() {
                let dx = x as f32 + 0.5 - ax;
                let dy = y as f32 + 0.5 - ay;
                let b = (dx * (cy - ay) - dy * (cx - ax)) / area;
                let c = (dy * (bx - ax) - dx * (by - ay)) / area;
                let a = 1. - b - c;
                let i = y * N + x;
                let z = a * az + b * bz + c * cz;
                if a.min(b).min(c) < -1e-6 || z <= depth[i] {
                    continue;
                }
                depth[i] = z;
                let interp = |k: usize| a * attrs[0][k] + b * attrs[1][k] + c * attrs[2][k];
                let mut rgb = super::super::HULL.to_be_bytes();
                if let Some(map) = map {
                    let texel = |k| (interp(k).floor() as i32 & 511) as usize;
                    let p = 4 * (texel(1) * 512 + texel(0));
                    rgb[..3].copy_from_slice(&map[p..p + 3]);
                }
                let light = interp(2);
                for channel in &mut rgb[..3] {
                    *channel = (*channel as f32 * light) as u8;
                }
                pixels[i] = rgb;
            }
        }
    }
    resolve(&pixels)
}

// Average only covered samples for straight RGB. Coverage supplies alpha.
fn resolve(pixels: &[[u8; 4]]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(SIDE * SIDE * 4);
    for y in (0..N).step_by(2) {
        for x in (0..N).step_by(2) {
            let i = y * N + x;
            let samples = [pixels[i], pixels[i + 1], pixels[i + N], pixels[i + N + 1]];
            let count = samples.iter().filter(|p| p[3] != 0).count() as u16;
            for k in 0..3 {
                let sum: u16 = samples.iter().map(|p| p[k] as u16).sum();
                out.push((sum / count.max(1)) as u8);
            }
            out.push(((count * 255 + 2) / 4) as u8);
        }
    }
    out.chunks_exact(4).any(|p| p[3] != 0).then_some(out)
}

#[test]
fn fallback_fits_the_mesh_and_depth_tests_wrapped_texture_samples() {
    // Two overlapping triangles. Draw the textured front face first.
    let mut model = Model {
        vertices: Vec::new(),
        indices: (0..6).collect(),
        maps: vec![],
        layers: vec![],
    };
    for part in [1, 0] {
        for [x, y] in [[-1., -1.], [1., -1.], [0., 1.]] {
            model.vertices.push(Vertex {
                pos: [x, y, part as f32 * 0.2],
                normal: [0., 0., 1.],
                color: (3 << 16) | 0xffff, // (-0.5, 1.5) in texels
                part,
                logical: 0,
                slot: 0,
            });
        }
    }
    let mut texture = vec![0; ALBEDO_BYTES];
    texture[4 * (512 + 511)] = 255;
    let rgba = rasterize(model, &[Some(texture)]).unwrap();
    let pixels = rgba.as_chunks::<4>().0;
    assert_eq!(pixels.len(), SIDE * SIDE);
    let [r, g, b, a] = pixels[(SIDE * SIDE + SIDE) / 2];
    assert!(r > 150);
    assert_eq!([g, b, a], [0, 0, 255]);
    assert!(pixels.iter().any(|p| (1..255).contains(&p[3])));
    for (i, p) in pixels.iter().enumerate() {
        if p[3] > 0 {
            assert!((4..SIDE - 4).contains(&(i % SIDE)));
            assert!((4..SIDE - 4).contains(&(i / SIDE)));
        }
    }
}
