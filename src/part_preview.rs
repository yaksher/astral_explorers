//! Independent, depth-tested catalogue previews of the neutral vehicle mesh.
//! Render only visible parts into the existing premultiplied thumbnail pages.
use crate::vehicle::{self, Mesh, Vertex};
use astral_explorers::craft::{Instance, Part, Wing};
use std::{collections::VecDeque, io::Read};

const SIDE: usize = 128;
const PIXELS: usize = SIDE * SIDE;
const TEXTURE: usize = 128;

// Full turn in six seconds, sampled at 20 Hz. Only a hovered tile animates.
pub(crate) const PHASES: u16 = 120;

pub(crate) fn civilian(part: Part) -> bool {
    let s = part.spec();
    // These inline fittings release ordinary launch stages or payloads.
    let stage_ring = part == Part::StackSeparator
        || s.model.is_empty() && part.separator() && matches!(s.code, 696..=698);
    (s.ejection_energy == 0. || stage_ring) && s.beam_energy == 0. && s.burst_energy == 0.
}

// The launcher, stage stack and picker must all show the fitted hardware.
// Imported models retain their own icons and mesh-loading limits.
pub(crate) fn engine_preview(part: Part) -> bool {
    let s = part.spec();
    s.model.is_empty() && (part.motor() || part.jet() || part.booster()) && civilian(part)
}

pub(crate) struct Preview {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    maps: Vec<u8>,
    center: [f32; 3],
    scale: f32,
    pub default: Vec<u8>,
    pub moving: Vec<u8>,
    pub phase: u16,
}

// Only visible previews may retain sampled yaw pages. This is a separate
// bounded RGBA history, so the existing geometry/import budget and fallback
// decision stay exactly as before.
const HISTORY_LIMIT: usize = 8 << 20;

#[derive(Default)]
pub(crate) struct PhaseHistory {
    pages: VecDeque<(Part, u16, Vec<u8>)>,
    bytes: usize,
    #[cfg(test)]
    pub(super) hits: usize,
}

impl PhaseHistory {
    fn take(&mut self, part: Part, phase: u16) -> Option<Vec<u8>> {
        let i = self
            .pages
            .iter()
            .position(|(p, a, _)| *p == part && *a == phase)?;
        let (_, _, pixels) = self.pages.remove(i)?;
        self.bytes -= pixels.capacity();
        #[cfg(test)]
        {
            self.hits += 1;
        }
        Some(pixels)
    }

    fn evict(&mut self) -> Option<Vec<u8>> {
        let (_, _, pixels) = self.pages.pop_front()?;
        self.bytes -= pixels.capacity();
        Some(pixels)
    }

    fn spare(&mut self) -> Vec<u8> {
        if self.bytes > HISTORY_LIMIT - PIXELS * 4 {
            self.evict().unwrap_or_default()
        } else {
            Vec::new()
        }
    }

    fn put(&mut self, part: Part, phase: u16, pixels: Vec<u8>) {
        let size = pixels.capacity();
        if pixels.len() != PIXELS * 4 || phase == 0 || size > HISTORY_LIMIT {
            return;
        }
        debug_assert!(!self.pages.iter().any(|(p, a, _)| *p == part && *a == phase));
        while self.bytes > HISTORY_LIMIT - size {
            self.evict();
        }
        self.bytes += size;
        self.pages.push_back((part, phase, pixels));
    }

    pub(crate) fn retain(&mut self, visible: &[Part]) {
        self.pages.retain(|(part, _, _)| visible.contains(part));
        self.bytes = self.pages.iter().map(|(_, _, p)| p.capacity()).sum();
    }
}

#[derive(Default)]
pub(crate) struct Scratch {
    projected: Vec<Projected>,
    depth: Vec<f32>,
}

#[derive(Clone, Copy)]
struct Projected {
    xyz: [f32; 3],
    uv: [f32; 2],
    rgb: [f32; 3],
    light: f32,
}

impl Preview {
    pub(crate) fn new(part: Part, scratch: &mut Scratch) -> Option<Self> {
        let art = if engine_preview(part) {
            None
        } else {
            crate::visual_art::model(part)
        };
        Self::with_art(part, art, scratch)
    }

    fn with_art(part: Part, art: Option<&std::path::Path>, scratch: &mut Scratch) -> Option<Self> {
        if !civilian(part) {
            return None;
        }
        if let Some(path) = art
            && let Some(art) = vehicle::visual_mesh(path)
            && let Some(preview) = Self::from_geometry(
                art.vertices,
                art.indices,
                art.pages.iter().map(Vec::as_slice),
                scratch,
            )
        {
            return Some(preview);
        }
        Self::legacy(part, scratch)
    }

