//! View-dependent cube-sphere patches. Heights, normals and materials are
//! cached in the rotating frame. Only camera-relative vertices reach Metal.
use astral_explorers::{
    flight::{Body, TerrainStyle, Vec3},
    render::Scene,
    terrain::{MeshSampler, Surface, Terrain},
};
use std::{
    collections::HashMap,
    hash::{BuildHasherDefault, Hash, Hasher},
};
#[path = "landscape/eclipse.rs"]
mod eclipse;
#[path = "landscape/surface.rs"]
mod surface;
use surface::SurfaceFootprint;
#[path = "trees.rs"]
mod trees;
pub use trees::Tree;

// One shared index buffer in host.m covers all 8 x 8 patches.
const N: usize = 8;
const ROW: usize = N + 1;
const SPLIT: f64 = 2.65;
const MORPH_START: f64 = 3.36;
const MORPH_SPAN: f64 = 0.52;
const GROVE_LEVEL: u8 = 12;
const BODIES: usize = Body::ALL.len();
// Permit a view to survive an intervening flight view within this
// working-set budget. Larger caches fall back to the original one-frame
// history; current view generation is never truncated.
const FLIGHT_HISTORY_LIMIT: usize = 4096;
const GRID_SPLIT: u8 = 1 << 4;
type Directions = [Vec3; COUNT];
// Keep identity separate from the palette so two visible worlds can
// share one procedural style without sharing local lighting or spin.
pub(crate) fn terrain_key(body: Body) -> i16 {
    (i16::from(body as u8) << 7) | i16::from(body.style() as u8)
}

pub const COUNT: usize = ROW * ROW;
const _: () = assert!(COUNT == astral_explorers::render::PATCH_VERTICES);

pub use astral_explorers::render::GroundVertex as Vertex;

#[derive(Clone, Copy, Eq, PartialEq)]
struct Tile {
    face: u8,
    level: u8,
    x: u32,
    y: u32,
}

// Tile coordinates are internal and bounded by the cube quadtree. Mix
// all coordinate bits rather than hashing four fields independently.
impl Hash for Tile {
    fn hash<H: Hasher>(&self, h: &mut H) {
        let xy = (u64::from(self.x) << 32) | u64::from(self.y);
        let face_level = (u64::from(self.face) << 8) | u64::from(self.level);
        h.write_u64(xy ^ face_level.wrapping_mul(0x9e3779b97f4a7c15));
    }
}
// A deterministic avalanche for these internally generated keys only.
// HashMap still compares complete Tile values even if hashes collide.
#[derive(Default)]
struct TileHasher(u64);
impl Hasher for TileHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = self.0.rotate_left(7) ^ u64::from(b);
        }
    }
    fn write_u64(&mut self, x: u64) {
        self.0 = self.0.rotate_left(23) ^ x;
    }
    fn finish(&self) -> u64 {
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
}
type TileCache<V> = HashMap<Tile, V, BuildHasherDefault<TileHasher>>;

impl Tile {
    fn size(self) -> f64 {
        // Exactly 2^(1-level) for the internally bounded dyadic quadtree.
        f64::from_bits((1024 - u64::from(self.level)) << 52)
    }
    fn parent(self) -> Self {
        Self {
            face: self.face,
            level: self.level - 1,
            x: self.x / 2,
            y: self.y / 2,
        }
    }
    fn offset(self) -> usize {
        ((self.y as usize % 2) * ROW + self.x as usize % 2) * (N / 2)
    }
    fn quadrant(self) -> usize {
        (self.x & 1 | (self.y & 1) << 1) as usize
    }
    fn children(self) -> [Self; 4] {
        std::array::from_fn(|i| Self {
            face: self.face,
            level: self.level + 1,
            x: self.x * 2 + (i as u32 & 1),
            y: self.y * 2 + (i as u32 >> 1),
        })
    }

    // All free axes increase in the same direction across cube faces.
    // Dyadic coordinates give identical samples on both sides of an edge.
    fn cube(self, x: f64, y: f64) -> Vec3 {
        let size = self.size();
        let u = (self.x as f64 + x) * size - 1.;
        let v = (self.y as f64 + y) * size - 1.;
        let sign = if self.face & 1 == 0 { 1. } else { -1. };
        match self.face / 2 {
            0 => Vec3::new(sign, u, v),
            1 => Vec3::new(u, sign, v),
            _ => Vec3::new(u, v, sign),
        }
    }
}

#[derive(Clone, Copy)]
struct Point {
    pos: Vec3,
    normal: Vec3,
    material: f64,
    biome: f64,
    cover: f64,
    scar: f64,
}

impl Point {
    fn blend(self, parent: Self, t: f64) -> Self {
        if t >= 1. {
            return parent;
        }
        Self {
            pos: self.pos + (parent.pos - self.pos) * t,
            normal: self.normal + (parent.normal - self.normal) * t,
            material: self.material + (parent.material - self.material) * t,
            cover: self.cover + (parent.cover - self.cover) * t,
            scar: self.scar + (parent.scar - self.scar) * t,
            biome: self.biome + (parent.biome - self.biome) * t,
        }
    }
}

const GRID_SIDE: usize = ROW + 2;
// A cold body might generate thousands of patches. Restrict the
// transient reuse table to a small local run; crossing this limit
// simply starts a new run, never drops a vertex or changes LOD.
const GRID_SCRATCH_LIMIT: usize = 256;
type SampleGrid = [(Vec3, Surface); GRID_SIDE * GRID_SIDE];

struct GridScratch<'a> {
    #[cfg(test)]
    generated: usize,
    sampler: MeshSampler<'a>,
    body: Body,
    // A draw-local slab keeps sample payloads out of the hash table and
    // avoids a separate allocation for every 121-sample ghost grid.
    grids: TileCache<usize>,
    payloads: Vec<SampleGrid>,
}
impl<'a> GridScratch<'a> {
    fn new(terrain: &'a Terrain, body: Body) -> Self {
        Self {
            #[cfg(test)]
            generated: 0,
            sampler: terrain.mesh_sampler(body),
            body,
            grids: Default::default(),
            payloads: Vec::new(),
        }
    }

    fn sample(&mut self, tile: Tile, width: f64) -> SampleGrid {
        #[cfg(test)]
        {
            self.generated += 1;
        }
        // The ghost rings of same-face neighbors at the same level
        // overlap by exactly three rows/columns. Dyadic coordinates,
        // normalization and spacing are identical. No cross-level or
        // cross-face reuse, and the table lives for one body/view only.
        let get = |tile| self.grids.get(&tile).map(|&i| &self.payloads[i]);
        let left = tile.x.checked_sub(1).and_then(|x| get(Tile { x, ..tile }));
        let right = get(Tile {
            x: tile.x + 1,
            ..tile
        });
        let below = tile.y.checked_sub(1).and_then(|y| get(Tile { y, ..tile }));
        let above = get(Tile {
            y: tile.y + 1,
            ..tile
        });
        let grid = std::array::from_fn(|i| {
            let x = i % GRID_SIDE;
            let y = i / GRID_SIDE;
            if x <= 2
                && let Some(g) = left
            {
                return g[y * GRID_SIDE + x + N];
            }
            if x >= N
                && let Some(g) = right
            {
                return g[y * GRID_SIDE + x - N];
            }
            if y <= 2
                && let Some(g) = below
            {
                return g[(y + N) * GRID_SIDE + x];
            }
            if y >= N
                && let Some(g) = above
            {
                return g[(y - N) * GRID_SIDE + x];
            }
            let unit = tile
                .cube((x as f64 - 1.) / N as f64, (y as f64 - 1.) / N as f64)
                .normalized();
            let s = self.sampler.sample(unit, width / N as f64);
            (unit * (self.body.radius() + s.height), s)
        });
        if self.grids.len() >= GRID_SCRATCH_LIMIT {
            self.grids.clear();
            self.payloads.clear();
        }
        // Each new key gets one slot. A duplicate request replaces its
        // payload in place, keeping the original key-count admission rule.
        match self.grids.entry(tile) {
            std::collections::hash_map::Entry::Occupied(slot) => {
                self.payloads[*slot.get()] = grid;
            }
            std::collections::hash_map::Entry::Vacant(slot) => {
                slot.insert(self.payloads.len());
                self.payloads.push(grid);
            }
        }
        grid
    }
}

/// Sphere about the central post and the longest tangent from any post
/// to the inner terrain shell. Both bounds include the triangles between
/// posts. Compute them once, along with the normals, when a grid changes.
#[derive(Clone, Copy)]
struct Bounds {
    radius: f64,
    tangent: f64,
}

fn inner_radius(body: Body) -> f64 {
    // Keep cached tangent lengths relative to the unedited inner shell.
    // Visibility accounts for dry cuts without rebuilding distant grids.
    body.radius()
        + if body.has_ocean() {
            0.
        } else {
            body.terrain_bounds().0
        }
}

impl Bounds {
    fn measure(points: &[Point; COUNT], offset: usize, side: usize, inner2: f64) -> Self {
        let center = points[offset + (ROW + 1) * (side / 2)].pos;
        let mut radius2 = 0_f64;
        let mut peak2 = inner2;
        for y in 0..=side {
            let start = offset + y * ROW;
            for p in &points[start..=start + side] {
                let d = p.pos - center;
                radius2 = radius2.max(d.dot(d));
                peak2 = peak2.max(p.pos.dot(p.pos));
            }
        }
        Self {
            radius: radius2.sqrt(),
            tangent: (peak2 - inner2).sqrt(),
        }
    }
}

struct Patch {
    used: u64,
    // Streamed traversal uses the split bit and four visible-child
    // bits from this frame's breadth-first admission pass.
    prepared: u8,
    // Reference-sphere directions do not depend on the eye, terrain height
    // or morph level. Only mixed leaves ever need their complete grid.
    center: Vec3,
    directions: std::cell::OnceCell<Box<Directions>>,
    points: Box<[Point; COUNT]>,
    bounds: Bounds,
    quadrants: [Bounds; 4],
    grove: Option<trees::Grove>,
}

impl Patch {
    fn generate(body: Body, tile: Tile, width: f64, samples: &mut GridScratch<'_>) -> Self {
        const SIDE: usize = GRID_SIDE;
        let grid = samples.sample(tile, width);
        let points = Box::new(std::array::from_fn(|i| {
            let k = (i / ROW + 1) * SIDE + i % ROW + 1;
            let (pos, s) = grid[k];
            let dx = grid[k + 1].0 - grid[k - 1].0;
            let dy = grid[k + SIDE].0 - grid[k - SIDE].0;
            let n = dx.cross(dy).normalized();
            Point {
                pos,
                normal: if n.dot(pos) < 0. { n * -1. } else { n },
                material: s.material,
                scar: s.scar,
                cover: if body.style() == TerrainStyle::Earth && s.material > 0. && s.scar == 0. {
                    trees::cover(pos, s.biome, width / N as f64, |unit| {
                        samples.sampler.grove(unit)
                    })
                } else {
                    0.
                },
                biome: s.biome,
            }
        }));
        let inner2 = inner_radius(body).powi(2);
        Self {
            used: 0,
            prepared: 0,
            center: tile.cube(0.5, 0.5).normalized(),
            bounds: Bounds::measure(&points, 0, N, inner2),
            quadrants: tile
                .children()
                .map(|child| Bounds::measure(&points, child.offset(), N / 2, inner2)),
            directions: Default::default(),
            points,
            grove: None,
        }
    }
}

#[derive(Default)]
pub struct Instances {
    pub models: Vec<Tree>,
    pub sprites: Vec<Tree>,
}

#[derive(Default)]
pub struct Landscape {
    #[cfg(test)]
    generated: usize,
    pub trees: Instances,
    pub vertices: Vec<Vertex>,
    cache: [TileCache<Patch>; BODIES],
    terrain: Terrain,
    damage: [Vec<Footprint>; BODIES],
    frame: u64,
    stream: GridStream,
    // Keep exactly one set of output buffers. begin() takes them out of
    // the public draw list so the bay cannot submit a stale landscape.
    previous: Option<(Vec<Vertex>, Instances)>,
    complete: Option<([Vec3; BODIES], View)>,
    // Local native draw-packet generation, independent of the terrain
    // cache aging clock and the simulation. Only exact completed reuse
    // preserves it.
    output_revision: u64,
}

// All visible bodies share the allowance for newly sampled grids.
const MAP_GRIDS: usize = 112;
const FLIGHT_GRIDS: usize = 160;
// About 68 MiB of sampled points across all bodies. Keep nearby levels
// through a change of zoom direction, and trim in batches under pressure.
const CACHE_GRIDS: usize = 12288;
#[derive(Default)]
struct GridStream {
    remaining: Option<usize>,
    level: Vec<Tile>,
    next: Vec<Tile>,
}

// The local footprint is valid only for this body, view and cache preparation.
#[derive(Clone, Copy)]
struct Levels<'a> {
    complete: u8,
    surface: Option<&'a SurfaceFootprint>,
}
impl Levels<'_> {
    const ALL: Self = Self {
        complete: u8::MAX,
        surface: None,
    };
}

#[derive(Clone, Copy, PartialEq)]
pub struct View {
    pub axes: [Vec3; 3], // inertial right, up and forward
    pub size: [f64; 2],
    pub focal: f64,
    /// Angular feature threshold in radians after any lens magnification.
    pub angle: f64,
    pub map: bool,
    pub time: f64,
}

/// The sky pass integrates the atmosphere with the largest apparent size
/// inside the view. Other globes still have their own shaded terrain mesh.
pub struct Sky {
    body: Body,
    center: Vec3,
    sun: Vec3,
    time: f64,
    surface: (Body, Vec3),
    mesh_angle: f32,
    eclipse: [f32; 12],
    rings: Option<(Body, Vec3)>,
}

