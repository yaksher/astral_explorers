//! Independent, depth-tested catalogue previews of the neutral vehicle mesh.
//! Render only visible parts into the existing premultiplied thumbnail pages.
use crate::vehicle::{self, Mesh, Vertex};
use astral_explorers::craft::{Instance, Part, Wing};
use std::io::Read;

const SIDE: usize = 128;
const PIXELS: usize = SIDE * SIDE;
const TEXTURE: usize = 128;

// Full turn in six seconds, sampled at 20 Hz. Only a hovered tile animates.
pub(crate) const PHASES: u16 = 120;

pub(crate) fn civilian(part: Part) -> bool {
    let s = part.spec();
    s.ejection_energy == 0. && s.beam_energy == 0. && s.burst_energy == 0.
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
        if !civilian(part) {
            return None;
        }
        let s = part.spec();
        // Reject pathological local art before loading its texture array.
        // Existing static art remains the fallback for such parts.
        if !s.model.is_empty() {
            let mut header = [0; 16];
            std::fs::File::open(&*s.model)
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
            gimbal_limit: 100,
            x: 0.,
            z: 0.,
            depth: 0.,
            angle: 0.,
            column: 0,
            exposed: true,
            firing: false,
            pose: Default::default(),
            mount: None,
            floating: false,
        };
        vehicle::build(&mut mesh, &[instance], false, &[], &[], None);
        if mesh.indices.is_empty() {
            return None;
        }
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for &i in &mesh.indices {
            let p = mesh.vertices.get(i as usize)?.pos;
            if !p.iter().all(|x| x.is_finite()) {
                return None;
            }
            for j in 0..3 {
                lo[j] = lo[j].min(p[j]);
                hi[j] = hi[j].max(p[j]);
            }
        }
        let center = std::array::from_fn(|j| 0.5 * (lo[j] + hi[j]));
        let radius = mesh
            .indices
            .iter()
            .map(|&i| {
                mesh.vertices[i as usize]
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
        let mut maps = Vec::new();
        for page in mesh.imports.pixels.chunks_exact(512 * 512 * 4) {
            // Downsample texture maps once: preview tiles never exceed 128 px.
            for y in 0..TEXTURE {
                for x in 0..TEXTURE {
                    let base = 4 * (4 * y * 512 + 4 * x);
                    for channel in 0..3 {
                        let mut sum = 0_u32;
                        for dy in 0..4 {
                            for dx in 0..4 {
                                sum += page[base + 4 * (dy * 512 + dx) + channel] as u32;
                            }
                        }
                        maps.push(((sum + 8) / 16) as u8);
                    }
                }
            }
        }
        let mut out = Self {
            vertices: mesh.vertices,
            indices: mesh.indices,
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

    pub(crate) fn animate(&mut self, phase: u16, scratch: &mut Scratch) -> bool {
        if phase == 0 {
            return true;
        }
        if self.phase == phase {
            return !self.moving.is_empty();
        }
        let mut pixels = std::mem::take(&mut self.moving);
        let ok = self.render(phase, scratch, &mut pixels).is_some();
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
    fn civilian_stock_previews_fit_and_have_image_coverage_at_every_quarter_turn() {
        let mut scratch = Scratch::default();
        for &part in parts()
            .iter()
            .filter(|&&p| civilian(p) && p.spec().model.is_empty())
        {
            let mut p =
                Preview::new(part, &mut scratch).unwrap_or_else(|| panic!("{}", part.spec().label));
            for phase in [0, 30, 60, 90] {
                assert!(p.animate(phase, &mut scratch));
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