    fn legacy(part: Part, scratch: &mut Scratch) -> Option<Self> {
        let s = part.spec();
        // Reject pathological local art before loading its texture array.
        // Existing static art remains the fallback for such parts.
        if !s.model.is_empty() {
            let mut header = [0; 16];
            vehicle::open_regular(std::path::Path::new(&*s.model))
                .ok()?
                .read_exact(&mut header)
                .ok()?;
            if &header[..4] != b"AEM1"
                || u32::from_le_bytes(header[4..8].try_into().ok()?) > 100_000
                || u32::from_le_bytes(header[8..12].try_into().ok()?) > 300_000
                || u32::from_le_bytes(header[12..16].try_into().ok()?) > 16
            {
                return None;
            }
        }
        let mut mesh = Mesh::default();
        mesh.imports.prepare(std::iter::once(&*s.model));
        let instance = Instance {
            index: 0,
            part,
            wing: Wing::for_preset(part),
            tank: None,
            engine: None,
            fairing: (part == Part::Fairing).then(Default::default),
            separator: (part == Part::StackSeparator).then(Default::default),
            gimbal_limit: 100,
            x: 0.,
            z: 0.,
            depth: 0.,
            angle: 0.,
            column: 0,
            capped: false,
            shroud_width: 0.,
            exposed: true,
            firing: false,
            pose: Default::default(),
            mount: None,
            deployed: part.deployable(),
            floating: false,
        };
        vehicle::build(&mut mesh, &[instance], false, &[], &[], None);
        if part == Part::WrenCabin {
            vehicle::append_hatches(&mut mesh, &[instance], &[], &[], None, None);
        }
        if part.tractor() || part == Part::WrenCabin || crate::air_power::high_speed(s) {
            // In the catalogue, orbit about the aircraft's dorsal axis.
            // Show the blade count head-on and the port door in profile.
            // Face the pilot toward the opening on either end of the duct.
            let yaw = if part.tractor() {
                0.20_f32
            } else if s.intake_kg_s > 0. {
                -0.34
            } else if s.airbreathing {
                -1.64
            } else {
                -0.65
            };
            let (s, c) = yaw.sin_cos();
            let level = |[x, y, z]: [f32; 3]| [-c * x + s * y, z, s * x + c * y];
            for v in &mut mesh.vertices {
                v.pos = level(v.pos);
                v.normal = level(v.normal);
            }
        }
        Self::from_geometry(
            mesh.vertices,
            mesh.indices,
            mesh.imports.pixels.chunks_exact(512 * 512 * 4),
            scratch,
        )
    }