// Tilt once in the inertial frame. Both the bands and the rings stay in
// the plane of the regular moons as the globe turns underneath the eye.
fn ring_tilt(body: Body) -> Option<f64> {
    match body {
        Body::Jupiter => Some(0.055),
        Body::Saturn => Some(0.466),
        Body::Uranus => Some(1.707),
        Body::Neptune => Some(0.494),
        _ => None,
    }
}

impl Sky {
    fn new(eyes: &[Vec3; BODIES], view: &View, focus: Option<Body>) -> Self {
        let [right, up, forward] = view.axes;
        let camera = |v: Vec3| Vec3::new(v.dot(right), v.dot(up), v.dot(forward));
        let mut body = Body::Earth;
        let mut largest = 0.;
        let mut surface = Body::Earth;
        let mut disc = 0.;
        let mut focused = false;
        let mut rings = None;
        let mut ring_size = 1. / view.focal;
        for candidate in Body::ALL {
            let delta = eyes[candidate as usize] * -1.;
            let distance = delta.len().max(1.);
            // An outer band can still cross the view when the limb is offscreen.
            if ring_tilt(candidate).is_some()
                && candidate.radius() / distance > ring_size
                && view.in_frustum(delta, candidate.radius() * 2.65)
            {
                rings = Some((candidate, delta));
                ring_size = candidate.radius() / distance;
            }
            let r = candidate.radius() + candidate.atmosphere();
            if !view.in_frustum(delta, r + candidate.terrain_bounds().1) {
                continue;
            }
            if view.map && !focused {
                // A parent planet at the edge can loom larger than the
                // selected moon. Prefer the target once its projected
                // radius spans a patch and it covers the chart pivot.
                let radius = candidate.radius();
                let apparent = radius / distance;
                focused = focus == Some(candidate)
                    && apparent * view.focal >= N as f64
                    && delta.dot(forward) > 0.
                    && delta.cross(forward).len() <= radius;
                if focused || apparent > disc {
                    disc = apparent;
                    surface = candidate;
                }
            }
            let size = r / distance;
            if candidate.atmosphere() > 0. && size > largest && view.in_frustum(delta, r) {
                largest = size;
                body = candidate;
            }
        }
        let center = eyes[body as usize] * -1.;
        Self {
            body,
            center: if view.map { camera(center) } else { center },
            sun: (eyes[Body::Sun as usize] * -1.).normalized(),
            time: view.time,
            surface: (surface, eyes[surface as usize] * -1.),
            mesh_angle: view.angle.tan() as f32,
            eclipse: if disc > 0. {
                eclipse::shadows(surface, eyes)
            } else {
                [0.; 12]
            },
            rings,
        }
    }

    fn submit_environment(&self, s: &mut Scene) {
        // Replace the presentation clock with a bounded weather phase. Do
        // the wrap in f64 so long missions and time warp keep their precision.
        const WEATHER_CYCLE: f64 = 48. * 86400.;
        s[7] = (self.time.rem_euclid(WEATHER_CYCLE) / WEATHER_CYCLE) as f32;

        // The local water pass owns this block below 2.5 km. A negative
        // clock selects rings elsewhere. Work in planet radii before f32.
        if let Some((body, delta)) = self.rings {
            let center = delta * body.radius().recip();
            s[87..92].copy_from_slice(&[
                -(body.style() as u8 as f32 + ring_tilt(body).unwrap() as f32 * 0.5),
                center.x as f32,
                center.y as f32,
                center.z as f32,
                body.radius() as f32,
            ]);
        } else if s[87] < 0. {
            s[87..92].fill(0.);
        }
    }

    pub fn submit_map(self, s: &mut Scene) {
        self.submit_environment(s);
        let c = self.center;
        s[35..39].copy_from_slice(&[
            c.x as f32,
            c.y as f32,
            c.z as f32,
            self.body.radius() as f32,
        ]);
        let sun = self.sun;
        s[39..43].copy_from_slice(&[
            sun.x as f32,
            sun.y as f32,
            sun.z as f32,
            f32::from(terrain_key(self.body)),
        ]);
        s[28] = (self.body.angular_speed() * self.time).rem_euclid(std::f64::consts::TAU) as f32;
        s[29] = self.body.atmosphere() as f32;
        // The selected surface shares one orientation with its shadow receiver.
        let (surface, center) = self.surface;
        let (a, b) = (surface.angular_speed() * self.time).sin_cos();
        s[43..51].copy_from_slice(&[
            center.x as f32,
            center.y as f32,
            center.z as f32,
            f32::from(terrain_key(surface)),
            a as f32,
            b as f32,
            surface.radius() as f32,
            self.mesh_angle,
        ]);
        // The chart has no vehicle pose. Clear old shadows on a camera cut.
        s[56..68].copy_from_slice(&self.eclipse);
    }

    pub fn submit_flight(self, s: &mut Scene, local: impl Fn(Vec3) -> Vec3) {
        self.submit_environment(s);
        let c = local(self.center);
        s[35..39].copy_from_slice(&[
            c.x as f32,
            c.y as f32,
            c.z as f32,
            self.body.radius() as f32,
        ]);
        let sun = local(self.sun);
        s[39..42].copy_from_slice(&[sun.x as f32, sun.y as f32, sun.z as f32]);
        s[11] = f32::from(terrain_key(self.body));
        s[19] = self.body.atmosphere() as f32;
    }
}

impl View {
    pub(crate) fn submit_map_lens(&self, scene: &mut Scene, center: (f32, f32)) {
        scene[16..19].copy_from_slice(&[center.0, center.1, self.focal as f32]);
        for (slot, v) in [19, 22, 25].into_iter().zip(self.axes) {
            scene[slot..slot + 3].copy_from_slice(&[v.x as f32, v.y as f32, v.z as f32]);
        }
    }

    fn in_frustum(&self, delta: Vec3, bound: f64) -> bool {
        let z = delta.dot(self.axes[2]);
        z > -bound
            && (0..2).all(|i| {
                delta.dot(self.axes[i]).abs()
                    <= (z + bound) * self.size[i] * 0.5 / self.focal + bound
            })
    }
}

// Two independent vertex lanes. Plain fixed-size arrays allow the
// compiler to vectorize square roots, divides and arithmetic without
// changing the scalar expression order, using a portable scalar fallback.
// Spell out both lanes even for simple arithmetic: iterator adapters
// hid the parallel operations from non-LTO code generation.
#[derive(Clone, Copy)]
struct Pair([f64; 2]);
impl Pair {
    #[inline(always)]
    fn splat(value: f64) -> Self {
        Self([value; 2])
    }
    #[inline(always)]
    fn sqrt(self) -> Self {
        Self([self.0[0].sqrt(), self.0[1].sqrt()])
    }
    #[inline(always)]
    fn min(self, value: f64) -> Self {
        Self([self.0[0].min(value), self.0[1].min(value)])
    }
    #[inline(always)]
    fn max(self, value: f64) -> Self {
        Self([self.0[0].max(value), self.0[1].max(value)])
    }
    #[inline(always)]
    fn clamp(self, low: f64, high: f64) -> Self {
        Self([self.0[0].clamp(low, high), self.0[1].clamp(low, high)])
    }
    #[inline(always)]
    fn min_pair(self, rhs: Self) -> Self {
        Self([self.0[0].min(rhs.0[0]), self.0[1].min(rhs.0[1])])
    }
    #[inline(always)]
    fn max_pair(self, rhs: Self) -> Self {
        Self([self.0[0].max(rhs.0[0]), self.0[1].max(rhs.0[1])])
    }
}
macro_rules! pair_op {
    ($trait:ident, $method:ident, $op:tt) => {
        impl std::ops::$trait for Pair {
            type Output = Self;
            #[inline(always)]
            fn $method(self, rhs: Self) -> Self {
                Self([self.0[0] $op rhs.0[0], self.0[1] $op rhs.0[1]])
            }
        }
    };
}
pair_op!(Add, add, +);
pair_op!(Sub, sub, -);
pair_op!(Mul, mul, *);
pair_op!(Div, div, /);

// Combine nearby marks of similar width once per terrain snapshot. A
// landing site can have thousands of overlapping cuts. Keep the smallest
// width for close views and the largest for the distance fade.
struct Footprint {
    center: Vec3,
    extent: f64,
    narrow: f64,
    wide: f64,
}

fn damage_footprints(
    regions: impl Iterator<Item = (Body, Vec3, f64, f64)>,
) -> [Vec<Footprint>; BODIES] {
    let mut grouped: [Vec<Footprint>; BODIES] = Default::default();
    let mut cells = HashMap::new();
    for (body, center, extent, width) in regions {
        let band = width.log2().floor() as i32;
        let pitch = 8. * 2f64.powi(band);
        let cell = [center.x, center.y, center.z].map(|v| (v / pitch).floor() as i32);
        let marks = &mut grouped[body as usize];
        let index = *cells
            .entry((body as usize, band, cell))
            .or_insert(marks.len());
        if index == marks.len() {
            marks.push(Footprint {
                center,
                extent,
                narrow: width,
                wide: width,
            });
        } else {
            let mark = &mut marks[index];
            mark.extent = mark.extent.max((mark.center - center).len() + extent);
            mark.narrow = mark.narrow.min(width);
            mark.wide = mark.wide.max(width);
        }
    }
    grouped
}

// Local detail changes the viewing distance used by the quadtree, never
// the sampled height field. All distances here are in body radii.
#[derive(Default)]
struct DamageDetail {
    minimum: f64,
    regions: Vec<Region>,
    // Reused for the 81 post evaluations on a single mixed leaf.
    nearby: Vec<Region>,
}

#[derive(Clone, Copy)]
struct Region {
    center: Vec3,
    extent: f64,
    resolution: f64,
    scale: f64,
}

impl DamageDetail {
    // At a shared edge the two patches must use exactly the same value.
    // Each distance cone has slope at most one, as do min and max of
    // these functions. This preserves the split and edge morph bounds.
    // A positive padding gives a lower bound across an entire patch.
    fn lod(&self, point: Vec3, base: f64, padding: f64) -> f64 {
        if self.regions.is_empty() {
            return base;
        }
        self.lod_over(&self.regions, point, base, padding)
    }

    // A mixed leaf uses only its candidate regions. Preserve the base
    // floor even when none of them can reach this particular patch.
    fn post_lod(&self, point: Vec3, base: f64) -> f64 {
        self.lod_over(&self.nearby, point, base, 0.)
    }

    fn lod_over(&self, regions: &[Region], point: Vec3, base: f64, padding: f64) -> f64 {
        let base = base.max(self.minimum);
        let mut lod = base;
        for region in regions {
            let target = region.resolution.max(base * region.scale);
            if target >= lod {
                continue;
            }
            let d = point - region.center;
            let reach = region.extent + padding;
            let d2 = d.dot(d);
            if d2 < (lod - region.resolution + reach).powi(2) {
                lod = target.max(region.resolution + (d2.sqrt() - reach)).min(lod);
            }
        }
        lod
    }

    // On a mixed patch, retain only the regions that can improve on
    // its upper bound at a post. Expand the reach by the patch radius
    // to cover every post, with a margin for unit vector rounding.
    fn prepare_leaf(&mut self, center: Vec3, pad: f64, limit: f64) {
        self.nearby.clear();
        self.nearby.extend(self.regions.iter().copied().filter(|r| {
            let d = center - r.center;
            d.dot(d) <= (limit + pad + r.extent - r.resolution).max(0.).powi(2)
        }));
    }
}

struct Observer<'a> {
    damage: DamageDetail,
    samples: std::cell::RefCell<Option<Box<GridScratch<'a>>>>,
    terrain: &'a Terrain,
    body: Body,
    axes: [Vec3; 3],
    eye: Vec3,
    lod_eye: Vec3,
    projection: f64,
    min_facing: f64,
    altitude: f64,
    clip: Visibility,
    angle: f64,
}

struct Visibility {
    horizon: f64,
    eye_tangent: f64,
    outer2: f64,
    relief2: f64,
    tan: [f64; 2],
    plane_length: [f64; 2],
}

impl Visibility {
    fn new(body: Body, range: f64, tan: [f64; 2], lowering: f64) -> Self {
        // Beyond the two tangent lengths even the highest peak is hidden.
        let reference = inner_radius(body);
        let inner = reference - lowering;
        let outer = body.radius() + body.terrain_bounds().1;
        let tangent = |radius: f64| (radius * radius - inner * inner).max(0.).sqrt();
        Self {
            horizon: tangent(range) + tangent(outer),
            // Cached patch tangents use the reference shell. The sum
            // of the two tangent lengths bounds hypot(old, correction).
            eye_tangent: tangent(range) + tangent(reference),
            outer2: outer * outer,
            relief2: (outer - inner).powi(2),
            tan,
            plane_length: tan.map(|s| (1. + s * s).sqrt()),
        }
    }

    fn shell_radius(&self, size: f64) -> f64 {
        // The normalized cube directions differ by at most half a diagonal.
        // |au−bv|² = (a−b)² + ab|u−v|² for unit directions u and v.
        (self.relief2 + self.outer2 * 0.5 * size * size).sqrt()
    }
}

// Retain a bounded second historical generation for moderate flight
// working sets; never cap the current view or change map streaming.
fn trim_history<V>(cache: &mut TileCache<V>, frame: u64, used: impl Fn(&V) -> u64) {
    if cache.len() > 1200 {
        let keep = if cache.len() <= FLIGHT_HISTORY_LIMIT {
            2
        } else {
            1
        };
        let earliest = frame.saturating_sub(keep);
        cache.retain(|_, p| used(p) >= earliest);
    }
}

