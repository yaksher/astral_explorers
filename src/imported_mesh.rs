//! The local converter emits one AEM1 mesh per part and shared RGBA8 maps.
//! Keep only the models referenced by this assembly and its detached hardware.
//! Moving a part or rebuilding its mesh after damage requires no file reads.
use super::Vertex;
#[path = "thumbnail_mesh.rs"]
mod thumbnail;
use astral_explorers::render::ALBEDO_BYTES;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};
pub(crate) use thumbnail::render as render_thumbnail;

// Bits 8..15 carry the one-based texture layer instead of a gear hinge
// offset. Bits 25..26 carry soot instead of a fin station. Never set bit 27.
pub(super) const TEXTURED: u32 = 1 << 24;
const MAX_BYTES: usize = 16 << 20;
const MAX_LAYERS: usize = u8::MAX as usize;

#[derive(Default)]
pub struct Assets {
    models: BTreeMap<String, Option<Model>>,
    pub pixels: Vec<u8>,
    pub revision: u64,
}

struct Model {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    maps: Vec<PathBuf>,
    layers: Vec<u32>,
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid AEM1 mesh")
}

fn read(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(invalid());
    }
    Ok(bytes)
}

impl Model {
    fn decode(path: &Path, bytes: &[u8]) -> io::Result<Self> {
        let data = bytes.strip_prefix(b"AEM1").ok_or_else(invalid)?;
        if data.len() < 12 {
            return Err(invalid());
        }
        let word = |b: &[u8]| u32::from_le_bytes(b[..4].try_into().unwrap());
        let count = word(data) as usize;
        let n = word(&data[4..]) as usize;
        let layers = word(&data[8..]) as usize;
        if count == 0
            || n == 0
            || !n.is_multiple_of(3)
            || layers > MAX_LAYERS
            || data.len() != 12 + 36 * count + 4 * n + 4 * layers
        {
            return Err(invalid());
        }
        let (points, tail) = data[12..].split_at(count * 36);
        let (triangles, paths) = tail.split_at(n * 4);
        let mut vertices = Vec::with_capacity(count);
        for p in points.chunks_exact(36) {
            let f = |i: usize| f32::from_bits(word(&p[i * 4..]));
            let pos = [f(0), f(1), f(2)];
            let normal = [f(3), f(4), f(5)];
            let layer = word(&p[32..]);
            if !pos.into_iter().all(|x| x.abs() <= 10_000.)
                || !(0.99..=1.01).contains(&normal.into_iter().map(|x| x * x).sum::<f32>())
                || !f(6).is_finite()
                || !f(7).is_finite()
                || layer as usize > layers
            {
                return Err(invalid());
            }
            // Signed fixed point preserves tiling, with half-texel steps
            // over 64 repeats. The shader expands it before interpolation.
            let uv = |v: f32| (v * 1024.).round() as i16 as u16 as u32;
            vertices.push(Vertex {
                pos,
                normal,
                color: if layer == 0 {
                    super::HULL
                } else {
                    uv(f(6)) | uv(f(7)) << 16
                },
                part: layer,
                logical: 0,
                slot: 0,
            });
        }
        let indices: Vec<_> = triangles.chunks_exact(4).map(word).collect();
        if indices.iter().any(|&i| i as usize >= count)
            || indices.chunks_exact(3).any(|tri| {
                let page = vertices[tri[0] as usize].part;
                tri[1..].iter().any(|&i| vertices[i as usize].part != page)
            })
        {
            return Err(invalid());
        }
        let maps = paths
            .chunks_exact(4)
            .map(|b| path.with_file_name(format!("{}.rgba", word(b))))
            .collect();
        Ok(Self {
            vertices,
            indices,
            maps,
            layers: vec![0; layers],
        })
    }
}