    // Independent art owned only by the catalogue preview. This function
    // has no connection to the assembled spatial/picking geometry.
    fn from_geometry<'a>(
        vertices: Vec<Vertex>,
        indices: Vec<u32>,
        pages: impl ExactSizeIterator<Item = &'a [u8]>,
        scratch: &mut Scratch,
    ) -> Option<Self> {
        if indices.is_empty() {
            return None;
        }
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for &i in &indices {
            let p = vertices.get(i as usize)?.pos;
            if !p.iter().all(|x| x.is_finite()) {
                return None;
            }
            for j in 0..3 {
                lo[j] = lo[j].min(p[j]);
                hi[j] = hi[j].max(p[j]);
            }
        }
        let center = std::array::from_fn(|j| 0.5 * (lo[j] + hi[j]));
        let radius = indices
            .iter()
            .map(|&i| {
                vertices[i as usize]
                    .pos
                    .into_iter()
                    .zip(center)
                    .map(|(x, c)| (x - c) * (x - c))
                    .sum::<f32>()
            })
            .fold(0., f32::max)
            .sqrt();
        if radius <= 0. || !radius.is_finite() {
            return None;
        }
        // Same scale and center for every yaw: no pulsing or clipped tips.
        let scale = 58. / radius;
        // Preserve the previous growing Vec capacity (and hence the exact
        // visible preview budget), but reserve it once. Empty art needs no map.
        let map_bytes = pages.len() * TEXTURE * TEXTURE * 3;
        let mut maps = Vec::with_capacity(if map_bytes == 0 {
            0
        } else {
            map_bytes.next_power_of_two()
        });
        for page in pages {
            // Downsample texture maps once: preview tiles never exceed 128 px.
            debug_assert_eq!(page.len(), 512 * 512 * 4);
            for y in 0..TEXTURE {
                for x in 0..TEXTURE {
                    let base = 4 * (4 * y * 512 + 4 * x);
                    let mut sum = [0_u32; 3];
                    for dy in 0..4 {
                        for dx in 0..4 {
                            let at = base + 4 * (dy * 512 + dx);
                            for c in 0..3 {
                                sum[c] += u32::from(page[at + c]);
                            }
                        }
                    }
                    maps.extend(sum.map(|v| ((v + 8) / 16) as u8));
                }
            }
        }
        let mut out = Self {
            vertices,
            indices,
            maps,
            center,
            scale,
            default: vec![0; PIXELS * 4],
            moving: vec![],
            phase: 0,
        };
        let mut pixels = std::mem::take(&mut out.default);
        out.render(0, scratch, &mut pixels)?;
        out.default = pixels;
        Some(out)
    }

    pub(crate) fn cache_bytes(&self) -> usize {
        self.vertices.capacity() * std::mem::size_of::<Vertex>()
            + self.indices.capacity() * std::mem::size_of::<u32>()
            + self.maps.capacity()
            + self.default.capacity()
            + PIXELS * 4 // reserve the moving page even before the first hover
    }

    pub(crate) fn animate(
        &mut self,
        part: Part,
        phase: u16,
        scratch: &mut Scratch,
        history: &mut PhaseHistory,
    ) -> bool {
        if phase == 0 {
            return true;
        }
        if self.phase == phase {
            return !self.moving.is_empty();
        }
        let previous = std::mem::take(&mut self.moving);
        let cached = history.take(part, phase);
        let hit = cached.is_some();
        let mut pixels = if self.phase != 0 && previous.len() == PIXELS * 4 {
            let pixels = cached.unwrap_or_else(|| history.spare());
            history.put(part, self.phase, previous);
            pixels
        } else {
            cached.unwrap_or(previous)
        };
        let ok = hit || self.render(phase, scratch, &mut pixels).is_some();
        self.moving = pixels;
        self.phase = phase;
        if !ok {
            self.moving.clear();
        }
        ok
    }

    fn render(&self, phase: u16, scratch: &mut Scratch, pixels: &mut Vec<u8>) -> Option<()> {
        let yaw = 30_f32.to_radians() + std::f32::consts::TAU * phase as f32 / PHASES as f32;
        let (s, c) = yaw.sin_cos();
        let (t, d) = 15_f32.to_radians().sin_cos();
        let view = |[x, y, z]: [f32; 3]| {
            let front = s * x + c * z;
            [c * x - s * z, t * front - d * y, d * front + t * y]
        };
        scratch.projected.clear();
        scratch.projected.extend(self.vertices.iter().map(|v| {
            let [x, y, z] = view(std::array::from_fn(|i| v.pos[i] - self.center[i]));
            let [nx, ny, nz] = view(v.normal);
            let light = 0.65 + 0.68 * (0.58 * nx - 0.65 * ny + 0.48 * nz).max(0.);
            let rgb = v.color.to_be_bytes()[..3]
                .try_into()
                .map(|rgb: [u8; 3]| rgb.map(f32::from))
                .unwrap();
            Projected {
                xyz: [64. + x * self.scale, 64. + y * self.scale, z],
                uv: [
                    v.color as i16 as f32 * 0.125,
                    (v.color >> 16) as i16 as f32 * 0.125,
                ],
                rgb,
                light,
            }
        }));
        scratch.depth.resize(PIXELS, f32::NEG_INFINITY);
        scratch.depth.fill(f32::NEG_INFINITY);
        pixels.resize(PIXELS * 4, 0);
        pixels.fill(0);
        let mut budget = 128 * PIXELS;
        for &[ia, ib, ic] in self.indices.as_chunks::<3>().0 {
            let [a, b, c] = [ia, ib, ic].map(|i| scratch.projected[i as usize]);
            let ([ax, ay, az], [bx, by, bz], [cx, cy, cz]) = (a.xyz, b.xyz, c.xyz);
            let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
            if !area.is_finite() || area.abs() < 1e-5 {
                continue;
            }
            let bounds = |a: f32, b: f32, c: f32| {
                (a.min(b).min(c).floor() as usize)..(a.max(b).max(c).ceil() as usize).min(SIDE)
            };
            let (xs, ys) = (bounds(ax, bx, cx), bounds(ay, by, cy));
            budget = budget.checked_sub(xs.len() * ys.len())?;
            let tag = self.vertices[ia as usize].part;
            let map = if tag & (1 << 24) != 0 {
                let layer = ((tag >> 8) & 255).checked_sub(1)? as usize;
                self.maps
                    .get(layer * TEXTURE * TEXTURE * 3..(layer + 1) * TEXTURE * TEXTURE * 3)
            } else {
                None
            };
            let inv = 1. / area;
            for y in ys {
                for x in xs.clone() {
                    let dx = x as f32 + 0.5 - ax;
                    let dy = y as f32 + 0.5 - ay;
                    let wb = (dx * (cy - ay) - dy * (cx - ax)) * inv;
                    let wc = (dy * (bx - ax) - dx * (by - ay)) * inv;
                    let wa = 1. - wb - wc;
                    if wa.min(wb).min(wc) < -1e-6 {
                        continue;
                    }
                    let z = wa * az + wb * bz + wc * cz;
                    let i = y * SIDE + x;
                    if z <= scratch.depth[i] {
                        continue;
                    }
                    scratch.depth[i] = z;
                    let light = wa * a.light + wb * b.light + wc * c.light;
                    let rgb = if let Some(map) = map {
                        let uv = |k: usize| {
                            ((wa * a.uv[k] + wb * b.uv[k] + wc * c.uv[k]).floor() as i32 & 127)
                                as usize
                        };
                        let offset = 3 * (uv(1) * TEXTURE + uv(0));
                        [map[offset], map[offset + 1], map[offset + 2]].map(f32::from)
                    } else {
                        std::array::from_fn(|j| wa * a.rgb[j] + wb * b.rgb[j] + wc * c.rgb[j])
                    };
                    for j in 0..3 {
                        pixels[i * 4 + j] = (rgb[j] * light) as u8;
                    }
                    pixels[i * 4 + 3] = 255;
                }
            }
        }
        pixels.chunks_exact(4).any(|p| p[3] != 0).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::parts;

    #[test]
    fn sidecar_preview_owns_distinct_geometry_and_missing_art_keeps_stock_pixels() {
        let part = *parts().iter().find(|p| p.spec().code == 420).unwrap();
        assert!(part.spec().model.is_empty());
        let path = crate::visual_art::model(part).expect("decorative DockingRing sidecar");
        let mut scratch = Scratch::default();
        let art = Preview::new(part, &mut scratch).unwrap();
        let stock = Preview::legacy(part, &mut scratch).unwrap();
        let invalid = path.with_file_name("missing.aem");
        let fallback = Preview::with_art(part, Some(&invalid), &mut scratch).unwrap();
        let absent = Preview::with_art(part, None, &mut scratch).unwrap();
        assert_eq!(fallback.vertices, stock.vertices);
        assert_eq!(fallback.indices, stock.indices);
        assert_eq!(fallback.default, stock.default);
        assert_eq!(absent.default, stock.default);
        assert_ne!(art.default, stock.default);
        assert_ne!(art.vertices.len(), stock.vertices.len());
        assert!(!art.maps.is_empty());
        let excluded = parts().iter().copied().find(|p| !civilian(*p)).unwrap();
        assert!(Preview::with_art(excluded, Some(path), &mut scratch).is_none());
    }

    #[test]
    fn stock_engines_show_the_vehicle_mesh_and_distinct_silhouettes() {
        let mut scratch = Scratch::default();
        let mut shapes = std::collections::HashSet::new();
        for &part in parts().iter().filter(|&&p| engine_preview(p)) {
            let p = Preview::new(part, &mut scratch).unwrap();
            let hardware = Preview::legacy(part, &mut scratch).unwrap();
            assert_eq!(p.vertices, hardware.vertices, "{}", part.spec().label);
            let silhouette: Vec<_> = p.default.chunks_exact(4).map(|rgba| rgba[3] > 0).collect();
            assert!(shapes.insert(silhouette), "{}", part.spec().label);
        }
    }

    #[test]
    fn civilian_stock_previews_fit_and_have_image_coverage_at_every_quarter_turn() {
        let mut scratch = Scratch::default();
        let mut history = PhaseHistory::default();
        for &part in parts()
            .iter()
            .filter(|&&p| civilian(p) && p.spec().model.is_empty())
        {
            let mut p =
                Preview::new(part, &mut scratch).unwrap_or_else(|| panic!("{}", part.spec().label));
            for phase in [0, 30, 60, 90] {
                assert!(p.animate(part, phase, &mut scratch, &mut history));
                let pixels = if phase == 0 { &p.default } else { &p.moving };
                let mut count = 0;
                for (i, rgba) in pixels.chunks_exact(4).enumerate() {
                    if rgba[3] == 0 {
                        assert_eq!(rgba, [0, 0, 0, 0]);
                    } else {
                        assert!((5..123).contains(&(i % SIDE)) && (5..123).contains(&(i / SIDE)));
                        count += 1;
                    }
                }
                assert!(count > 24, "{}", part.spec().label);
            }
        }
    }

    #[test]
    fn phase_history_is_bounded_and_evicts_oldest_pages() {
        use astral_explorers::craft::stock::{Core, Tank};
        let mut history = PhaseHistory::default();
        for part in [Core, Tank] {
            for phase in 1..PHASES {
                history.put(part, phase, vec![phase as u8; PIXELS * 4]);
                assert!(history.bytes <= HISTORY_LIMIT);
            }
        }
        assert!(history.take(Core, 1).is_none());
        assert_eq!(
            history.take(Tank, PHASES - 1).unwrap()[0],
            (PHASES - 1) as u8
        );
        history.retain(&[]);
        assert_eq!(history.bytes, 0);
        assert!(history.pages.is_empty());
    }

    #[test]
    fn revisited_phase_is_the_exact_original_raster() {
        use astral_explorers::craft::stock::Core;
        let mut scratch = Scratch::default();
        let mut history = PhaseHistory::default();
        let mut preview = Preview::new(Core, &mut scratch).unwrap();
        let mut expected = Vec::new();
        for phase in [1, 2, 7, 1, 7, 0, 2, 1] {
            assert!(preview.animate(Core, phase, &mut scratch, &mut history));
            assert!(preview.render(phase, &mut scratch, &mut expected).is_some());
            assert_eq!(
                if phase == 0 {
                    &preview.default
                } else {
                    &preview.moving
                },
                &expected
            );
        }
        assert_eq!(history.hits, 4);
    }

    #[test]
    fn split_visual_pages_preserve_channel_averaging_and_retention_budget() {
        // Synthetic decorative triangle and independently patterned pages.
        // The old channel-by-channel calculation is the exact oracle.
        let vertices = [[-1., -1., 0.], [1., -1., 0.], [0., 1., 0.]].map(|pos| Vertex {
            pos,
            normal: [0., 0., 1.],
            color: 0x808080ff,
            part: 0,
            logical: 0,
            slot: 0,
        });
        let mut scratch = Scratch::default();
        let mut pages = Vec::new();
        for layer in 0..5 {
            pages.push(
                (0..512 * 512 * 4)
                    .map(|i| ((i * 7 + i / 2048 * 3 + layer * 29) & 255) as u8)
                    .collect::<Vec<_>>(),
            );
        }
        for count in [0, 1, 2, 5] {
            let mut expected = Vec::new();
            for page in &pages[..count] {
                for y in 0..TEXTURE {
                    for x in 0..TEXTURE {
                        for channel in 0..3 {
                            let mut sum = 0_u32;
                            for dy in 0..4 {
                                for dx in 0..4 {
                                    sum += u32::from(
                                        page[4 * ((4 * y + dy) * 512 + 4 * x + dx) + channel],
                                    );
                                }
                            }
                            expected.push(((sum + 8) / 16) as u8);
                        }
                    }
                }
            }
            let preview = Preview::from_geometry(
                vertices.to_vec(),
                vec![0, 1, 2],
                pages[..count].iter().map(Vec::as_slice),
                &mut scratch,
            )
            .unwrap();
            assert_eq!(preview.maps, expected);
            assert_eq!(preview.maps.capacity(), expected.capacity());
        }
    }

    #[test]
    fn textured_front_face_wins_depth_test_and_transparent_background_is_zero() {
        let mut vertices = vec![];
        for (z, tag, color) in [(0.3, (1 << 24) | (1 << 8), 0_u32), (0., 0, 0x00ff00ff)] {
            for [x, y] in [[-1., -1.], [1., -1.], [0., 1.]] {
                vertices.push(Vertex {
                    pos: [x, y, z],
                    normal: [0., 0., 1.],
                    color,
                    part: tag,
                    logical: 0,
                    slot: 0,
                });
            }
        }
        let p = Preview {
            vertices,
            indices: (0..6).collect(),
            maps: [255, 0, 0].repeat(TEXTURE * TEXTURE),
            center: [0.; 3],
            scale: 40.,
            default: vec![],
            moving: vec![],
            phase: 0,
        };
        let mut pixels = vec![];
        p.render(0, &mut Scratch::default(), &mut pixels).unwrap();
        let center = &pixels[(64 * SIDE + 64) * 4..(64 * SIDE + 64) * 4 + 4];
        assert!(center[0] > 150 && center[1] == 0 && center[2] == 0 && center[3] == 255);
        assert_eq!(&pixels[..4], &[0, 0, 0, 0]);
    }
}