impl Landscape {
    pub fn snapshot(&self) -> &Terrain {
        &self.terrain
    }

    pub fn stream_flight(&mut self) {
        self.stream.remaining = Some(FLIGHT_GRIDS);
    }

    pub fn stream_map(&mut self) {
        self.stream.remaining = Some(MAP_GRIDS);
    }

    pub fn begin(&mut self) {
        if self.previous.is_none() {
            self.previous = Some((
                std::mem::take(&mut self.vertices),
                std::mem::take(&mut self.trees),
            ));
        }
        self.stream.remaining = None;
    }

    /// Revision of the exact published terrain/tree/sprite draw arrays.
    /// The arrays may be temporarily absent in a non-scenery frame.
    pub(crate) fn output_revision(&self) -> u64 {
        self.output_revision
    }

    /// Geometry depends on camera-relative body origins, the view
    /// and the physical terrain snapshot. A frame can repeat while paused
    /// or when several draws consume one physics publication.
    pub fn draw_system(&mut self, terrain: &Terrain, eyes: [Vec3; BODIES], view: &View) -> Sky {
        self.draw_focused_system(terrain, eyes, view, None)
    }

    /// A diagnostic still uses the chart's geometry and surface uniforms
    /// with one body centered on the optical axis. No orbital scene is needed.
    pub(crate) fn draw_globe(
        &mut self,
        body: Body,
        distance: f64,
        sun: Vec3,
        view: &View,
        scene: &mut Scene,
    ) {
        let center = view.axes[2] * distance;
        self.output_revision = self.output_revision.wrapping_add(1);
        self.draw(&Terrain::default(), body, center * -1., view);
        Sky {
            body,
            center: Vec3::new(0., 0., distance),
            sun,
            time: view.time,
            surface: (body, center),
            mesh_angle: view.angle.tan() as f32,
            eclipse: [0.; 12],
            rings: None,
        }
        .submit_map(scene);
        // No atmosphere owner. In particular, avoid the Earth-specific
        // shell selected by style even when the supplied depth is zero.
        scene[29] = 0.;
        scene[42] = -1.;
    }

    pub(crate) fn draw_focused_system(
        &mut self,
        terrain: &Terrain,
        eyes: [Vec3; BODIES],
        view: &View,
        focus: Option<Body>,
    ) -> Sky {
        // Focus changes the material and eclipse uniforms only. Geometry
        // remains reusable with the same camera and terrain snapshot.
        let sky = Sky::new(&eyes, view, focus);
        let key = (eyes, *view);
        if self.complete == Some(key)
            && self.terrain.same_snapshot(terrain)
            && let Some(previous) = self.previous.take()
        {
            (self.vertices, self.trees) = previous;
            return sky;
        }
        // Any newly populated output (including a partial streamed map
        // level) conservatively invalidates native residency.
        self.output_revision = self.output_revision.wrapping_add(1);
        for (body, eye) in Body::ALL.into_iter().zip(eyes) {
            self.draw(terrain, body, eye, view);
        }
        // A view that ran out of grid work still needs its next refinement.
        if self.stream.remaining != Some(0) {
            self.complete = Some(key);
        }
        sky
    }

    fn rebuild(&mut self) {
        let Some(previous) = self.previous.take() else {
            return;
        };
        (self.vertices, self.trees) = previous;
        self.complete = None;
        self.vertices.clear();
        self.trees.models.clear();
        self.trees.sprites.clear();
        // Count different views. A long pause cannot age the current
        // patches out of the cache and force a cold start on resume.
        self.frame += 1;
        // Streaming can take several callbacks to fill a zoom level.
        // Keep those grids across callbacks until the global budget is full.
        if self.stream.remaining.is_none() {
            for cache in &mut self.cache {
                trim_history(cache, self.frame, |p| p.used);
            }
            return;
        }
        let count: usize = self.cache.iter().map(HashMap::len).sum();
        if count > CACHE_GRIDS {
            // Evict the least recently used quarter. Never evict the
            // preceding view: a large single view still has to converge.
            let mut used: Vec<_> = self
                .cache
                .iter()
                .flat_map(|c| c.values().map(|p| p.used))
                .collect();
            let cutoff = *used.select_nth_unstable(count - CACHE_GRIDS * 3 / 4).1;
            for cache in &mut self.cache {
                cache.retain(|_, p| p.used > cutoff || p.used + 1 >= self.frame);
            }
        }
    }

    fn sync(&mut self, terrain: &Terrain) {
        if self.terrain.same_snapshot(terrain) {
            return;
        }
        let changed = terrain.changes_since(&self.terrain);
        for (body, cache) in Body::ALL.into_iter().zip(&mut self.cache) {
            cache.retain(|&tile, patch| {
                // Normalization of a cube face is nonexpanding. Include
                // both corner half-widths and the ghost ring used for
                // normals, including samples across an adjacent face.
                let width = body.radius() * (2. / (1u32 << tile.level) as f64);
                let step = width / N as f64;
                let halo = std::f64::consts::SQRT_2 * (width * 0.5 + step);
                let center = tile.cube(0.5, 0.5).normalized();
                if patch.grove.is_some() && changed.affects(body, center, halo) {
                    patch.grove = None;
                }
                !changed.affects_grid(body, center, halo, step)
            });
        }
        self.damage = damage_footprints(terrain.damage_regions());
        self.terrain = terrain.clone();
    }

    fn draw(&mut self, terrain: &Terrain, body: Body, from_center: Vec3, view: &View) {
        self.rebuild();
        self.sync(terrain);
        let r = body.radius();
        let range = from_center.len();
        let (_, high) = body.terrain_bounds();
        if range <= 0.
            || (r + high) * view.focal < range
            || !view.in_frustum(from_center * -1., r + high)
        {
            return;
        }
        let tilt = ring_tilt(body);
        let spin = |v: Vec3| {
            let level = tilt.map_or(v, |angle| v.rotated(Vec3::X, -angle));
            level.rotated(Vec3::Z, body.angular_speed() * view.time)
        };
        let eye = spin(from_center);
        let up = eye * range.recip();
        // Split when one cell spans more than the requested angle.
        // Normalize lengths by the radius of the body being viewed.
        let projection = SPLIT * N as f64 * view.angle.tan();
        // No root can split when even the nearest possible point is
        // smaller than the requested grid. Skip the full contact sample.
        let roots_only = (range - r - high) * projection.min(0.65) >= 2. * SPLIT * r;
        let altitude = if roots_only || !body.is_solid() {
            range - r
        } else {
            range - r - terrain.sample(body, up, 0.).height
        };
        if altitude <= 0. {
            return;
        }
        let tan = view.size.map(|s| s * 0.5 / view.focal);
        let mut observer = Observer {
            damage: Default::default(),
            samples: Default::default(),
            terrain,
            body,
            axes: view.axes.map(spin),
            eye,
            lod_eye: up * (1. + altitude / r),
            projection,
            angle: view.angle,
            // Bound the derivative of the grazing correction for edge morphing.
            min_facing: if view.map {
                (5. * projection * (1. + altitude / r)).max(1. / 25.)
            } else {
                1.
            },
            altitude: altitude / r,
            clip: Visibility::new(
                body,
                range,
                tan,
                if body == Body::Earth {
                    terrain.dry_depth_bound()
                } else {
                    0.
                },
            ),
        };
        observer.focus_damage(&self.damage[body as usize]);
        let cache = &mut self.cache[body as usize];
        let roots: [Tile; 6] = std::array::from_fn(|face| Tile {
            face: face as u8,
            level: 0,
            x: 0,
            y: 0,
        });
        let surface = self
            .stream
            .remaining
            .as_mut()
            .filter(|_| !view.map)
            .and_then(|left| observer.prepare_surface(cache, left, self.frame));
        let streamed_level = self
            .stream
            .remaining
            .is_some()
            .then(|| observer.prepare_grids(cache, self.frame, &roots, &mut self.stream));
        for tile in roots {
            let trees =
                (body.style() == TerrainStyle::Earth && !view.map).then_some(&mut self.trees);
            if let Some(level) = streamed_level {
                observer.visit::<true>(
                    cache,
                    self.frame,
                    tile,
                    Levels {
                        complete: level,
                        surface: surface.as_ref(),
                    },
                    &mut self.vertices,
                    trees,
                );
            } else {
                observer.visit::<false>(
                    cache,
                    self.frame,
                    tile,
                    Levels::ALL,
                    &mut self.vertices,
                    trees,
                );
            }
        }
        #[cfg(test)]
        if let Some(scratch) = observer.samples.into_inner() {
            self.generated += scratch.generated;
        }
    }
}

