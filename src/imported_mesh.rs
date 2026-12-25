//! The local converter emits one AEM1 mesh per part and shared RGBA8 maps.
//! Keep only the models referenced by this assembly and its detached hardware.
//! Moving a part or rebuilding its mesh after damage requires no file reads.
use super::Vertex;
#[path = "art_seam_math.rs"]
#[allow(dead_code)]
pub(super) mod seam_math;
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
const MAX_ASSEMBLY_ART_LAYERS: usize = 32;
const MAX_ASSEMBLY_ART_MODELS: usize = 32;
const MAX_ASSEMBLY_ART_VERTICES: usize = 300_000;
const MAX_ASSEMBLY_ART_INDICES: usize = 900_000;

#[derive(Default)]
pub struct Assets {
    models: BTreeMap<String, Option<Model>>,
    assembly_paths: Vec<PathBuf>,
    assembly_models: BTreeMap<PathBuf, AssemblyArt>,
    pub pixels: Vec<u8>,
    pub revision: u64,
}

struct Model {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    maps: Vec<PathBuf>,
    layers: Vec<u32>,
}

struct AssemblyArt {
    model: Model,
    center: [f32; 3],
    upper: f32,
    width: f32,
    height: f32,
    seams: Option<seam_math::Metadata>,
}

impl AssemblyArt {
    fn new(model: Model, path: &Path) -> Option<Self> {
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for &index in &model.indices {
            let position = model.vertices[index as usize].pos;
            for axis in 0..3 {
                lo[axis] = lo[axis].min(position[axis]);
                hi[axis] = hi[axis].max(position[axis]);
            }
        }
        let center: [f32; 3] = std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5);
        let height = hi[1] - lo[1];
        let width = model
            .indices
            .iter()
            .map(|&i| {
                let [x, _, z] = model.vertices[i as usize].pos;
                2. * (x - center[0]).hypot(z - center[2])
            })
            .fold(0., f32::max);
        if width < 1e-4 || height < 1e-4 {
            return None;
        }
        let seams = read_art_seams(path)
            .filter(|m| valid_art_seams(m, &model.vertices, center, lo[1], hi[1], width));
        Some(Self {
            model,
            center,
            upper: hi[1],
            width,
            height,
            seams,
        })
    }

    fn fit(&self, pos: [f32; 3], normal: [f32; 3], dimensions: [f32; 2]) -> ([f32; 3], [f32; 3]) {
        let width = dimensions[0] / self.width;
        let height = dimensions[1] / self.height;
        let [x, y, z] = pos;
        let [nx, ny, nz] = normal;
        let p = [
            (x - self.center[0]) * width,
            (y - self.upper) * height,
            (z - self.center[2]) * width,
        ];
        let normal = [nx / width, ny / height, nz / width];
        let length = normal.into_iter().map(|v| v * v).sum::<f32>().sqrt();
        (p, normal.map(|v| v / length))
    }
}

// The desktop caches this tiny optional metadata with the original artwork.
// Standalone source-linked tools still use the ordinary AEM decoder without
// requiring the desktop feature or an additional Rust dependency.
#[cfg(feature = "desktop")]
fn read_art_seams(model: &Path) -> Option<seam_math::Metadata> {
    let path = model.with_file_name("seams.json");
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    serde_json::from_slice(&read(&path, 64 << 10).ok()?).ok()
}

#[cfg(not(feature = "desktop"))]
fn read_art_seams(_: &Path) -> Option<seam_math::Metadata> {
    None
}