impl Assets {
    pub fn prepare<'a>(&mut self, paths: impl Iterator<Item = &'a str>) {
        let mut wanted: Vec<_> = paths.filter(|p| !p.is_empty()).collect();
        wanted.sort_unstable();
        wanted.dedup();
        if self
            .models
            .keys()
            .map(String::as_str)
            .eq(wanted.iter().copied())
        {
            return;
        }
        self.models
            .retain(|path, _| wanted.binary_search(&path.as_str()).is_ok());
        for name in wanted {
            self.models.entry(name.to_owned()).or_insert_with(|| {
                let path = Path::new(name);
                read(path, MAX_BYTES)
                    .and_then(|b| Model::decode(path, &b))
                    .map_err(|e| {
                        eprintln!("Local part model {name}: {e}");
                    })
                    .ok()
            });
        }
        self.pixels.clear();
        if self.models.is_empty() {
            self.pixels.shrink_to_fit();
        }
        let mut pages = BTreeMap::new();
        for model in self.models.values_mut().flatten() {
            for (path, layer) in model.maps.iter().zip(&mut model.layers) {
                *layer = *pages.entry(path).or_insert_with(|| {
                    if self.pixels.len() / ALBEDO_BYTES == MAX_LAYERS {
                        eprintln!("Local texture array full, skipping {}", path.display());
                        return 0;
                    }
                    let Ok(bytes) = read(path, ALBEDO_BYTES) else {
                        eprintln!("Cannot read local texture {}", path.display());
                        return 0;
                    };
                    if bytes.len() != ALBEDO_BYTES {
                        eprintln!("Invalid local texture size {}", path.display());
                        return 0;
                    }
                    self.pixels.extend(bytes);
                    (self.pixels.len() / ALBEDO_BYTES) as u32
                });
            }
        }
        self.revision += 1;
    }

    pub(super) fn append(
        &self,
        path: &str,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
        part: u32,
        height: f32,
        wear: u8,
    ) -> bool {
        let Some(Some(model)) = self.models.get(path) else {
            return false;
        };
        let base = vertices.len() as u32;
        let soot = (u32::from(wear.min(100)) * 3 + 50) / 100;
        vertices.extend(model.vertices.iter().map(|&source| {
            let mut v = source;
            v.pos[1] -= height * 0.5;
            v.part = part;
            if source.part != 0 {
                let page = model.layers[source.part as usize - 1];
                if page == 0 {
                    v.color = super::HULL;
                } else {
                    v.part |= TEXTURED | (page << 8) | (soot << 25);
                }
            }
            v
        }));
        indices.extend(model.indices.iter().map(|i| base + *i));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn triangle() -> Vec<u8> {
        let mut bytes = b"AEM1".to_vec();
        for n in [3_u32, 3, 1] {
            bytes.extend(n.to_le_bytes());
        }
        for (x, y) in [(-0.25_f32, 0.5_f32), (0.5, 0.), (0., -0.5)] {
            for f in [x, y, 0., 0., 0., 1., x, y] {
                bytes.extend(f.to_le_bytes());
            }
            bytes.extend(1_u32.to_le_bytes());
        }
        for n in [0_u32, 1, 2, 42] {
            bytes.extend(n.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn bad_lengths_geometry_and_layers_never_reach_the_renderer() {
        let bytes = triangle();
        let decode = |b: &[u8]| Model::decode(Path::new("example.aem"), b);
        assert!(decode(&bytes).is_ok());
        for end in 0..bytes.len() {
            assert!(decode(&bytes[..end]).is_err());
        }
        for (offset, n) in [
            (0, 0),
            (4, u32::MAX),
            (8, 4),
            (12, 0),
            (16, f32::NAN.to_bits()),
            (48, 2),
            (84, 0),
            (124, 3),
        ] {
            let mut bad = bytes.clone();
            bad[offset..offset + 4].copy_from_slice(&n.to_le_bytes());
            assert!(decode(&bad).is_err(), "offset {offset}");
        }
    }

    #[test]
    fn multiple_parts_share_a_page_and_keep_picking_and_signed_uvs() {
        let dir = std::env::temp_dir().join(format!("astral-mesh-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let a = dir.join("a.aem");
        let b = dir.join("b.aem");
        fs::write(&a, triangle()).unwrap();
        fs::write(&b, triangle()).unwrap();
        fs::write(dir.join("42.rgba"), vec![72; ALBEDO_BYTES]).unwrap();
        let (a, b) = (a.to_str().unwrap(), b.to_str().unwrap());
        let mut assets = Assets::default();
        assets.prepare([a, b, a].into_iter());
        assert_eq!(assets.pixels.len(), ALBEDO_BYTES);
        assert_eq!(assets.pixels[0], 72);
        fs::remove_dir_all(dir).unwrap();
        assets.prepare([b, a].into_iter());
        assert_eq!(assets.revision, 1);
        let (mut v, mut i) = (Vec::new(), Vec::new());
        for (name, id) in [(a, 3), (b, 8)] {
            assert!(assets.append(name, &mut v, &mut i, id, 1., 0));
        }
        assert_eq!(i, [0, 1, 2, 3, 4, 5]);
        assert_eq!(v[0].pos, [-0.25, 0., 0.]);
        assert_eq!(v[0].part, TEXTURED | (1 << 8) | 3);
        assert_eq!(v[3].part, TEXTURED | (1 << 8) | 8);
        assert_eq!(v[0].color as i16, -256);
        assert_eq!(v[0].color >> 16, 512);
        assets.prepare(std::iter::empty());
        assert!(assets.pixels.is_empty());
    }

    #[test]
    #[ignore = "requires a locally converted part catalogue"]
    fn installed_catalogue_meshes() {
        use super::super::{Mesh, build};
        use astral_explorers::craft::{Instance, parts};
        let mut mesh = Mesh::default();
        let mut maps = std::collections::BTreeSet::new();
        let (mut models, mut triangles, mut textured) = (0, 0, 0);
        for &part in parts().iter().filter(|p| !p.spec().model.is_empty()) {
            let path = part.spec().model.as_ref();
            let item = Instance {
                index: 5,
                part,
                wing: None,
                gimbal_limit: 100,
                x: 2.,
                z: 1.,
                depth: 3.,
                angle: 0.2,
                column: 0,
                exposed: true,
                firing: false,
                pose: Default::default(),
                mount: None,
                floating: false,
            };
            mesh.imports.prepare(std::iter::once(path));
            build(&mut mesh, &[item], false, &[25], &[], None);
            let model = mesh.imports.models[path]
                .as_ref()
                .expect("failed to decode mesh");
            assert!(model.layers.iter().all(|&layer| layer > 0), "{path}");
            assert_eq!(mesh.indices, model.indices, "{path}");
            assert!(
                mesh.vertices
                    .iter()
                    .all(|v| v.logical == 5 && v.pos.into_iter().all(f32::is_finite))
            );
            maps.extend(model.maps.iter().cloned());
            models += 1;
            triangles += mesh.indices.len() / 3;
            textured += mesh
                .vertices
                .iter()
                .filter(|v| v.part & TEXTURED != 0)
                .count();
        }
        eprintln!(
            "{models} models, {} textures, {triangles} triangles, {textured} textured vertices",
            maps.len()
        );
        assert!(models > 0 && textured > 0);
    }
}