impl Observer<'_> {
    #[inline(never)]
    fn generate(&self, tile: Tile, width: f64) -> Patch {
        let mut samples = self.samples.borrow_mut();
        let scratch =
            samples.get_or_insert_with(|| Box::new(GridScratch::new(self.terrain, self.body)));
        Patch::generate(self.body, tile, width, scratch)
    }

    fn focus_damage(&mut self, marks: &[Footprint]) {
        if marks.is_empty() {
            return;
        }
        let radius = self.body.radius();
        // Express the ordinary 1.5 m grid stopping rule as an equivalent
        // lower bound on LOD so narrow grooves can refine past it locally.
        let mut finest = 2.;
        while radius * finest > N as f64 * 1.5 {
            finest *= 0.5;
        }
        for mark in marks {
            let center = mark.center * radius.recip();
            let cell = self.base_lod(center) * radius / (SPLIT * N as f64);
            // Keep up to two extra levels. Hand back the grids gradually
            // once even the finer level can no longer resolve this scar.
            let scale = 0.25 + 0.75 * ((cell / mark.wide - 6.) / 4.).clamp(0., 1.);
            if scale < 1. {
                self.damage.minimum = finest * SPLIT;
                self.damage.regions.push(Region {
                    center,
                    extent: mark.extent / radius,
                    resolution: 0.25 * SPLIT * N as f64 * mark.narrow.max(cell) / radius,
                    scale,
                });
            }
        }
    }

    fn lod(&self, n: Vec3) -> f64 {
        self.damage.lod(n, self.base_lod(n), 0.)
    }

    fn base_lod(&self, n: Vec3) -> f64 {
        // Angular span is proportional to interval / eye distance. Use
        // the same reference surface at every level, even at a face seam.
        let distance = (n - self.lod_eye).len();
        let mut lod = self.radial_lod(distance);
        if self.min_facing < 1. {
            // Keep the map lens's projected-area bound at the curved limb.
            let facing = (n.dot(self.lod_eye) - 1.) / distance;
            let projected = self.projection / facing.max(self.min_facing).sqrt();
            lod = lod.max(distance * projected.min(0.65));
        }
        lod
    }

    // Keep the exact expressions from lod() and radial_lod() in the
    // same order in both lanes. Tests compare the morph bits themselves
    // against both independent scalar evaluations, not just the vertices.
    #[inline(always)]
    fn lod_pair(&self, a: Vec3, b: Vec3, inverse_size: f64) -> [f64; 2] {
        let x = Pair([a.x, b.x]);
        let y = Pair([a.y, b.y]);
        let z = Pair([a.z, b.z]);
        let dx = x - Pair::splat(self.lod_eye.x);
        let dy = y - Pair::splat(self.lod_eye.y);
        let dz = z - Pair::splat(self.lod_eye.z);
        let distance = (dx * dx + dy * dy + dz * dz).sqrt();
        let projection = Pair::splat(self.projection);
        let area = (distance / Pair::splat(self.altitude)).clamp(1., 6.25);
        let mut lod = distance * (projection * area.sqrt()).min(0.65);
        if self.body.style() == TerrainStyle::Earth {
            let ridge = Pair::splat(1.25) * distance * projection
                + Pair::splat(SPLIT * N as f64 * 32. / self.body.radius());
            lod = lod.min_pair(ridge);
        }
        if self.min_facing < 1. {
            let facing = (x * Pair::splat(self.lod_eye.x)
                + y * Pair::splat(self.lod_eye.y)
                + z * Pair::splat(self.lod_eye.z)
                - Pair::splat(1.))
                / distance;
            let projected = projection / facing.max(self.min_facing).sqrt();
            lod = lod.max_pair(distance * projected.min(0.65));
        }
        if !self.damage.regions.is_empty() {
            lod = Pair([
                self.damage.post_lod(a, lod.0[0]),
                self.damage.post_lod(b, lod.0[1]),
            ]);
        }
        let values = ((lod * Pair::splat(inverse_size) - Pair::splat(MORPH_START))
            / Pair::splat(MORPH_SPAN))
        .0;
        #[cfg(test)]
        for (value, direction) in values.into_iter().zip([a, b]) {
            let scalar = (self.lod(direction) * inverse_size - 3.36) / 0.52;
            assert_eq!(value.to_bits(), scalar.to_bits());
        }
        values
    }

    fn radial_lod(&self, distance: f64) -> f64 {
        // The apparent area of a patch contracts at a shallow angle.
        // Use the square root for a linear span, keeping a lower bound
        // for silhouettes. Limit its gradient to preserve edge morphs.
        let area = (distance / self.altitude).clamp(1., 6.25);
        let mut lod = distance * (self.projection * area.sqrt()).min(0.65);
        if self.body.style() == TerrainStyle::Earth {
            // A ridge seen edge-on still spans its full width across the
            // skyline. Limit the grazing penalty to 25% plus 32 m per
            // cell, retaining the cheaper area estimate for fine detail.
            let ridge =
                1.25 * distance * self.projection + SPLIT * N as f64 * 32. / self.body.radius();
            lod = lod.min(ridge);
        }
        lod
    }

    fn visible(&self, delta: Vec3, bound: f64) -> bool {
        self.in_view(delta, bound, self.clip.horizon)
    }

    fn in_view(&self, delta: Vec3, bound: f64, horizon: f64) -> bool {
        if delta.dot(delta) > (horizon + bound).powi(2) {
            return false;
        }
        let z = delta.dot(self.axes[2]);
        // The side plane normal is right (or up) ± forward * tan.
        // Leave room for the final conversion to camera-relative f32.
        let bound = bound + 4. * f32::EPSILON as f64 * z.abs();
        z > -bound
            && (0..2).all(|i| {
                delta.dot(self.axes[i]).abs()
                    <= z * self.clip.tan[i] + bound * self.clip.plane_length[i]
            })
    }

    fn visible_child(&self, parent: &Patch, tile: Tile) -> bool {
        let mid = parent.points[tile.offset() + (ROW + 1) * (N / 4)].pos;
        // Allow another parent cell of detail beyond the observed slopes.
        // A fixed fraction of the reference radius alone misses Vesta's cliffs.
        let width = self.body.radius() * tile.size();
        let measured = parent.quadrants[tile.quadrant()].radius;
        let local = (1.1 * width).max(measured + width / 4.);
        let shell = self.clip.shell_radius(tile.size());
        let delta = mid - self.eye;
        if self.visible(delta, local.min(shell)) {
            return true;
        }
        if local >= shell || self.terrain.revision() == 0 {
            return false;
        }
        // Overlapping cuts can disappear entirely between parent posts.
        // Only query the edit index when it could rescue a rejected tile.
        let extra = self.terrain.mesh_edit_margin(self.body, mid, width / 4.);
        let edited = measured + width / 4. + extra;
        edited > local && self.visible(delta, edited.min(shell))
    }

    fn visible_leaf(&self, patch: &Patch, parent: Option<&Patch>, tile: Tile) -> bool {
        let mid = patch.points[COUNT / 2].pos;
        let mut bounds = patch.bounds;
        if let Some(parent) = parent {
            // Every morphed position is a convex combination of a fine
            // post and one of these 25 coarse posts. Enclose both grids
            // even if an edit has replaced just one of the two cached tiles.
            let coarse = parent.quadrants[tile.quadrant()];
            let center = parent.points[tile.offset() + (ROW + 1) * (N / 4)].pos;
            bounds.radius = bounds.radius.max(coarse.radius + (mid - center).len());
            bounds.tangent = bounds.tangent.max(coarse.tangent);
        }
        self.in_view(
            mid - self.eye,
            bounds.radius,
            self.clip.eye_tangent + bounds.tangent,
        )
    }

    // Normalizing a cube face is nonexpanding. Every post on this tile,
    // at any finer subdivision, lies within half its diagonal of center.
    fn distance_span(&self, center: Vec3, size: f64) -> (f64, f64) {
        let d = (center - self.lod_eye).len();
        let margin = 16. * f64::EPSILON * (1. + d);
        let radius = size * std::f64::consts::FRAC_1_SQRT_2;
        let nearest = ((d - radius).max(self.altitude) - margin).max(0.);
        (nearest, d + radius + margin)
    }

    fn splits(&self, tile: Tile, center: Vec3) -> bool {
        let size = tile.size();
        if self.damage.regions.is_empty() && self.body.radius() * size <= N as f64 * 1.5 {
            return false;
        }
        let lod = self.lod(center);
        if lod >= SPLIT * size {
            return false;
        }
        // Each child snaps onto its 5 × 5 parent quadrant above this
        // threshold. If even the nearest post is snapped, the four child
        // draws reduce to the same 8 × 8 cells as one full parent. The
        // grazing correction only increases the radial lower bound. The
        // parent itself is unmorphed since 2.65 + sqrt(1/2) < 3.36.
        // Preserve the Earth scatter visit even when its grid collapses.
        let snapped = (MORPH_START + MORPH_SPAN) * (0.5 * size);
        if lod < snapped || (self.body == Body::Earth && tile.level + 1 == GROVE_LEVEL) {
            return true;
        }
        let (near, _) = self.distance_span(center, size);
        if self.damage.lod(
            center,
            self.radial_lod(near),
            size * std::f64::consts::FRAC_1_SQRT_2,
        ) < snapped
        {
            return true;
        }
        #[cfg(test)]
        for y in 0..=2 * N {
            for x in 0..=2 * N {
                // Check every skipped post independently, including cube
                // seams, grazing views and streaming transitions.
                let step = (2 * N) as f64;
                let n = tile.cube(x as f64 / step, y as f64 / step).normalized();
                let lod = self.lod(n) / size;
                assert!((lod * 2. - 3.36) / 0.52 >= 1.);
                if x % 2 == 0 && y % 2 == 0 {
                    assert!(lod <= 3.36);
                }
            }
        }
        false
    }

    // Only complete levels can use the ordinary edge morph. Close flight
    // stitches the boundary of its finer region onto that complete level.
    fn prepare_grids(
        &self,
        cache: &mut TileCache<Patch>,
        frame: u64,
        roots: &[Tile],
        stream: &mut GridStream,
    ) -> u8 {
        let remaining = stream.remaining.as_mut().unwrap();
        stream.level.clear();
        stream.level.extend_from_slice(roots);
        while !stream.level.is_empty() {
            stream.next.clear();
            for &tile in &stream.level {
                let patch = match cache.entry(tile) {
                    std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                    std::collections::hash_map::Entry::Vacant(e) => {
                        // Always admit the six roots of each visible body.
                        if *remaining == 0 && tile.level > 0 {
                            return tile.level - 1;
                        }
                        *remaining = remaining.saturating_sub(1);
                        e.insert(self.generate(tile, self.body.radius() * tile.size()))
                    }
                };
                patch.used = frame;
                // Only enqueue children that would be visited. Their
                // parent's grid is available here without another lookup.
                patch.prepared = 0;
                if self.splits(tile, patch.center) {
                    patch.prepared = GRID_SPLIT;
                    for (i, child) in tile.children().into_iter().enumerate() {
                        if self.visible_child(patch, child) {
                            patch.prepared |= 1 << i;
                            stream.next.push(child);
                        }
                    }
                }
            }
            std::mem::swap(&mut stream.level, &mut stream.next);
        }
        u8::MAX
    }

    fn visit<const PREPARED: bool>(
        &mut self,
        cache: &mut TileCache<Patch>,
        frame: u64,
        tile: Tile,
        levels: Levels<'_>,
        out: &mut Vec<Vertex>,
        mut trees: Option<&mut Instances>,
    ) {
        let size = tile.size();
        let width = self.body.radius() * size;
        let patch = if PREPARED {
            // prepare_grids has admitted every node up to max_level,
            // including the roots, and computed this view's mask.
            let patch = cache.get_mut(&tile).expect("complete streamed level");
            debug_assert_eq!(patch.used, frame);
            patch
        } else {
            cache
                .entry(tile)
                .or_insert_with(|| self.generate(tile, width))
        };
        patch.used = frame;
        // One permanent scatter grid per level-12 patch, independent of the
        // visible mesh level. Skip generation outside the tallest tree's range.
        if tile.level == GROVE_LEVEL
            && let Some(output) = trees.as_deref_mut()
        {
            let delta = patch.points[COUNT / 2].pos - self.eye;
            if delta.len() < width + 14. / (0.95 * self.angle) {
                let grove = patch
                    .grove
                    .get_or_insert_with(|| trees::Grove::generate(tile, self.terrain));
                grove.emit(self, &mut output.models, &mut output.sprites);
            }
        }

        if tile.level < levels.complete
            && if PREPARED {
                patch.prepared & GRID_SPLIT != 0
            } else {
                self.splits(tile, patch.center)
            }
        {
            let children = tile.children();
            let mask = if PREPARED {
                patch.prepared
            } else {
                children.iter().enumerate().fold(0u8, |mask, (i, &child)| {
                    if self.visible_child(patch, child) {
                        mask | (1 << i)
                    } else {
                        mask
                    }
                })
            };
            for (i, child) in children.into_iter().enumerate() {
                if mask & (1 << i) != 0 {
                    self.visit::<PREPARED>(cache, frame, child, levels, out, trees.as_deref_mut());
                }
            }
            return;
        }

        let patch = &cache[&tile];
        let parent = (tile.level > 0).then(|| &cache[&tile.parent()]);
        let surface = levels
            .surface
            .filter(|area| tile.level == levels.complete && area.splits(tile, patch));
        if surface.is_none() && !self.visible_leaf(patch, parent, tile) {
            return;
        }
        let start = out.len();
        self.write_grid(tile, patch, parent, out);
        if let Some(area) = surface {
            let grid = out[start..].try_into().expect("one terrain grid");
            out.truncate(start);
            area.emit(self, cache, tile, &grid, out);
        }
    }

    fn write_grid(
        &mut self,
        tile: Tile,
        patch: &Patch,
        parent: Option<&Patch>,
        out: &mut Vec<Vertex>,
    ) {
        let size = tile.size();
        let offset = tile.offset();
        // The distance varies by at most sqrt(1/2) tile widths from
        // the centre. At a split the parent is still full resolution
        // (2.65 + .71), its children fully collapsed (2*(2.65 - .71)).
        // The tile size and its reciprocal are exactly representable
        // powers of two, so multiplication has the same rounded result.
        let inverse_size = f64::from_bits((1022 + u64::from(tile.level)) << 52);
        let morph = |lod: f64| (lod * inverse_size - MORPH_START) / MORPH_SPAN;

        let uniform = parent.and_then(|_| {
            let (lo, hi) = self.distance_span(patch.center, size);
            let mut upper = self.radial_lod(hi);
            if self.min_facing < 1. {
                // The map-facing term is nonnegative and bounded above by
                // its value at the minimum permitted facing and far range.
                upper = upper.max(hi * (self.projection / self.min_facing.sqrt()).min(0.65));
            }
            // The result is monotone in the base LOD and in distance
            // to each mark. Shrink the reach of every mark by the patch
            // radius for an upper bound, expand it for a lower bound.
            let pad = size * std::f64::consts::FRAC_1_SQRT_2 + 32. * f64::EPSILON;
            let limit = self.damage.lod(patch.center, upper, -pad);
            if morph(limit) <= 0. {
                Some(0.)
            } else if morph(self.damage.lod(patch.center, self.radial_lod(lo), pad)) >= 1. {
                Some(1.)
            } else {
                if !self.damage.regions.is_empty() {
                    self.damage.prepare_leaf(patch.center, pad, limit);
                }
                None
            }
        });
        let view = |v: Vec3| self.axes.map(|axis| v.dot(axis) as f32);
        let vertex = |p: Point| Vertex {
            view: view(p.pos - self.eye),
            normal: view(p.normal),
            material: p.material as f32,
            // Earth uses both channels for its climate and tree cover.
            // Other worlds use a negative terrain key and one blend.
            biome: if self.body == Body::Earth {
                (p.biome * 32767.) as i16
            } else {
                -terrain_key(self.body)
            },
            cover: u16::from_be_bytes([
                ((if self.body.style() == TerrainStyle::Earth {
                    p.cover
                } else {
                    p.biome
                }) * 255.)
                    .round() as u8,
                (p.scar * 255.).round() as u8,
            ]),
        };
        let direction = |i: usize| {
            tile.cube((i % ROW) as f64 / N as f64, (i / ROW) as f64 / N as f64)
                .normalized()
        };
        out.reserve(COUNT);
        if let Some(parent) = parent.filter(|_| uniform != Some(0.)) {
            if uniform == Some(1.) {
                // All odd rows and columns have snapped onto the coarse
                // grid. Project 25 distinct points, preserving the 81 slots
                // addressed by the shared patch index buffer.
                for y in 0..=N / 2 {
                    let start = offset + y * ROW;
                    let coarse: [_; N / 2 + 1] =
                        std::array::from_fn(|x| vertex(parent.points[start + x]));
                    let row: [_; ROW] = std::array::from_fn(|x| coarse[x / 2]);
                    out.extend_from_slice(&row);
                    if y < N / 2 {
                        out.extend_from_slice(&row);
                    }
                }
            } else {
                let dirs = patch
                    .directions
                    .get_or_init(|| Box::new(std::array::from_fn(direction)));
                // Batch only the mixed leaf's expensive LOD evaluations.
                // The following projection/emission pass remains in the
                // original row-major order with its exact snapped cache.
                let mut morphs = [0.; COUNT];
                let (pairs, last) = dirs.as_chunks::<2>();
                let (values, tail) = morphs.as_chunks_mut::<2>();
                for (&[a, b], value) in pairs.iter().zip(values) {
                    *value = self.lod_pair(a, b, inverse_size);
                }
                for (&dir, value) in last.iter().zip(tail) {
                    *value = morph(self.damage.post_lod(dir, self.base_lod(dir)));
                }
                let mut snapped = [[None; N / 2 + 1]; N / 2 + 1];
                out.extend(patch.points.iter().enumerate().map(|(i, &point)| {
                    let t = morphs[i];
                    if t > 0. {
                        let y = i / ROW / 2;
                        let x = i % ROW / 2;
                        let idx = offset + y * ROW + x;
                        if t >= 1. {
                            *snapped[y][x].get_or_insert_with(|| vertex(parent.points[idx]))
                        } else {
                            vertex(point.blend(parent.points[idx], t))
                        }
                    } else {
                        vertex(point)
                    }
                }));
            }
        } else {
            out.extend(patch.points.iter().copied().map(vertex));
        }
        #[cfg(test)]
        if let Some(parent) = parent {
            let reference_size = 2. / (1u32 << tile.level) as f64;
            assert_eq!(size.to_bits(), reference_size.to_bits());
            for (i, emitted) in out[out.len() - COUNT..].iter().enumerate() {
                // Keep the original division and independent point-by-point
                // projection as the reference for both exact shortcuts.
                let t = (self.lod(direction(i)) / reference_size - 3.36) / 0.52;
                if let Some(uniform) = uniform {
                    assert_eq!(uniform, t.clamp(0., 1.));
                }
                let point = patch.points[i];
                let idx = offset + (i / ROW / 2) * ROW + i % ROW / 2;
                let expected = if t > 0. {
                    point.blend(parent.points[idx], t)
                } else {
                    point
                };
                assert_eq!(*emitted, vertex(expected));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn view() -> View {
        View {
            axes: [Vec3::X, Vec3::Z, Vec3::Y * -1.],
            size: [1440., 900.],
            focal: 1200.,
            angle: 0.5_f64.to_radians(),
            map: false,
            time: 0.,
        }
    }

    #[test]
    fn fully_snapped_children_emit_exactly_the_parent_posts() {
        let terrain = Terrain::default();
        for body in [Body::Earth, Body::Moon, Body::Vesta, Body::Iapetus] {
            for level in [4, 8, GROVE_LEVEL - 1, 14] {
                let tile = Tile {
                    face: 2,
                    x: 1 << (level - 1),
                    y: 1 << (level - 1),
                    level,
                };
                let center = tile.cube(0.5, 0.5).normalized();
                let angle = 0.5_f64.to_radians();
                let projection = SPLIT * N as f64 * angle.tan();
                let altitude = 2.25 * tile.size() / projection;
                let height = terrain.sample(body, center, 0.).height;
                let eye = center * ((1. + altitude) * body.radius() + height);
                let right = center.cross(Vec3::Z).normalized();
                let mut observer = Observer {
                    damage: Default::default(),
                    samples: Default::default(),
                    terrain: &terrain,
                    body,
                    axes: [right, center.cross(right), center * -1.],
                    eye,
                    lod_eye: center * (1. + altitude),
                    projection,
                    min_facing: 1.,
                    altitude,
                    clip: Visibility::new(body, eye.len(), [1., 1.], 0.),
                    angle,
                };
                // Tree scatter must still visit its anchor grids.
                let has_grove = body == Body::Earth && level + 1 == GROVE_LEVEL;
                assert_eq!(observer.splits(tile, center), has_grove);
                if has_grove {
                    continue;
                }
                let mut cache = TileCache::default();
                let width = body.radius() * tile.size();
                cache.insert(tile.parent(), observer.generate(tile.parent(), 2. * width));
                let mut merged = Vec::new();
                observer.visit::<false>(&mut cache, 1, tile, Levels::ALL, &mut merged, None);
                assert_eq!(merged.len(), COUNT, "{body:?} level {level}");
                let mut separate = Vec::new();
                for child in tile.children() {
                    separate.clear();
                    observer.visit::<false>(&mut cache, 1, child, Levels::ALL, &mut separate, None);
                    assert_eq!(separate.len(), COUNT, "{body:?} level {level} child");
                    for (i, vertex) in separate.iter().enumerate() {
                        let idx = child.offset() + (i / ROW / 2) * ROW + i % ROW / 2;
                        assert_eq!(*vertex, merged[idx]);
                    }
                }
            }
        }
    }

    #[test]
    fn paired_lod_preserves_each_scalar_morph_across_styles_and_limits() {
        let terrain = Terrain::default();
        for body in Body::ALL {
            for altitude in [1e-20, 1e-9, 1e-5, 0.01, 0.15, 1., 1e3] {
                for min_facing in [0.04, 0.47, 0.999, 1., 2.] {
                    for angle in [0.1_f64, 0.5, 2.].map(f64::to_radians) {
                        let observer = Observer {
                            damage: Default::default(),
                            samples: Default::default(),
                            terrain: &terrain,
                            body,
                            axes: [Vec3::X, Vec3::Z, Vec3::Y * -1.],
                            eye: Vec3::Y * body.radius(),
                            lod_eye: Vec3::Y * (1. + altitude),
                            projection: SPLIT * N as f64 * angle.tan(),
                            min_facing,
                            altitude,
                            clip: Visibility::new(body, body.radius(), [1.; 2], 0.),
                            angle,
                        };
                        // Include the exact eye direction (distance can
                        // round to zero), opposite/limb directions, and
                        // points near the 6.25×-altitude radial cap.
                        for a in [
                            Vec3::Y,
                            Vec3::Y * -1.,
                            Vec3::X,
                            Vec3::new(6.25 * altitude, 1., 0.).normalized(),
                        ] {
                            for b in [Vec3::Z, Vec3::new(1., 1., 1.).normalized(), a] {
                                for level in [0_u8, 3, 10, 19, 26, 31] {
                                    let size = 2. / f64::from(1u32 << level);
                                    let pair = observer.lod_pair(a, b, size.recip());
                                    let scalar = [a, b].map(|direction| {
                                        (observer.lod(direction) / size - 3.36) / 0.52
                                    });
                                    assert_eq!(pair.map(f64::to_bits), scalar.map(f64::to_bits));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn dyadic_tile_size_and_inverse_are_bit_exact() {
        for level in 0..32 {
            let tile = Tile {
                face: 0,
                level,
                x: 0,
                y: 0,
            };
            let size = 2. / f64::from(1u32 << level);
            assert_eq!(tile.size().to_bits(), size.to_bits());
            let inverse = f64::from_bits((1022 + u64::from(level)) << 52);
            for a in [0., -0., f64::MIN_POSITIVE, 1e-12, 0.8, 1., f64::MAX] {
                assert_eq!((a / size).to_bits(), (a * inverse).to_bits());
            }
            for boundary in [3.36 * size, 3.88 * size] {
                for a in [boundary.next_down(), boundary, boundary.next_up()] {
                    assert_eq!((a / size).to_bits(), (a * inverse).to_bits());
                }
            }
        }
    }

    // Project the two triangles of each grid cell relative to a test ray.
    // Degenerate triangles at a morph boundary count as no coverage.
    fn covers(vertices: &[Vertex], ray: [f32; 2]) -> bool {
        vertices.chunks_exact(COUNT).any(|tile| {
            let point = |i: usize| {
                let [x, y, z] = tile[i].view;
                [x - ray[0] * z, y - ray[1] * z]
            };
            let triangle = |i: usize, j: usize, k: usize| {
                if [i, j, k].into_iter().any(|v| tile[v].view[2] <= 0.) {
                    return false;
                }
                let edge = |a: [f32; 2], b: [f32; 2]| a[0] * b[1] - a[1] * b[0];
                let (a, b, c) = (point(i), point(j), point(k));
                let (u, v, w) = (edge(a, b), edge(b, c), edge(c, a));
                let lo = u.min(v).min(w);
                let hi = u.max(v).max(w);
                lo >= 0. && hi > 0. || hi <= 0. && lo < 0.
            };
            (0..N * N).any(|cell| {
                let i = cell + cell / N;
                triangle(i, i + 1, i + ROW + 1) || triangle(i, i + ROW + 1, i + ROW)
            })
        })
    }

    #[test]
    fn inspecting_phobos_keeps_its_texture_with_mars_on_the_edge() {
        let mut view = view();
        view.map = true;
        let terrain = Terrain::default();
        let mut mesh = Landscape::default();
        let mut eyes = [Vec3::X * 1e14; BODIES];
        let moon = Body::Phobos;
        eyes[moon as usize] = Vec3::Y * (4.5 * moon.radius());
        eyes[Body::Mars as usize] = Vec3::new(-2., 3., 0.) * Body::Mars.radius();
        let mut before = [0.; 92];
        mesh.begin();
        mesh.draw_system(&terrain, eyes, &view)
            .submit_map(&mut before);
        assert_eq!(before[46], f32::from(terrain_key(Body::Mars)));
        let revision = mesh.output_revision();
        let mut scene = [0.; 92];
        mesh.begin();
        mesh.draw_focused_system(&terrain, eyes, &view, Some(moon))
            .submit_map(&mut scene);
        assert_eq!(mesh.output_revision(), revision);
        assert_eq!(scene[46], f32::from(terrain_key(moon)));
        assert_eq!(scene[49], moon.radius() as f32);
        assert_eq!(scene[56..68], eclipse::shadows(moon, &eyes));
        assert_eq!(scene[35..43], before[35..43]);

        // During a camera cut and at system scale keep the larger disc.
        for position in [Vec3::new(2., 4.5, 0.), Vec3::Y * 1000., Vec3::Y * -5.] {
            eyes[moon as usize] = position * moon.radius();
            let sky = Sky::new(&eyes, &view, Some(moon));
            assert_eq!(sky.surface.0, Body::Mars);
        }
    }

    #[test]
    fn flight_and_map_share_weather_time_across_rotations() {
        let mut view = view();
        let eyes = [Vec3::Y * (Body::Earth.radius() * 3.); BODIES];
        for (days, phase) in [(0., 0.), (1., 1. / 48.), (12., 0.25), (48012., 0.25)] {
            view.time = days * 86400.;
            let mut scene = [0.; 92];
            for map in [true, false] {
                scene[7] = 1.5;
                view.map = map;
                let sky = Sky::new(&eyes, &view, None);
                if map {
                    sky.submit_map(&mut scene);
                } else {
                    sky.submit_flight(&mut scene, |p| p);
                }
                assert_eq!(scene[7], phase);
            }
        }
    }

    #[test]
    fn system_views_select_visible_terrain_palettes_and_atmospheres() {
        let terrain = Terrain::default();
        let mut view = view();
        view.time = 23456.;
        let mut mesh = Landscape::default();
        for body in Body::ALL {
            let eye = body.position(view.time) + Vec3::Y * (body.radius() * 3.);
            let eyes = Body::ALL.map(|b| eye - b.position(view.time));
            let expected = -terrain_key(body);
            assert_eq!((-expected >> 7) as u8, body as u8);
            assert_eq!((-expected & 127) as u8, body.style() as u8);
            for map in [false, true] {
                view.map = map;
                mesh.begin();
                let sky = mesh.draw_system(&terrain, eyes, &view);
                let mut scene = [0.; 92];
                if map {
                    sky.submit_map(&mut scene);
                    assert_eq!(scene[50], view.angle.tan() as f32);
                } else {
                    sky.submit_flight(&mut scene, |p| p);
                }
                if body.atmosphere() > 0. {
                    assert_eq!(
                        scene[if map { 42 } else { 11 }],
                        f32::from(terrain_key(body))
                    );
                    assert_eq!(scene[38], body.radius() as f32);
                    assert_eq!(scene[if map { 29 } else { 19 }], body.atmosphere() as f32);
                    assert_eq!(
                        scene[if map { 37 } else { 36 }].abs(),
                        (3. * body.radius()) as f32
                    );
                }
                let sun = scene[39..42].iter().map(|v| v * v).sum::<f32>();
                assert!((sun - 1.).abs() < 1e-5);
                if let Some(tilt) = ring_tilt(body) {
                    assert_eq!((-scene[87]) as u8, body.style() as u8);
                    assert!((f64::from((-scene[87]).fract()) * 2. - tilt).abs() < 3e-6);
                    assert_eq!(&scene[88..92], &[0., -3., 0., body.radius() as f32]);
                }
                assert!(mesh.cache[body as usize].len() >= 6);
                assert!(
                    mesh.vertices.iter().any(|v| v.biome.min(0) == expected),
                    "{body:?}"
                );
                assert!(mesh.vertices.iter().all(|v| v.material.is_finite()
                    && v.view.iter().chain(&v.normal).all(|f| f.is_finite())));
                assert!(covers(&mesh.vertices, [0., 0.]), "{body:?}");
            }
        }
    }

    #[test]
    fn rings_clear_on_turning_away_and_preserve_water_clock() {
        let mut view = view();
        let mut eyes = [Vec3::Z * 1e14; BODIES];
        eyes[Body::Saturn as usize] = Vec3::new(5., 4., 0.) * Body::Saturn.radius();
        let mut scene = [0.; 92];
        Sky::new(&eyes, &view, None).submit_flight(&mut scene, |v| v);
        assert!(scene[87] < 0.);
        view.axes[2] = Vec3::Y;
        Sky::new(&eyes, &view, None).submit_map(&mut scene);
        assert_eq!(scene[87..92], [0.; 5]);
        scene[87] = 92.;
        Sky::new(&eyes, &view, None).submit_flight(&mut scene, |v| v);
        assert_eq!(scene[87], 92.);
    }

    #[test]
    fn streamed_flight_reuses_zoom_levels_and_reaches_the_full_mesh() {
        let terrain = Terrain::default();
        let mut view = view();
        view.axes = [Vec3::X, Vec3::Y, Vec3::Z * -1.];
        let mut eyes = [Vec3::Z * 1e13; BODIES];
        eyes[0] = Vec3::new(19., Body::Earth.radius() + 10., -80.);
        let mut reference = Landscape::default();
        reference.begin();
        reference.draw_system(&terrain, eyes, &view);
        let total = reference.cache[0].len();
        assert!(total > FLIGHT_GRIDS && !reference.trees.sprites.is_empty());
        let mut live = Landscape::default();
        for _ in 0..total.div_ceil(FLIGHT_GRIDS) {
            let before = live.cache[0].len();
            live.begin();
            live.stream_flight();
            live.draw_system(&terrain, eyes, &view);
            assert!((1..=FLIGHT_GRIDS).contains(&(live.cache[0].len() - before)));
            assert!(!live.vertices.is_empty());
        }
        // Pull back beyond the horizon, then reverse the wheel. The
        // original view must return at full detail in one callback.
        let mut far = eyes;
        far[0] = Vec3::Z * 3e6;
        for _ in 0..4 {
            live.begin();
            live.stream_flight();
            live.draw_system(&terrain, far, &view);
        }
        live.begin();
        live.stream_flight();
        live.draw_system(&terrain, eyes, &view);
        assert!(live.vertices == reference.vertices);
        assert_eq!(live.trees.models, reference.trees.models);
        assert_eq!(live.trees.sprites, reference.trees.sprites);
    }

    #[test]
    fn streamed_map_covers_lower_edge_and_converges_to_capture() {
        use crate::{
            Game, mission,
            platform::{Frame, test_input},
        };

        let mut game = Game::default();
        game.launch();
        let m = game.mission();
        m.run.sim.launch();
        m.advance(90.);
        m.view = mission::View::Map;
        m.chart.camera.set_view(0., 20.62648, 48.);

        // Pause at this instant. A zero-delta capture requests full detail.
        let mut input = test_input();
        input.dt = 0.;
        input.hits[b'P' as usize] = 1;
        let mut capture = Frame::default();
        game.render(&input, &mut capture);
        let total = capture.terrain.cache[0].len();
        assert!(total > MAP_GRIDS);
        let s = &capture.scene;
        // The map pivot is above centre. A symmetric half-height frustum
        // incorrectly culls the strip visible below the instruments.
        let rays =
            [0.1, 0.5, 0.9].map(|x| [(x * s[0] - s[16]) / s[18], (s[17] - 0.99 * s[1]) / s[18]]);
        let mut live = Frame::default();
        for step in 1..=total.div_ceil(MAP_GRIDS) {
            let before = live.terrain.cache[0].len();
            live.vertices.clear();
            game.render(&test_input(), &mut live);
            let added = live.terrain.cache[0].len() - before;
            assert!(
                (1..=MAP_GRIDS).contains(&added),
                "step {step} added {added} tiles"
            );
            for ray in rays {
                assert!(
                    covers(&live.terrain.vertices, ray),
                    "step {step} missed {ray:?}"
                );
            }
        }
        assert!(live.terrain.vertices == capture.terrain.vertices);
        // A stream that consumed its final grid allowance exactly can
        // confirm completion on the next frame. Only then can it reuse.
        live.vertices.clear();
        game.render(&test_input(), &mut live);
        let frame = live.terrain.frame;
        live.vertices.clear();
        game.render(&test_input(), &mut live);
        assert_eq!(live.terrain.frame, frame);
        assert!(live.terrain.vertices == capture.terrain.vertices);
    }

    #[test]
    fn t08_stream_interrupted_by_camera_cut_and_terrain_edits() {
        let base = Terrain::default();
        let body = Body::Moon;
        let up = (Vec3::X + Vec3::Y).normalized();
        let right = up.cross(Vec3::Z).normalized();
        let mut near = view();
        near.map = true;
        near.axes = [right, right.cross(up), up * -1.];
        let mut eyes = [Vec3::Z * 1e14; BODIES];
        eyes[body as usize] = up * (body.radius() + base.height(body, up, 0.) + 20.);
        let mut far = near;
        far.axes = [Vec3::Y, Vec3::Z, Vec3::X];
        let mut far_eyes = eyes;
        far_eyes[body as usize] = Vec3::X * -15_000_000.;
        let mut edited = base.clone();
        edited.excavate(body, up, 16., 0.5).unwrap();

        let stream = |mesh: &mut Landscape, terrain, positions, view| {
            mesh.begin();
            mesh.stream_map();
            mesh.draw_system(terrain, positions, view);
        };
        let mut original = Landscape::default();
        original.begin();
        original.draw_system(&base, eyes, &near);
        for (before, terrain) in [(&base, &base), (&base, &edited), (&edited, &base)] {
            let mut live = Landscape::default();
            let mut cold = Landscape::default();
            cold.begin();
            cold.draw_system(terrain, eyes, &near);
            let total = cold.cache[body as usize].len();
            assert!(total > MAP_GRIDS);
            assert_eq!(
                cold.vertices == original.vertices,
                terrain.same_snapshot(&base)
            );

            // Interrupt the first budget-limited near view; the far view
            // can also publish the changed or restored terrain snapshot.
            stream(&mut live, before, eyes, &near);
            assert_eq!(live.cache[body as usize].len(), MAP_GRIDS);
            assert!(live.complete.is_none());
            assert_ne!(live.vertices, cold.vertices);
            stream(&mut live, terrain, far_eyes, &far);
            let matches = |m: &Landscape| {
                m.vertices == cold.vertices
                    && m.trees.models == cold.trees.models
                    && m.trees.sprites == cold.trees.sprites
            };
            let bound = total.div_ceil(MAP_GRIDS) + 2;
            let mut converged = false;
            for frame in 1..=bound {
                stream(&mut live, terrain, eyes, &near);
                if matches(&live) && live.complete == Some((eyes, near)) {
                    eprintln!(
                        "map cut edit_before={} edit_after={}: {frame}/{bound} frames, {total} grids",
                        !before.same_snapshot(&base),
                        !terrain.same_snapshot(&base)
                    );
                    converged = true;
                    break;
                }
            }
            assert!(converged, "did not converge within {bound} frames");
            let frame = live.frame;
            stream(&mut live, terrain, eyes, &near);
            assert_eq!(live.frame, frame);
            assert!(matches(&live));
        }
    }

    #[test]
    fn t08_mixed_direction_arrays_follow_live_patch_cache() {
        fn count(mesh: &Landscape) -> usize {
            mesh.cache
                .iter()
                .flat_map(|m| m.values())
                .filter(|p| p.directions.get().is_some())
                .count()
        }
        let terrain = Terrain::default();
        let body = Body::Earth;
        let mut mesh = Landscape::default();
        let mut near = view();
        near.axes = [Vec3::X, Vec3::Y, Vec3::Z * -1.];
        let mut eyes = [Vec3::Z * 1e14; BODIES];
        eyes[body as usize] = Vec3::new(19., body.radius() + 20., -80.);
        mesh.begin();
        mesh.draw_system(&terrain, eyes, &near);
        let before = count(&mesh);
        assert!(before > 0 && mesh.cache[body as usize].len() > 1200);
        let old_tiles: Vec<_> = mesh.cache[body as usize]
            .iter()
            .filter(|(_, p)| p.directions.get().is_some())
            .map(|(&t, _)| t)
            .collect();
        assert_eq!(old_tiles.len(), before);
        for _ in 0..4 {
            mesh.begin();
            mesh.draw_system(&terrain, eyes, &near);
            assert_eq!(count(&mesh), before);
        }

        // Invalidate a populated tile without relying on a particular
        // retention time. Keep the body offscreen so no tiles are refilled.
        let tile = old_tiles
            .iter()
            .max_by_key(|t| (t.level, t.face, t.x, t.y))
            .unwrap();
        let mut edited = terrain.clone();
        edited
            .excavate(body, tile.cube(0.5, 0.5), 16., 0.5)
            .unwrap();
        eyes[body as usize] = Vec3::Z * 1e14;
        mesh.begin();
        mesh.draw_system(&edited, eyes, &near);
        let cache = &mesh.cache[body as usize];
        assert!(!cache.contains_key(tile));
        let retained = old_tiles.iter().filter(|t| cache.contains_key(t)).count();
        assert!(retained < before);
        assert_eq!(count(&mesh), retained);
        eprintln!(
            "peak {before} mixed direction arrays: {} bytes",
            before * size_of::<Directions>()
        );
    }

    #[test]
    fn t08_same_level_ghost_samples_match_direct_terrain() {
        fn assert_direct(terrain: &Terrain, body: Body, tile: Tile, grid: &SampleGrid) {
            let width = body.radius() * tile.size();
            for (i, &(pos, surface)) in grid.iter().enumerate() {
                let x = (i % GRID_SIDE) as f64 - 1.;
                let y = (i / GRID_SIDE) as f64 - 1.;
                let unit = tile.cube(x / N as f64, y / N as f64).normalized();
                let expected = terrain.mesh_sample(body, unit, width / N as f64);
                let p = unit * (body.radius() + expected.height);
                assert_eq!(
                    [pos.x, pos.y, pos.z].map(f64::to_bits),
                    [p.x, p.y, p.z].map(f64::to_bits)
                );
                assert_eq!(
                    [surface.height, surface.material, surface.biome].map(f64::to_bits),
                    [expected.height, expected.material, expected.biome].map(f64::to_bits)
                );
            }
        }
        let body = Body::Moon;
        let base = Terrain::default();
        let tile = Tile {
            face: 2,
            level: 11,
            x: 1024,
            y: 1024,
        };
        let mut edited = base.clone();
        edited
            .excavate(body, tile.cube(0.5, 0.5), 16., 0.5)
            .unwrap();
        for terrain in [&base, &edited, &base] {
            let mut scratch = GridScratch::new(terrain, body);
            for face in 0..6 {
                let t = Tile { face, ..tile };
                let width = body.radius() * t.size();
                for n in [
                    Tile { x: t.x - 1, ..t },
                    Tile { x: t.x + 1, ..t },
                    Tile { y: t.y - 1, ..t },
                    Tile { y: t.y + 1, ..t },
                    t,
                ] {
                    let grid = scratch.sample(n, width);
                    assert_direct(terrain, body, n, &grid);
                }
                let finer = t.children()[0];
                let grid = scratch.sample(finer, body.radius() * finer.size());
                assert_direct(terrain, body, finer, &grid);
            }
        }

        // Drive the transient cache across its precise bound. The
        // overflow view retains only the new run and is still exact.
        let mut scratch = GridScratch::new(&base, body);
        let mut last = tile;
        for x in 0..=GRID_SCRATCH_LIMIT {
            last = Tile {
                x: x as u32,
                ..tile
            };
            let retained = scratch.payloads.as_ptr();
            let grid = scratch.sample(last, body.radius() * last.size());
            if x == GRID_SCRATCH_LIMIT {
                assert_direct(&base, body, last, &grid);
                assert_eq!(scratch.payloads.as_ptr(), retained);
            }
            assert!(scratch.grids.len() <= GRID_SCRATCH_LIMIT);
            assert_eq!(scratch.grids.len(), scratch.payloads.len());
        }
        assert_eq!(scratch.grids.len(), 1);
        assert!(scratch.grids.contains_key(&last));
        let retained = scratch.payloads.as_ptr();
        let repeated = scratch.sample(last, body.radius() * last.size());
        assert_direct(&base, body, last, &repeated);
        assert_eq!(scratch.payloads.as_ptr(), retained);
        assert_eq!(scratch.payloads.len(), 1);
    }

    #[test]
    fn t08_history_budget_discards_extra_generation() {
        for size in [FLIGHT_HISTORY_LIMIT, FLIGHT_HISTORY_LIMIT + 1] {
            let mut ages: TileCache<_> = (0..size)
                .map(|i| {
                    (
                        Tile {
                            face: 0,
                            level: 13,
                            x: i as u32,
                            y: 0,
                        },
                        10 + (i % 3) as u64,
                    )
                })
                .collect();
            trim_history(&mut ages, 13, |age| *age);
            if size <= FLIGHT_HISTORY_LIMIT {
                assert_eq!(ages.len(), size - size.div_ceil(3));
                assert!(ages.values().all(|&age| age >= 11));
                assert!(ages.values().any(|&age| age == 11));
            } else {
                assert_eq!(ages.len(), size / 3);
                assert!(ages.values().all(|&age| age == 12));
            }
        }
    }

    #[test]
    fn t08_flight_history_survives_one_cut_and_expires() {
        let terrain = Terrain::default();
        let body = Body::Earth;
        let mut mesh = Landscape::default();
        let mut near = view();
        near.axes = [Vec3::X, Vec3::Y, Vec3::Z * -1.];
        let mut eyes = [Vec3::Z * 1e14; BODIES];
        eyes[body as usize] = Vec3::new(19., body.radius() + 20., -80.);
        let mut far = near;
        far.axes = [Vec3::Z, Vec3::Y, Vec3::X * -1.];
        let mut far_eyes = eyes;
        far_eyes[body as usize] = Vec3::X * (body.radius() + 3000.);
        let draw = |mesh: &mut Landscape, positions, view: &View| {
            mesh.begin();
            mesh.draw_system(&terrain, positions, view);
        };
        draw(&mut mesh, eyes, &near);
        let first = mesh.vertices.clone();
        let models = mesh.trees.models.clone();
        let sprites = mesh.trees.sprites.clone();
        let initial: Vec<_> = mesh.cache[body as usize].keys().copied().collect();
        assert!(initial.len() > 1200);
        draw(&mut mesh, far_eyes, &far);
        assert!(mesh.cache[body as usize].len() <= FLIGHT_HISTORY_LIMIT);
        let old = initial
            .iter()
            .filter(|t| mesh.cache[body as usize][t].used < mesh.frame)
            .count();
        assert!(old > 1200);
        draw(&mut mesh, eyes, &near);
        assert_eq!(mesh.vertices, first);
        assert_eq!(mesh.trees.models, models);
        assert_eq!(mesh.trees.sprites, sprites);
        assert!(
            initial
                .iter()
                .all(|t| mesh.cache[body as usize].contains_key(t))
        );

        // Visit disjoint views at the finest supported quality. If the
        // budget is exceeded, only the previous frame survives rebuild.
        far.angle = 0.35_f64.to_radians();
        for axis in [
            Vec3::X,
            Vec3::Y * -1.,
            Vec3::Z,
            Vec3::X * -1.,
            Vec3::Z * -1.,
        ] {
            let right = if axis.x.abs() > 0. { Vec3::Z } else { Vec3::X };
            far.axes = [right, axis.cross(right), axis * -1.];
            far_eyes[body as usize] = axis * (body.radius() + terrain.height(body, axis, 0.) + 20.);
            let prior = mesh.cache[body as usize].len();
            draw(&mut mesh, far_eyes, &far);
            let cache = &mesh.cache[body as usize];
            if prior > FLIGHT_HISTORY_LIMIT {
                assert!(cache.values().all(|p| p.used + 1 >= mesh.frame));
            } else if prior > 1200 {
                assert!(cache.values().all(|p| p.used + 2 >= mesh.frame));
            } else {
                assert!(cache.values().filter(|p| p.used + 2 < mesh.frame).count() <= 1200);
            }
        }
        // Distinct invisible views age the working set out. The original
        // small-cache floor may retain <=1,200 entries, never a new grid.
        far_eyes[body as usize] = Vec3::Z * 1e14;
        for i in 1..=3 {
            far.time = i as f64;
            draw(&mut mesh, far_eyes, &far);
            assert!(mesh.vertices.is_empty());
        }
        assert!(mesh.cache[body as usize].len() <= 1200);
    }

    #[test]
    fn t08_same_snapshot_reuses_both_bodies_until_any_input_changes() {
        let mut mesh = Landscape::default();
        let mut reference = Landscape::default();
        let base = Terrain::default();
        let mut view = view();
        view.axes = [Vec3::X, Vec3::Y, Vec3::Z * -1.];
        let mut eyes = [Vec3::Z * 1e13; BODIES];
        eyes[0] = Vec3::new(19., Body::Earth.radius() + 10., -80.);
        eyes[1] = Vec3::Z * 12e6;
        mesh.begin();
        mesh.draw_system(&base, eyes, &view);
        let storage = (
            mesh.vertices.as_ptr(),
            mesh.trees.models.as_ptr(),
            mesh.trees.sprites.as_ptr(),
        );
        let frame = mesh.frame;
        let grids = mesh.cache[0].len();
        assert!(grids > 1200 && !mesh.trees.sprites.is_empty());
        for i in 0..120 {
            mesh.begin();
            assert!(
                mesh.vertices.is_empty()
                    && mesh.trees.models.is_empty()
                    && mesh.trees.sprites.is_empty()
            );
            if i == 50 {
                continue;
            } // an intervening frame in the assembly bay
            mesh.draw_system(&base, eyes, &view);
            assert_eq!(mesh.frame, frame);
            assert_eq!(mesh.cache[0].len(), grids);
            assert_eq!(
                (
                    mesh.vertices.as_ptr(),
                    mesh.trees.models.as_ptr(),
                    mesh.trees.sprites.as_ptr()
                ),
                storage
            );
        }
        let mut check = |terrain: &Terrain, eyes: [Vec3; BODIES], view: &View| {
            let before = mesh.frame;
            mesh.begin();
            mesh.draw_system(terrain, eyes, view);
            assert_eq!(mesh.frame, before + 1);
            reference.begin();
            reference.draw(terrain, Body::Earth, eyes[0], view);
            reference.draw(terrain, Body::Moon, eyes[1], view);
            assert!(mesh.vertices == reference.vertices);
            assert_eq!(mesh.trees.models, reference.trees.models);
            assert_eq!(mesh.trees.sprites, reference.trees.sprites);
        };
        eyes[0].x += 0.01;
        check(&base, eyes, &view);
        eyes[1].x += 1.;
        check(&base, eyes, &view);
        view.time = 1. / 60.;
        check(&base, eyes, &view);
        view.focal += 3.;
        check(&base, eyes, &view);
        view.angle *= 1.6;
        check(&base, eyes, &view);
        view.size[1] += 1.;
        check(&base, eyes, &view);
        view.axes = view.axes.map(|axis| axis.rotated(Vec3::Y, 0.2));
        check(&base, eyes, &view);
        for depth in [0.3, 0.5] {
            let mut changed = base.clone();
            changed
                .excavate(Body::Earth, eyes[0].normalized(), 16., depth)
                .unwrap();
            check(&changed, eyes, &view);
        }
        check(&base, eyes, &view);
        view.map = true;
        check(&base, eyes, &view);
    }

    #[test]
    fn flight_streams_trees_and_map_keeps_only_canopy_color() {
        let mut mesh = Landscape::default();
        let terrain = Terrain::default();
        let mut view = view();
        view.axes = [Vec3::X, Vec3::Y, Vec3::Z * -1.];
        let eye = Vec3::new(19., Body::Earth.radius() + 10., -80.);
        mesh.begin();
        mesh.draw(&terrain, Body::Earth, eye, &view);
        assert!(!mesh.trees.models.is_empty());
        assert!(!mesh.trees.sprites.is_empty());
        view.map = true;
        mesh.begin();
        mesh.draw(&terrain, Body::Earth, eye, &view);
        assert!(mesh.trees.models.is_empty() && mesh.trees.sprites.is_empty());
        assert!(mesh.vertices.iter().any(|v| v.cover > 0));
    }

    #[test]
    fn distant_moon_needs_only_the_six_root_grids() {
        let terrain = Terrain::default();
        let mut mesh = Landscape::default();
        let mut view = view();
        for map in [true, false] {
            view.map = map;
            mesh.begin();
            mesh.draw(&terrain, Body::Moon, Vec3::Y * 384_400_000., &view);
            assert_eq!(mesh.cache[Body::Moon as usize].len(), 6);
            assert!(mesh.vertices.len() <= 6 * COUNT);
            assert!(covers(&mesh.vertices, [0., 0.]));
        }
    }

    #[test]
    fn overlapping_excavations_can_hide_between_parent_posts() {
        let tile = Tile {
            face: 2,
            level: 16,
            x: 1 << 15,
            y: 1 << 15,
        };
        let body = Body::Moon;
        let up = tile.cube(3. / 8., 3. / 8.).normalized();
        let width = tile.size() * body.radius();
        let mut terrain = Terrain::default();
        let coarse = terrain.sample(body, up, width / 4.).height;
        for _ in 0..100 {
            terrain.excavate(body, up, 6., 1.5).unwrap();
        }
        let floor = terrain.sample(body, up, 0.).height;
        assert_eq!(terrain.sample(body, up, width / 4.).height, coarse);
        let eye = up * (body.radius() + floor + 5.);
        assert!(body.radius() + coarse - eye.len() > 2.2 * width);
        let right = up.cross(Vec3::Z).normalized();
        let mut view = view();
        view.axes = [right, up.cross(right), up * -1.];
        let mut mesh = Landscape::default();
        mesh.begin();
        mesh.draw(&terrain, body, eye, &view);
        assert!(mesh.cache[body as usize].contains_key(&tile));
        assert!(covers(&mesh.vertices, [0., 0.]));
    }

    #[test]
    fn vesta_cliff_keeps_visible_corner_when_center_is_behind_camera() {
        let body = Body::Vesta;
        let terrain = Terrain::default();
        let tile = Tile {
            face: 5,
            level: 14,
            x: 6909,
            y: 4865,
        };
        let width = body.radius() * tile.size();
        let mut scratch = GridScratch::new(&terrain, body);
        let coarse = Patch::generate(body, tile.parent(), width * 2., &mut scratch);
        let corner = coarse.points[tile.offset()].pos;
        let mid = coarse.points[tile.offset() + (ROW + 1) * (N / 4)].pos;
        let eye = Vec3::new(-34331.82444146, -89028.08302622, -219213.18509119);
        let forward = (corner - eye).normalized();
        let right = forward.cross(Vec3::Z).normalized();
        let mut view = view();
        view.axes = [right, right.cross(forward), forward];
        // The camera is above the surface and looking directly at the
        // corner. The old width-only sphere was entirely behind the eye.
        assert!(eye.len() > body.radius() + terrain.height(body, eye.normalized(), 0.));
        assert!((mid - eye).dot(forward) < -1.1 * width);
        assert!((mid - corner).len() <= coarse.quadrants[tile.quadrant()].radius);
        let mut mesh = Landscape::default();
        mesh.begin();
        mesh.draw(&terrain, body, eye, &view);
        assert!(mesh.cache[body as usize].contains_key(&tile));
    }

    #[test]
    fn lod_reuses_tiles_and_culls_distant_or_offscreen_bodies() {
        let mut mesh = Landscape::default();
        let view = view();
        let body = Body::Moon;
        let near = Vec3::Y * (body.radius() + 1200.);
        mesh.begin();
        mesh.draw(&Terrain::default(), body, near, &view);
        let cached = mesh.cache[1].len();
        let count = mesh.vertices.len();
        assert!(count > COUNT && count.is_multiple_of(COUNT));
        assert!(mesh.vertices.iter().all(|v| v.view[2] > 0. && v.biome < 0));
        mesh.begin();
        mesh.draw(&Terrain::default(), body, near, &view);
        assert_eq!(mesh.cache[1].len(), cached);
        assert_eq!(mesh.vertices.len(), count);
        mesh.begin();
        mesh.draw(&Terrain::default(), body, Vec3::Y * 15_000_000., &view);
        let far = mesh.vertices.len();
        assert!(far > 0);
        // Only impact basins dip this far below the reference radius.
        let deepest = mesh
            .vertices
            .iter()
            .map(|v| {
                let [x, y, z] = v.view.map(f64::from);
                Vec3::new(x, y, 15_000_000. - z).len() - body.radius()
            })
            .fold(f64::INFINITY, f64::min);
        assert!(deepest < -700., "missing distant craters ({deepest} m)");
        mesh.begin();
        mesh.draw(
            &Terrain::default(),
            body,
            Vec3::Y * (body.radius() + 400_000.),
            &view,
        );
        assert!(
            mesh.vertices.len() > far,
            "lunar disc gains detail on approach"
        );
        mesh.begin();
        mesh.draw(&Terrain::default(), body, Vec3::X * 15_000_000., &view);
        mesh.draw(&Terrain::default(), body, Vec3::Y * 1e12, &view);
        assert!(mesh.vertices.is_empty());
    }

    // Across the launch valley, compare the actual skyline of the morphed
    // triangles with the full height field as the camera backs away.
    #[test]
    fn vale_skyline_during_pullback() {
        let terrain = Terrain::default();
        let mut mesh = Landscape::default();
        let mut view = view();
        view.axes = [Vec3::X, Vec3::Y, Vec3::Z * -1.];
        let r = Body::Earth.radius();
        for back in [1000., 6000., 12000., 24000., 40000., 80000.] {
            let eye = Vec3::new(0., r + back * 0.16, back);
            mesh.begin();
            mesh.draw(&terrain, Body::Earth, eye, &view);
            let mut error = 0.;
            for i in -8..=8 {
                let slope = i as f64 / 16.;
                let mut top = f64::NEG_INFINITY;
                for tile in mesh.vertices.chunks_exact(COUNT) {
                    // The maximum of a triangle cut by a vertical plane is on an edge.
                    let mut edge = |a: usize, b: usize| {
                        let [x, y, z] = tile[a].view.map(f64::from);
                        let [u, v, w] = tile[b].view.map(f64::from);
                        let (left, right) = (x - slope * z, u - slope * w);
                        if left * right <= 0. && left != right && z.min(w) > 0. {
                            let t = left / (left - right);
                            top = top.max((y + t * (v - y)) / (z + t * (w - z)));
                        }
                    };
                    for cell in 0..N * N {
                        let k = cell + cell / N;
                        edge(k, k + 1);
                        edge(k, k + ROW);
                        edge(k, k + ROW + 1);
                        edge(k + 1, k + ROW + 1);
                        edge(k + ROW, k + ROW + 1);
                    }
                }
                // Solve for radial height at fixed horizontal coordinates
                // every 50 m along this bearing, independently of the mesh.
                // Include the geometric horizon plus distant peaks. At the
                // largest pullback the Earth limb is over 400 km away.
                let limit = ((eye.dot(eye) - r * r).sqrt() + 210_000.) / 50.;
                let reference = (1..=limit.ceil() as usize)
                    .map(|j| {
                        let d = j as f64 * 50.;
                        let (x, z) = (slope * d, back - d);
                        let mut radius = r;
                        for _ in 0..2 {
                            let y = (radius * radius - x * x - z * z).sqrt();
                            let up = Vec3::new(x, y, z) * radius.recip();
                            radius = r + terrain.height(Body::Earth, up, 0.);
                        }
                        ((radius * radius - x * x - z * z).sqrt() - eye.y) / d
                    })
                    .fold(f64::NEG_INFINITY, f64::max);
                error += ((top - reference) * view.focal).powi(2);
            }
            let rms = (error / 17.).sqrt();
            eprintln!(
                "{back} m, {} patches, {rms:.3} px",
                mesh.vertices.len() / COUNT
            );
            assert!(rms < 1.25, "skyline error at {back} m was {rms} pixels");
        }
    }

    #[test]
    fn finer_angles_resolve_both_bodies_earlier() {
        for body in [Body::Earth, Body::Moon] {
            let mut mesh = Landscape::default();
            let mut view = view();
            let mut previous = 0;
            for degrees in [1.2_f64, 0.8, 0.5, 0.35] {
                view.angle = degrees.to_radians();
                mesh.begin();
                mesh.draw(
                    &Terrain::default(),
                    body,
                    Vec3::Y * (2.2 * body.radius()),
                    &view,
                );
                let count = mesh.vertices.len();
                assert!(
                    count > previous,
                    "{body:?} at {degrees}° ({count} vs {previous})"
                );
                previous = count;
            }
        }
    }

    #[test]
    fn scattered_damage_preserves_all_post_lods_with_fewer_candidates() {
        let size = 8. / Body::Earth.radius();
        let pad = size * std::f64::consts::FRAC_1_SQRT_2 + 32. * f64::EPSILON;
        let point = |x, z| Vec3::new(x * size, 1., z * size).normalized();
        let mut damage = DamageDetail {
            minimum: 3. * size,
            ..Default::default()
        };
        for x in -8..=8 {
            for z in -8..=8 {
                damage.regions.push(Region {
                    center: point(f64::from(x), f64::from(z)),
                    extent: size * 0.2,
                    resolution: size * if x == z { 0.5 } else { 1. },
                    scale: if z < 0 { 0.75 } else { 0.25 },
                });
            }
        }
        // Move across a cluster, its edge, then beyond the last mark.
        for x in [0., 7.9, 21.] {
            let center = point(x, 0.);
            let upper = damage.lod(center, 5. * size, -pad);
            let lower = damage.lod(center, 2. * size, pad);
            damage.prepare_leaf(center, pad, upper);
            assert!(damage.nearby.len() < damage.regions.len() / 4);
            assert_eq!(damage.nearby.is_empty(), x == 21.);
            for i in 0..=N {
                for j in 0..=N {
                    let p = point(x + i as f64 / N as f64 - 0.5, j as f64 / N as f64 - 0.5);
                    for base in [2., 3.5, 5.] {
                        let expected = damage.lod(p, base * size, 0.);
                        assert!((lower..=upper).contains(&expected));
                        assert_eq!(
                            damage.post_lod(p, base * size).to_bits(),
                            expected.to_bits()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn repeated_damage_shares_one_detail_request_per_body_and_scale() {
        let hit = (Body::Earth, Vec3::Y * Body::Earth.radius(), 3., 2.);
        let marks = damage_footprints(std::iter::repeat_n(hit, 4096).chain([
            (Body::Earth, hit.1 + Vec3::X * 3., 4.5, 3.),
            (Body::Earth, hit.1, 0.75, 0.5),
            (Body::Moon, Vec3::Y * Body::Moon.radius(), 3., 2.),
        ]));
        let earth = &marks[Body::Earth as usize];
        assert_eq!(earth.len(), 2);
        assert_eq!(
            (earth[0].extent, earth[0].narrow, earth[0].wide),
            (7.5, 2., 3.)
        );
        assert_eq!(marks[Body::Moon as usize].len(), 1);
    }

    #[test]
    fn split_ridge_map_and_overflight_join_at_the_edited_corner() {
        let body = Body::Earth;
        // Dyadic coordinates on the +Y cube face, on the northeast
        // shoulder. Four tiles meet at this post in both views.
        let up = Vec3::new(7. / 8192., 1., 6. / 8192.).normalized();
        let east = up.clockwise().normalized();
        let mut cut = Terrain::default();
        cut.excavate(body, up, 24., 3.).unwrap();
        let mut mesh = Landscape::default();
        for map in [false, true] {
            let mut view = view();
            view.map = map;
            view.axes = [east, up.cross(east), up * -1.];
            for terrain in [&Terrain::default(), &cut] {
                let h = terrain.height(body, up, 0.);
                for offset in [-0.01, 0.01] {
                    let eye = up * (body.radius() + h + 80.) + east * offset;
                    mesh.begin();
                    mesh.draw(terrain, body, eye, &view);
                    let mut copies = 0;
                    for post in &mesh.vertices {
                        let [x, y, z] = post.view.map(f64::from);
                        if (x + offset).abs() < 1e-4 && y.abs() < 1e-4 {
                            assert!((z - 80.).abs() < 1e-4);
                            copies += 1;
                        }
                    }
                    assert_eq!(copies, 4);
                    for dx in [-0.002, 0., 0.002] {
                        assert!(covers(&mesh.vertices, [dx, 0.]));
                        assert!(covers(&mesh.vertices, [0., dx]));
                    }
                }
            }
        }
    }

    #[test]
    fn distant_craters_and_troughs_keep_local_detail_in_flight_and_map() {
        use astral_explorers::{craft::Craft, flight::Flight};
        let body = Body::Earth;
        let clean = Terrain::default();
        let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
        let mut dry = craft.config(1).unwrap();
        dry.fuel = 0;
        dry.oxidizer = 0;
        craft.set_config(1, dry).unwrap();
        for (slide, descent) in [(0., 160.), (18., 1.)] {
            let mut f = Flight::try_new(&craft).unwrap();
            f.launch();
            f.set_autopilot(false);
            f.set_throttle(0.);
            f.pos = Vec3::new(90., body.radius(), -120.).normalized() * (f.pos.len() + 0.001);
            f.vel = body.surface_velocity(f.pos) + Vec3::new(slide, -descent, 0.);
            f.step(0.01);
            let edits = f.terrain();
            let (_, center, _, width) = edits.damage_regions().next().unwrap();
            let floor = edits.sample(body, center.normalized(), 0.);
            assert!(floor.height < 0. && floor.material > 0.);
            assert_eq!(floor.floor(body), floor.height);
            // The default mesh would have a target spacing three times
            // the radius, beyond the two-radius cutoff of the sampler.
            let mut view = view();
            let distance = 3. * width / view.angle.tan();
            let eye = center.normalized() * (body.radius() + distance);
            let mut mesh = Landscape::default();
            for map in [false, true] {
                view.map = map;
                mesh.begin();
                mesh.draw(&clean, body, eye, &view);
                let count = mesh.vertices.len();
                mesh.begin();
                mesh.draw(edits, body, eye, &view);
                let peak = mesh.vertices.iter().map(|v| v.cover as u8).max().unwrap();
                eprintln!(
                    "slide {slide} map {map} width {width} range {distance} scar {peak} vertices {count} -> {}",
                    mesh.vertices.len()
                );
                assert!(peak > 25);
                assert!(
                    mesh.vertices
                        .iter()
                        .filter(|v| v.cover as u8 > 25)
                        .all(|v| v.material > 0.)
                );
                assert!(mesh.vertices.len() < count * 3);
                check_shared_edges(&mesh, [0.5, 0.3]);
                mesh.begin();
                let far = center.normalized() * (body.radius() + distance * 5.);
                mesh.draw(edits, body, far, &view);
                assert!(mesh.vertices.iter().all(|v| v.cover as u8 == 0));
                mesh.begin();
                mesh.draw(&clean, body, eye, &view);
                assert_eq!(mesh.vertices.len(), count);
                assert!(mesh.vertices.iter().all(|v| v.cover as u8 == 0));
            }
        }
    }

    #[test]
    fn t07_cut_across_faces_matches_a_cold_view_and_reverts() {
        let base = Terrain::default();
        let body = Body::Moon;
        let up = (Vec3::X + Vec3::Y).normalized();
        let mut edited = base.clone();
        edited.excavate(body, up, 16., 0.5).unwrap();
        let restored = Terrain::decode(&edited.encode()).unwrap();
        let right = up.cross(Vec3::Z).normalized();
        let mut view = view();
        view.axes = [right, right.cross(up), up * -1.];
        let eye = up * (body.radius() + base.height(body, up, 0.) + 5.);
        let mut mesh = Landscape::default();
        mesh.begin();
        mesh.draw(&base, body, eye, &view);
        let before = mesh.vertices.clone();
        let count = mesh.cache[1].len();
        mesh.begin();
        mesh.sync(&edited);
        let retained = mesh.cache[1].len();
        assert!(retained > 0 && retained < count);
        mesh.draw(&edited, body, eye, &view);
        let mut cold = Landscape::default();
        cold.begin();
        cold.draw(&restored, body, eye, &view);
        assert!(mesh.vertices == cold.vertices && mesh.vertices != before);

        let mut seam = HashMap::new();
        let mut worst = 0_f64;
        for v in &mesh.vertices {
            let [x, y, z] = v.view.map(f64::from);
            if z <= 0. || x * x + y * y > 16. {
                continue;
            }
            let point = eye + view.axes[0] * x + view.axes[1] * y + view.axes[2] * z;
            let reference = base.height(body, point.normalized(), 0.) - 0.5;
            worst = worst.max((point.len() - body.radius() - reference).abs());
            if x == 0. {
                *seam
                    .entry([v.view[1].to_bits(), v.view[2].to_bits()])
                    .or_insert(0) += 1;
            }
        }
        eprintln!(
            "cut discarded {} of {count} tiles, {} shared vertices, peak height error {worst:.3e} m",
            count - retained,
            seam.len()
        );
        // Both adjacent faces emitted the exact same coordinates.
        assert!(seam.len() > 4 && seam.values().all(|&copies| copies >= 2));
        assert!(worst < 0.01);
        mesh.begin();
        mesh.draw(&base, body, eye, &view);
        assert!(mesh.vertices == before);
    }

    #[test]
    fn lunar_approach_resolves_survey_edges_and_contact_height() {
        let mut mesh = Landscape::default();
        let body = Body::Moon;
        let terrain = Terrain::default();
        // Aim through both taper bands and at the touchdown points
        // recorded on the coarse field and on Kaguya, respectively.
        for (east, north, clearance) in [
            (-97.56, 0., 4300.),
            (-98., 0., 1450.),
            (-98.21458938, -0.003775325, 5.),
            (-98.21065171, 0.00843124, 5.),
        ] {
            let (x, y) = f64::to_radians(east).sin_cos();
            let (z, r) = f64::to_radians(north).sin_cos();
            let up = Vec3::new(x * r, y * r, -z);
            let right = up.cross(Vec3::Z).normalized();
            let mut view = view();
            view.axes = [right, up.cross(right), up * -1.];
            let contact = terrain.height(body, up, 0.);
            mesh.begin();
            mesh.draw(
                &terrain,
                body,
                up * (body.radius() + contact + clearance),
                &view,
            );
            for ray in [[0., 0.], [-0.55, 0.33], [0.55, -0.33]] {
                assert!(covers(&mesh.vertices, ray), "{east}° at {clearance} m");
            }
            if clearance > 10. {
                check_shared_edges(&mesh, [0.5, 0.3]);
            } else {
                // An actual triangle under the lander should follow the
                // finest contact query, including its sub-grid noise.
                let mut hits = 0;
                for tile in mesh.vertices.chunks_exact(COUNT) {
                    for cell in 0..N * N {
                        let i = cell + cell / N;
                        for k in [i + 1, i + ROW] {
                            let [a, b, c] = [i, k, i + ROW + 1].map(|j| tile[j].view);
                            let cross = |p: [f32; 3], q: [f32; 3]| p[0] * q[1] - p[1] * q[0];
                            let (u, v, w) = (cross(b, c), cross(c, a), cross(a, b));
                            let sum = u + v + w;
                            if sum != 0. && u * sum >= 0. && v * sum >= 0. && w * sum >= 0. {
                                let depth = (u * a[2] + v * b[2] + w * c[2]) / sum;
                                assert!((depth - clearance as f32).abs() < 0.05, "{depth}");
                                hits += 1;
                            }
                        }
                    }
                }
                assert!(hits > 0);
            }
        }
    }

    #[test]
    fn mixed_lod_and_cube_edges_are_watertight() {
        let mut mesh = Landscape::default();
        // Aim at a corner where three cube faces meet, across several levels.
        let up = Vec3::new(1., 1., 1.).normalized();
        let right = up.cross(Vec3::Z).normalized();
        let mut view = view();
        view.axes = [right, right.cross(up), up * -1.];
        view.size = [2800., 1500.];
        mesh.begin();
        mesh.draw(
            &Terrain::default(),
            Body::Moon,
            up * (Body::Moon.radius() + 5000.),
            &view,
        );
        check_shared_edges(&mesh, [1., 0.55]);
    }

    fn check_shared_edges(mesh: &Landscape, interior: [f32; 2]) {
        let mut edges = HashMap::new();
        for tile in mesh.vertices.chunks_exact(COUNT) {
            let mut edge = |i: usize, j: usize| {
                let mut pair = [
                    tile[i].view.map(f32::to_bits),
                    tile[j].view.map(f32::to_bits),
                ];
                pair.sort();
                if pair[0] != pair[1] {
                    *edges.entry(pair).or_insert(0) += 1;
                }
            };
            for i in 0..N {
                edge(i, i + 1);
                edge(N * ROW + i, N * ROW + i + 1);
                edge(i * ROW, (i + 1) * ROW);
                edge(i * ROW + N, (i + 1) * ROW + N);
            }
        }
        let mut shared = 0;
        for (ends, uses) in edges {
            let [x, y, z] = ends[0].map(f32::from_bits);
            if x.abs() < interior[0] * z && y.abs() < interior[1] * z {
                assert_eq!(uses, 2, "unmatched edge at {x}, {y}, {z}");
                shared += 1;
            }
        }
        assert!(shared > 100);
    }

    #[test]
    #[ignore = "release-mode terrain timing"]
    fn terrain_cost() {
        use std::time::Instant;
        for body in [Body::Earth, Body::Moon] {
            for height in [20., 5000., 90000., 700000., 12000000.] {
                let mut mesh = Landscape::default();
                let mut view = view();
                let eye = Vec3::Y
                    * (body.radius()
                        + astral_explorers::terrain::height(body, Vec3::Y, 0.)
                        + height);
                let start = Instant::now();
                mesh.begin();
                mesh.draw(&Terrain::default(), body, eye, &view);
                let cold = start.elapsed();
                let start = Instant::now();
                for i in 1..=120 {
                    mesh.begin();
                    view.time = i as f64 / 60.;
                    mesh.draw(&Terrain::default(), body, eye, &view);
                    std::hint::black_box(&mesh.vertices);
                }
                eprintln!(
                    "{body:?} {height:>8} m: cold {cold:?} moving mean {:?}, {} vertices, {} cached",
                    start.elapsed() / 120,
                    mesh.vertices.len(),
                    mesh.cache.iter().map(|c| c.len()).sum::<usize>()
                );
            }
        }
    }
}

#[cfg(test)]
#[path = "landscape/surface_tests.rs"]
mod surface_tests;