fn valid_art_seams(
    metadata: &seam_math::Metadata,
    vertices: &[Vertex],
    center: [f32; 3],
    lower: f32,
    upper: f32,
    width: f32,
) -> bool {
    // This authoring schema assumes a circular source centered on local Y.
    // Do not extrapolate beyond the original cosmetic radial fit envelope.
    let eps = (width.max(upper - lower) * 1e-5).max(1e-7);
    if !metadata.valid(vertices.len()) || center[0].abs() > eps || center[2].abs() > eps {
        return false;
    }
    for (end, y, top) in [
        (&metadata.lower, lower, false),
        (&metadata.upper, upper, true),
    ] {
        if end.radius > width * 0.5 + eps {
            return false;
        }
        let mid = (lower + upper) * 0.5;
        let mut full_rim = false;
        for &run in &end.runs {
            if run.weight == 0. {
                continue;
            }
            for v in &vertices[run.first as usize..(run.first + run.count) as usize] {
                if (top && v.pos[1] < mid - eps)
                    || (!top && v.pos[1] > mid + eps)
                    || seam_math::changed_vertex(v.pos, v.normal, end.radius, run, top).is_none()
                {
                    return false;
                }
                full_rim |= run.weight == 1.
                    && run.normal == seam_math::EndNormal::Radial
                    && (v.pos[1] - y).abs() <= eps;
            }
        }
        if !full_rim {
            return false;
        }
    }
    true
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

// The texture array retains its allocation across assembly changes.
// Read one bounded page directly into its unused tail instead of allocating
// and then copying a second 1 MiB buffer for each unique map.
fn append_page(path: &Path, pixels: &mut Vec<u8>) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let start = pixels.len();
    let result = (|| {
        pixels.try_reserve(ALBEDO_BYTES).map_err(io::Error::other)?;
        let count = (&mut file).take(ALBEDO_BYTES as u64).read_to_end(pixels)?;
        if count != ALBEDO_BYTES {
            return Ok(false);
        }
        // As in read(path, ALBEDO_BYTES), reject even one extra byte,
        // but do not grow a full page array just to make this probe.
        let mut extra = [0];
        loop {
            match file.read(&mut extra) {
                Ok(0) => return Ok(true),
                Ok(_) => return Err(invalid()),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            }
        }
    })();
    if !matches!(result, Ok(true)) {
        pixels.truncate(start);
    }
    result
}

// Small arrays benefit from reading directly into their final pages;
// larger arrays were faster or comparable with the existing temporary
// page path in paired release measurements. Count at most eight unique
// names, ignoring shared pages and stopping immediately at the ninth.
fn small_page_set<'a>(models: impl Iterator<Item = &'a Model>) -> bool {
    let mut seen = [None; 8];
    let mut count = 0;
    for path in models.flat_map(|model| model.maps.iter().map(PathBuf::as_path)) {
        if seen[..count].contains(&Some(path)) {
            continue;
        }
        if count == seen.len() {
            return false;
        }
        seen[count] = Some(path);
        count += 1;
    }
    true
}

fn read_page(path: &Path, pixels: &mut Vec<u8>, direct: bool) -> io::Result<bool> {
    if direct {
        return append_page(path, pixels);
    }
    let bytes = read(path, ALBEDO_BYTES)?;
    if bytes.len() != ALBEDO_BYTES {
        return Ok(false);
    }
    pixels.extend(bytes);
    Ok(true)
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

/// A bounded independent stock-art model. The optional assembly renderer
/// uses the same strict loader as the preview. Require complete regular texture pages
/// rather than substituting the imported-model missing-page fallback.
fn read_visual(path: &Path) -> Option<(Model, Vec<Option<Vec<u8>>>)> {
    if !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let bytes = read(path, MAX_BYTES).ok()?;
    if bytes.get(..4) != Some(b"AEM1") {
        return None;
    }
    let word = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
    };
    if word(4)? > 100_000 || word(8)? > 300_000 || word(12)? > 16 {
        return None;
    }
    let model = Model::decode(path, &bytes).ok()?;
    let mut maps = Vec::with_capacity(model.maps.len());
    for page in &model.maps {
        // Paths are numeric sibling files from the validated AEM decoder.
        // Reject indirect files here even if a symlink has the right size.
        let meta = page.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() != ALBEDO_BYTES as u64 {
            return None;
        }
        let bytes = read(page, ALBEDO_BYTES).ok()?;
        if bytes.len() != ALBEDO_BYTES {
            return None;
        }
        maps.push(Some(bytes));
    }
    Some((model, maps))
}

pub(crate) struct VisualMesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub pixels: Vec<u8>,
}

pub(crate) fn visual_mesh(path: &Path) -> Option<VisualMesh> {
    let (mut model, maps) = read_visual(path)?;
    // The preview frames independent artwork from its own bounds; no
    // fictional stock dimensions or assembly transforms are used here.
    for v in &mut model.vertices {
        if v.part != 0 {
            v.part = TEXTURED | (v.part << 8);
        }
    }
    let pixels = maps.into_iter().flatten().flatten().collect();
    Some(VisualMesh {
        vertices: model.vertices,
        indices: model.indices,
        pixels,
    })
}

pub(crate) fn render_visual_thumbnail(path: &Path) -> Option<Vec<u8>> {
    let (model, maps) = read_visual(path)?;
    thumbnail::rasterize(model, &maps)
}

impl Assets {
    pub fn prepare<'a>(&mut self, paths: impl Iterator<Item = &'a str>) {
        self.prepare_with_visuals(paths, std::iter::empty());
    }

    pub(crate) fn prepare_with_visuals<'a>(
        &mut self,
        paths: impl Iterator<Item = &'a str>,
        artwork: impl Iterator<Item = &'a Path>,
    ) {
        let mut visual: Vec<_> = artwork.collect();
        visual.sort_unstable();
        visual.dedup();
        visual.truncate(MAX_ASSEMBLY_ART_MODELS);
        let mut wanted: Vec<_> = paths.filter(|p| !p.is_empty()).collect();
        wanted.sort_unstable();
        wanted.dedup();
        if self
            .models
            .keys()
            .map(String::as_str)
            .eq(wanted.iter().copied())
            && self
                .assembly_paths
                .iter()
                .map(PathBuf::as_path)
                .eq(visual.iter().copied())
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
        let direct = small_page_set(self.models.values().flatten());
        let mut pages = BTreeMap::new();
        for model in self.models.values_mut().flatten() {
            for (path, layer) in model.maps.iter().zip(&mut model.layers) {
                *layer = *pages.entry(path).or_insert_with(|| {
                    if self.pixels.len() / ALBEDO_BYTES == MAX_LAYERS {
                        eprintln!("Local texture array full, skipping {}", path.display());
                        return 0;
                    }
                    match read_page(path, &mut self.pixels, direct) {
                        Ok(true) => (self.pixels.len() / ALBEDO_BYTES) as u32,
                        Ok(false) => {
                            eprintln!("Invalid local texture size {}", path.display());
                            0
                        }
                        Err(_) => {
                            eprintln!("Cannot read local texture {}", path.display());
                            0
                        }
                    }
                });
            }
        }
        self.assembly_paths.clear();
        self.assembly_paths
            .extend(visual.iter().map(|path| path.to_path_buf()));
        self.assembly_models.clear();
        let first_art_layer = self.pixels.len() / ALBEDO_BYTES;
        let mut vertices = 0;
        let mut indices = 0;
        for path in visual {
            let Some((model, maps)) = read_visual(path) else {
                continue;
            };
            let Some(mut art) = AssemblyArt::new(model, path) else {
                continue;
            };
            let layers = self.pixels.len() / ALBEDO_BYTES;
            if layers + maps.len() > MAX_LAYERS.min(first_art_layer + MAX_ASSEMBLY_ART_LAYERS)
                || vertices + art.model.vertices.len() > MAX_ASSEMBLY_ART_VERTICES
                || indices + art.model.indices.len() > MAX_ASSEMBLY_ART_INDICES
            {
                continue;
            }
            for (index, (layer, page)) in art.model.layers.iter_mut().zip(maps).enumerate() {
                *layer = (layers + index + 1) as u32;
                self.pixels
                    .extend(page.expect("strict visual pages are complete"));
            }
            vertices += art.model.vertices.len();
            indices += art.model.indices.len();
            self.assembly_models.insert(path.to_path_buf(), art);
        }
        self.revision += 1;
    }

    pub(crate) fn has_assembly_visuals(&self) -> bool {
        !self.assembly_models.is_empty()
    }

    pub(crate) fn append_assembly_visual(
        &self,
        path: &Path,
        vertices: &mut Vec<Vertex>,
        indices: &mut Vec<u32>,
        dimensions: [f32; 2],
        added: [usize; 2],
    ) -> bool {
        let Some(art) = self.assembly_models.get(path) else {
            return false;
        };
        let model = &art.model;
        if added[0] + model.vertices.len() > MAX_ASSEMBLY_ART_VERTICES
            || added[1] + model.indices.len() > MAX_ASSEMBLY_ART_INDICES
        {
            return false;
        }
        let base = vertices.len() as u32;
        vertices.extend(model.vertices.iter().map(|source| {
            let mut vertex = *source;
            (vertex.pos, vertex.normal) = art.fit(source.pos, source.normal, dimensions);
            vertex.part = 0;
            if source.part != 0 {
                vertex.part |= TEXTURED | (model.layers[source.part as usize - 1] << 8);
            }
            vertex
        }));
        indices.extend(model.indices.iter().map(|index| base + index));
        true
    }

    /// Radii of the two *visual* end circles after the same cosmetic fit.
    /// Only loaded, validated, actually drawn art may contribute candidates.
    pub(crate) fn assembly_seam_radii(&self, path: &Path, width: f32) -> Option<[f32; 2]> {
        let art = self.assembly_models.get(path)?;
        let seams = art.seams.as_ref()?;
        let scale = width / art.width;
        let radii = [seams.lower.radius * scale, seams.upper.radius * scale];
        radii
            .iter()
            .all(|r| r.is_finite() && *r > 0.)
            .then_some(radii)
    }

    /// Update only the newly appended art-owned draw vertex span, never the
    /// procedural triangles or original authored model. No extra mesh or
    /// per-join allocation; the cached author runs were validated on load.
    pub(crate) fn apply_assembly_seams(
        &self,
        path: &Path,
        vertices: &mut [Vertex],
        dimensions: [f32; 2],
        flags: seam_math::Flush,
        transform: impl Fn([f32; 3], [f32; 3]) -> ([f32; 3], [f32; 3]),
    ) {
        let Some(art) = self.assembly_models.get(path) else {
            return;
        };
        let Some(seams) = art.seams.as_ref() else {
            return;
        };
        if vertices.len() != art.model.vertices.len() {
            return;
        }
        for (end, active, upper) in [
            (&seams.lower, flags.lower, false),
            (&seams.upper, flags.upper, true),
        ] {
            if !active {
                continue;
            }
            for &run in &end.runs {
                if run.weight == 0. {
                    continue;
                }
                for i in run.first as usize..(run.first + run.count) as usize {
                    let original = &art.model.vertices[i];
                    let Some((p, n)) = seam_math::changed_vertex(
                        original.pos,
                        original.normal,
                        end.radius,
                        run,
                        upper,
                    ) else {
                        // This model's entire set of affected vertices was
                        // preflighted when metadata entered the cache.
                        continue;
                    };
                    let (p, n) = art.fit(p, n, dimensions);
                    (vertices[i].pos, vertices[i].normal) = transform(p, n);
                }
            }
        }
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
    fn sidecar_visual_asset_requires_complete_regular_texture_pages() {
        let dir = std::env::temp_dir().join(format!("astral-visual-mesh-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let model = dir.join("art.aem");
        let texture = dir.join("42.rgba");
        fs::write(&model, triangle()).unwrap();
        assert!(visual_mesh(&model).is_none());
        fs::write(&texture, vec![72; ALBEDO_BYTES - 1]).unwrap();
        assert!(visual_mesh(&model).is_none());
        fs::write(&texture, vec![72; ALBEDO_BYTES]).unwrap();
        let owned = visual_mesh(&model).unwrap();
        assert_eq!(owned.vertices.len(), 3);
        assert_eq!(owned.indices, [0, 1, 2]);
        assert_eq!(owned.pixels, vec![72; ALBEDO_BYTES]);
        assert!(owned.vertices.iter().all(|v| v.part == TEXTURED | (1 << 8)));
        assert!(render_visual_thumbnail(&model).unwrap().len() == 128 * 128 * 4);
        fs::write(&texture, vec![72; ALBEDO_BYTES + 1]).unwrap();
        assert!(visual_mesh(&model).is_none());
        #[cfg(unix)]
        {
            fs::remove_file(&texture).unwrap();
            let other = dir.join("outside.rgba");
            fs::write(&other, vec![72; ALBEDO_BYTES]).unwrap();
            std::os::unix::fs::symlink(other, &texture).unwrap();
            assert!(visual_mesh(&model).is_none());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn assembly_stock_art_shares_and_reuses_texture_array() {
        let dir = std::env::temp_dir().join(format!("astral-assembly-art-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let stock = dir.join("stock.aem");
        let local = dir.join("local.aem");
        let texture = dir.join("42.rgba");
        fs::write(&stock, triangle()).unwrap();
        fs::write(&local, triangle()).unwrap();
        fs::write(&texture, vec![72; ALBEDO_BYTES]).unwrap();

        let mut assets = Assets::default();
        assets.prepare_with_visuals(local.to_str().into_iter(), [stock.as_path()].into_iter());
        assert_eq!(assets.pixels.len(), 2 * ALBEDO_BYTES);
        assert_eq!(assets.assembly_models[stock.as_path()].model.layers, [2]);
        let revision = assets.revision;
        fs::remove_file(texture).unwrap();
        assets.prepare_with_visuals(local.to_str().into_iter(), [stock.as_path()].into_iter());
        assert_eq!(assets.revision, revision);
        assert!(assets.has_assembly_visuals());

        assets.prepare(std::iter::empty());
        assets.prepare_with_visuals(std::iter::empty(), [stock.as_path()].into_iter());
        assert!(assets.pixels.is_empty());
        assert!(!assets.has_assembly_visuals());
        fs::remove_dir_all(dir).unwrap();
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
    fn bounded_texture_append_keeps_prefix_and_error_classes() {
        let dir = std::env::temp_dir().join(format!("astral-page-errors-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("test.rgba");
        let prefix = vec![17; ALBEDO_BYTES];
        let mut pixels = prefix.clone();
        assert_eq!(
            append_page(&path, &mut pixels).unwrap_err().kind(),
            read(&path, ALBEDO_BYTES).unwrap_err().kind()
        );
        for size in [0, ALBEDO_BYTES - 1, ALBEDO_BYTES + 1] {
            fs::write(&path, vec![93; size]).unwrap();
            let reference = read(&path, ALBEDO_BYTES);
            match reference {
                Ok(bytes) => {
                    assert!(bytes.len() < ALBEDO_BYTES);
                    assert!(!append_page(&path, &mut pixels).unwrap());
                }
                Err(e) => assert_eq!(
                    append_page(&path, &mut pixels).unwrap_err().kind(),
                    e.kind()
                ),
            }
            assert_eq!(pixels, prefix);
        }
        let page: Vec<_> = (0..ALBEDO_BYTES).map(|i| i as u8).collect();
        fs::write(&path, &page).unwrap();
        assert!(append_page(&path, &mut pixels).unwrap());
        assert_eq!(&pixels[..ALBEDO_BYTES], &prefix);
        assert_eq!(&pixels[ALBEDO_BYTES..], &page);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn texture_failures_do_not_take_a_layer_or_leak_partial_pages() {
        let dir = std::env::temp_dir().join(format!("astral-page-roster-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let names: Vec<_> = (0..4)
            .map(|i| {
                let file = dir.join(format!("model{i}.aem"));
                let mut model = triangle();
                let len = model.len();
                model[len - 4..].copy_from_slice(&(i as u32).to_le_bytes());
                fs::write(&file, model).unwrap();
                file.to_str().unwrap().to_owned()
            })
            .collect();
        // Short, oversized, missing, then valid.
        fs::write(dir.join("0.rgba"), vec![11; ALBEDO_BYTES - 1]).unwrap();
        fs::write(dir.join("1.rgba"), vec![22; ALBEDO_BYTES + 1]).unwrap();
        fs::write(dir.join("3.rgba"), vec![33; ALBEDO_BYTES]).unwrap();
        let mut assets = Assets::default();
        assets.prepare(names.iter().map(String::as_str));
        assert_eq!(assets.pixels, vec![33; ALBEDO_BYTES]);
        for (name, expected) in names.iter().zip([0, 0, 0, 1]) {
            assert_eq!(assets.models[name].as_ref().unwrap().layers, [expected]);
        }
        // Keep the same model but refresh its map on an actual roster change.
        fs::write(dir.join("3.rgba"), vec![44; ALBEDO_BYTES]).unwrap();
        assets.prepare(names[1..].iter().map(String::as_str));
        assert_eq!(assets.pixels, vec![44; ALBEDO_BYTES]);
        assert_eq!(assets.models[&names[3]].as_ref().unwrap().layers, [1]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn direct_page_path_is_bounded_by_distinct_maps() {
        let mut model = Model::decode(Path::new("part.aem"), &triangle()).unwrap();
        model.maps = (0..8).map(|i| PathBuf::from(format!("{i}.rgba"))).collect();
        assert!(small_page_set([&model, &model].into_iter()));
        model.maps.push(PathBuf::from("8.rgba"));
        assert!(!small_page_set([&model].into_iter()));
    }

    #[test]
    #[ignore = "release-only imported asset I/O benchmark"]
    fn profile_imported_page_io() {
        use crate::thread_clock::thread_ns;
        use std::{hint::black_box, time::Instant};
        const BATCHES: usize = 31;
        fn measure(label: &str, count: usize, mut run: impl FnMut()) {
            for _ in 0..count {
                run();
            }
            let mut cpu = [0_u64; BATCHES];
            let mut wall = [0_u128; BATCHES];
            for i in 0..BATCHES {
                let start = thread_ns();
                let elapsed = Instant::now();
                for _ in 0..count {
                    run();
                }
                wall[i] = elapsed.elapsed().as_nanos() / count as u128;
                cpu[i] = (thread_ns() - start) / count as u64;
            }
            cpu.sort_unstable();
            wall.sort_unstable();
            let p95 = (95 * BATCHES).div_ceil(100) - 1;
            println!(
                "page_io,{label},{count},{},{},{},{}",
                cpu[BATCHES / 2],
                cpu[p95],
                wall[BATCHES / 2],
                wall[p95]
            );
        }
        let dir =
            std::env::temp_dir().join(format!("astral-texture-profile-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let paths: Vec<_> = (0..32)
            .map(|i| {
                let path = dir.join(format!("model{i:02}.aem"));
                let mut model = triangle();
                let len = model.len();
                model[len - 4..].copy_from_slice(&(100 + i as u32).to_le_bytes());
                fs::write(&path, model).unwrap();
                // Deterministic, distinct pages, including nonzero endpoints.
                let page: Vec<_> = (0..ALBEDO_BYTES)
                    .map(|j| (j.wrapping_mul(31).wrapping_add(i * 17 + 1)) as u8)
                    .collect();
                fs::write(dir.join(format!("{}.rgba", 100 + i)), page).unwrap();
                path.to_str().unwrap().to_owned()
            })
            .collect();
        let shared = dir.join("zz-shared.aem");
        let mut model = triangle();
        let len = model.len();
        model[len - 4..].copy_from_slice(&100_u32.to_le_bytes());
        fs::write(&shared, model).unwrap();
        let shared = shared.to_str().unwrap();
        for count in [1, 8, 32] {
            let names = &paths[..count];
            let check = |assets: &Assets| {
                assert_eq!(assets.pixels.len(), count * ALBEDO_BYTES);
                for (i, page) in assets.pixels.chunks_exact(ALBEDO_BYTES).enumerate() {
                    assert!(page.iter().enumerate().all(|(j, &byte)| {
                        byte == (j.wrapping_mul(31).wrapping_add(i * 17 + 1)) as u8
                    }));
                    let model = assets.models[&names[i]].as_ref().unwrap();
                    assert_eq!(model.layers, [i as u32 + 1]);
                }
                if let Some(Some(model)) = assets.models.get(shared) {
                    assert_eq!(model.layers, [1]);
                }
            };
            let repeats = if count == 1 {
                12
            } else if count == 8 {
                4
            } else {
                1
            };
            measure(&format!("{count}_cold"), repeats, || {
                let mut assets = Assets::default();
                assets.prepare(names.iter().map(String::as_str));
                black_box(assets);
            });
            let mut warm = Assets::default();
            warm.prepare(names.iter().map(String::as_str));
            check(&warm);
            let mut toggle = true;
            measure(&format!("{count}_changed"), repeats, || {
                if toggle {
                    warm.prepare(names.iter().map(String::as_str).chain([shared]));
                } else {
                    warm.prepare(names.iter().map(String::as_str));
                }
                toggle = !toggle;
                black_box(&warm.pixels);
            });
            check(&warm);
            let revision = warm.revision;
            if toggle {
                warm.prepare(names.iter().map(String::as_str));
            } else {
                warm.prepare(names.iter().map(String::as_str).chain([shared]));
            }
            assert_eq!(warm.revision, revision);
            check(&warm);
        }
        fs::remove_dir_all(dir).unwrap();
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
                tank: None,
                engine: None,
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
