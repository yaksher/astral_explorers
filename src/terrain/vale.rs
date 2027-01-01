//! Earth uses the same terrain field for rendering and contact. A normal
//! needs four nearby values. Evaluate them band by band so they share
//! the eight lattice corners, including when the hull turns very quickly.
use super::{APRON, Body, HILLS, Levels, Surface, Vec3, atlas, climate, hash, noise, smooth};
use std::cell::{Cell, RefCell};

// Keep the original playable equatorial spaceport and its local coast.
// The surveyed seabed takes over beyond the island, including in physics.
pub(super) const ISLAND: f64 = 35000.;
pub(super) const OFFSHORE: f64 = 80000.;

// Split Ridge, 5 km east and 5 km south of the launch deck. Local axes
// run southeast up the fork, then northeast towards the left shoulder.
// The smaller toes lean into the valley. The middle spur divides the
// approach into two gullies with a higher pass on the southwest side.
const CENTER: Vec3 = Vec3::new(5000., Body::Earth.radius(), 5000.);
const EXTENT: f64 = 2450.;

struct Spur {
    center: [f64; 2],
    radii: [f64; 2],
    sin: f64,
    rise: f64,
}

const SPURS: [Spur; 6] = [
    // Broad saddle, then the left crest and toe, the right pair and
    // the central rib. Uplift only, so even a filtered valley stays dry.
    Spur {
        center: [80., 60.],
        radii: [1160., 2040.],
        sin: 0.,
        rise: 128.,
    },
    Spur {
        center: [160., 970.],
        radii: [1250., 700.],
        sin: -0.12,
        rise: 370.,
    },
    Spur {
        center: [-780., 790.],
        radii: [1240., 390.],
        sin: 0.36,
        rise: 158.,
    },
    Spur {
        center: [-30., -965.],
        radii: [1450., 750.],
        sin: -0.11,
        rise: 310.,
    },
    Spur {
        center: [-930., -660.],
        radii: [980., 380.],
        sin: -0.39,
        rise: 140.,
    },
    Spur {
        center: [-230., 70.],
        radii: [1160., 345.],
        sin: 0.17,
        rise: 170.,
    },
];

pub(super) fn near_split_ridge(p: Vec3, reach: f64) -> bool {
    let d = p - CENTER;
    d.dot(d) <= (EXTENT + reach).powi(2)
}

fn split_ridge(p: Vec3, spacing: f64) -> f64 {
    use std::f64::consts::FRAC_1_SQRT_2;
    let d = p - CENTER;
    let along = (d.x + d.z) * FRAC_1_SQRT_2;
    let left = (d.x - d.z) * FRAC_1_SQRT_2;
    let mut height = 0.;
    for Spur {
        center,
        radii: [a, b],
        sin,
        rise,
    } in SPURS
    {
        let x = along - center[0];
        let y = left - center[1];
        let cos = (1. - sin * sin).sqrt();
        let u = (cos * x + sin * y) / a;
        let v = (cos * y - sin * x) / b;
        let r2 = u * u + v * v;
        if r2 < 1. {
            // Cubic in squared radius, with two zero derivatives at
            // the edge. Fade each rib before it aliases on coarse grids.
            let width = a.min(b);
            let weight = 1. - smooth(0.2 * width, width, spacing);
            height += rise * weight * (1. - r2).powi(3);
        }
    }
    height
}

const FIRST_HILL: usize = 3;
const RIDGE: usize = FIRST_HILL + HILLS.len();
const PLATEAU: usize = RIDGE + 1;
const BANDS: usize = PLATEAU + 1;

const fn band(i: usize) -> (f64, u32) {
    match i {
        0 => (Body::Earth.radius() * (215. / 600.), 42),
        1 => (Body::Earth.radius() * (87. / 600.), 38),
        2 => (Body::Earth.radius() * (35. / 600.), 91),
        RIDGE => (39000., 16),
        PLATEAU => (3400., 257),
        _ => {
            let (scale, _, seed) = HILLS[i - FIRST_HILL];
            (scale, seed)
        }
    }
}
fn value(p: Vec3, i: usize) -> f64 {
    let (scale, seed) = band(i);
    noise(p, scale, seed)
}
fn coast(a: f64, b: f64, c: f64) -> f64 {
    a + 0.48 * b + 0.24 * c - 0.14
}
fn field<const N: usize>(
    p: [Vec3; N],
    spacing: f64,
    mut read: impl FnMut(usize) -> [f64; N],
) -> [Levels; N] {
    let site = p.map(|p| (p - Vec3::Y * Body::Earth.radius()).len());
    let blend = site.map(|r| smooth(ISLAND, OFFSHORE, r));
    let mut bed = [0.; N];
    if blend.iter().any(|&t| t > 0.) {
        let radius = Body::Earth.radius();
        bed = p.map(|q| atlas::sample(Body::Earth, q * radius.recip(), spacing).metres);
        // Suppress weathering in low coastal terrain and on the ocean
        // floor. A smooth scale avoids adding corners to the normal stencil.
        let strength = bed.map(|h| 0.065 + 0.75 * smooth(0., 1400., h));
        for (index, (scale, amp, _)) in HILLS.into_iter().enumerate() {
            if spacing >= scale {
                break;
            }
            let n = read(FIRST_HILL + index);
            let weight = 1. - smooth(0.33 * scale, scale, spacing);
            for i in 0..N {
                bed[i] += strength[i] * weight * amp * n[i];
            }
        }
        if blend.iter().all(|&t| t >= 1.) {
            return bed.map(|h| levels_from_bed(super::shore(h)));
        }
    }
    let (a, b, c) = (read(0), read(1), read(2));
    // Keep the spaceport on a coastal plain with a level concrete apron.
    let mut coast: [f64; N] =
        std::array::from_fn(|i| coast(a[i], b[i], c[i]).max(0.42 - site[i] / 68000.));
    let mut hills = [0.; N];
    for (index, (scale, amp, _)) in HILLS.into_iter().enumerate() {
        if spacing >= scale {
            break;
        }
        let n = read(FIRST_HILL + index);
        let weight = 1. - smooth(0.33 * scale, scale, spacing);
        for i in 0..N {
            coast[i] += weight * n[i] * (scale / 120000.);
            hills[i] += weight * amp * (0.44 - n[i].abs());
        }
    }
    let ridges = read(RIDGE);
    let apron = read(PLATEAU);
    std::array::from_fn(|i| {
        if blend[i] >= 1. {
            return levels_from_bed(super::shore(bed[i]));
        }
        let r = 1. - ridges[i].abs();
        let relief = (440. + hills[i] * 2.1 + 1470. * r.powi(4)).max(55.);
        // Blend out into the hills. A low valley can reach the apron.
        let plateau = smooth(APRON, 10200. - 3900. * apron[i], site[i]);
        let island = if coast[i] < 0. {
            coast[i] * 1600.
        } else {
            smooth(0., 0.68, coast[i]) * relief * plateau
        };
        if near_split_ridge(p[i], 0.) {
            // The entire footprint precedes the beach and atlas blends.
            return levels_from_bed(island + split_ridge(p[i], spacing));
        }
        let h = island + blend[i] * (bed[i] - island);
        // Ease the beach without changing the port or the inland valleys.
        let beach = smooth(ISLAND - 5000., ISLAND, site[i]);
        levels_from_bed(h + beach * (super::shore(h) - h))
    })
}

fn levels_from_bed(h: f64) -> Levels {
    let floor = Body::Earth.limit_height(h);
    Levels {
        height: floor.max(0.),
        floor,
    }
}

pub(super) fn sample(p: Vec3, spacing: f64) -> Surface {
    let [Levels { height, floor }] = field([p], spacing, |i| [value(p, i)]);
    Surface {
        height,
        material: if floor < 0. { floor } else { height + 32. },
        biome: climate(p),
        scar: 0.,
    }
}

// The visual grid walks locally through the reference sphere. Each octave
// repeats the same integer lattice corners for many adjacent samples.
// Keep one cell per band in a draw-local cache. The complete integer
// origin is checked before reusing its eight deterministic hash values.
// None of this cache is retained by Terrain or used by contact queries.
// Height, climate and fine tree cover use fixed reciprocal wavelengths.
// Avoid a runtime divide/dispatch for each filtered sample of an octave.
const MESH_BANDS: usize = BANDS + 4;
const fn mesh_band(i: usize) -> (f64, u32) {
    match i {
        BANDS => (Body::Earth.radius() * (24. / 600.), 87),
        n if n == BANDS + 1 => (Body::Earth.radius() * (74. / 600.), 59),
        n if n == BANDS + 2 => (84., 21),
        n if n == BANDS + 3 => (31., 137),
        _ => band(i),
    }
}
const MESH_WAVELENGTHS: [(f64, u32); MESH_BANDS] = {
    let mut values = [(0., 0); MESH_BANDS];
    let mut i = 0;
    while i < MESH_BANDS {
        let (scale, seed) = mesh_band(i);
        values[i] = (1. / scale, seed);
        i += 1;
    }
    values
};
#[derive(Default)]
pub(super) struct MeshNoise {
    cells: [Option<MeshCell>; MESH_BANDS],
}

#[derive(Clone, Copy)]
struct MeshCell {
    origin: Vec3,
    rows: [[f64; 2]; 4],
}

impl MeshCell {
    fn contains(&self, q: Vec3) -> bool {
        q.x >= self.origin.x
            && q.x < self.origin.x + 1.
            && q.y >= self.origin.y
            && q.y < self.origin.y + 1.
            && q.z >= self.origin.z
            && q.z < self.origin.z + 1.
    }

    fn new(q: Vec3, seed: u32) -> Self {
        let [x, y, z] = [q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32];
        let row = |y, z| {
            let a = hash(x, y, z, seed) as f64;
            [a, hash(x + 1, y, z, seed) as f64 - a]
        };
        Self {
            origin: Vec3::new(x as f64, y as f64, z as f64),
            rows: [row(y, z), row(y + 1, z), row(y, z + 1), row(y + 1, z + 1)],
        }
    }

    fn at(&self, q: Vec3) -> f64 {
        // Same expressions and order as terrain::noise, including the
        // two linear interpolations and normalization of the hash value.
        let d = q - self.origin;
        let (u, v, w) = (
            smooth(0., 1., d.x),
            smooth(0., 1., d.y),
            smooth(0., 1., d.z),
        );
        let [[a, e], [b, f], [c, g], [j, h]] = self.rows;
        let low = (a + e * u) * (1. - v) + (b + f * u) * v;
        let high = (c + g * u) * (1. - v) + (j + h * u) * v;
        (low * (1. - w) + high * w) * (2. / u32::MAX as f64) - 1.
    }
}

impl MeshNoise {
    fn read(&mut self, p: Vec3, i: usize) -> f64 {
        let (inverse, seed) = MESH_WAVELENGTHS[i];
        let q = p * inverse;
        let cell = &mut self.cells[i];
        if !cell.as_ref().is_some_and(|cell| cell.contains(q)) {
            *cell = Some(MeshCell::new(q, seed));
        }
        cell.as_ref().unwrap().at(q)
    }

    pub(super) fn grove(&mut self, p: Vec3) -> f64 {
        smooth(
            -0.05,
            0.52,
            self.read(p, BANDS + 2) + 0.52 * self.read(p, BANDS + 3),
        )
    }

    pub(super) fn sample(&mut self, p: Vec3, spacing: f64) -> Surface {
        let [Levels { height, floor }] = field([p], spacing, |i| [self.read(p, i)]);
        let local = self.read(p, BANDS);
        let rain = self.read(p, BANDS + 1);
        Surface {
            height,
            material: if floor < 0. { floor } else { height + 32. },
            biome: super::climate_bands(p, local, rain),
            scar: 0.,
        }
    }
}

#[derive(Default, Clone, Copy)]
struct Cube {
    inverse: f64,
    origin: Vec3,
    // Value and signed difference on each edge parallel to X.
    rows: [[f64; 2]; 4],
}
impl Cube {
    #[inline(always)]
    fn at(&self, p: Vec3) -> f64 {
        let d = p * self.inverse - self.origin;
        let u = smooth(0., 1., d.x);
        let v = smooth(0., 1., d.y);
        let w = smooth(0., 1., d.z);
        let [[a, e], [b, f], [c, g], [j, h]] = self.rows;
        let low = (a + e * u) * (1. - v) + (b + f * u) * v;
        let high = (c + g * u) * (1. - v) + (j + h * u) * v;
        (low * (1. - w) + high * w) * (2. / u32::MAX as f64) - 1.
    }
}

#[derive(Default)]
struct Region {
    low: Vec3,
    high: Vec3,
    cubes: [Cube; BANDS],
}
impl Region {
    fn holds(&self, v: Vec3) -> bool {
        v.x > self.low.x
            && v.y > self.low.y
            && v.z > self.low.z
            && v.x < self.high.x
            && v.y < self.high.y
            && v.z < self.high.z
    }

    // Intersect the lattice cells of all bands. Leave one micrometre
    // on either side of each face for rounding in the multiply by the
    // reciprocal wavelength. On Earth the coordinates are at most
    // 6,372 km, so even 16 machine epsilons amount to less than 23 nm.
    fn update(&mut self, p: Vec3) {
        let radius = Body::Earth.radius() + 1.;
        self.high = Vec3::new(radius, radius, radius);
        self.low = self.high * -1.;
        for (i, cube) in self.cubes.iter_mut().enumerate() {
            let (scale, seed) = band(i);
            let inverse = scale.recip();
            let q = p * inverse;
            let [x, y, z] = [q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32];
            let origin = Vec3::new(x as f64, y as f64, z as f64);
            let row = |y, z| {
                let a = hash(x, y, z, seed) as f64;
                [a, hash(x + 1, y, z, seed) as f64 - a]
            };
            *cube = Cube {
                origin,
                inverse,
                rows: [row(y, z), row(y + 1, z), row(y, z + 1), row(y + 1, z + 1)],
            };
            let base = origin * scale;
            let inset = 1e-6;
            self.low.x = self.low.x.max(base.x + inset);
            self.low.y = self.low.y.max(base.y + inset);
            self.low.z = self.low.z.max(base.z + inset);
            self.high.x = self.high.x.min(base.x + scale - inset);
            self.high.y = self.high.y.min(base.y + scale - inset);
            self.high.z = self.high.z.min(base.z + scale - inset);
        }
    }
}

// A normal stencil can straddle a cell face. Keep both sides hot
// for nearby debris, even when their positions have the same hash.
// Only unedited, unfiltered Earth physics enters these tables.
#[derive(Default)]
struct Regions {
    cells: [Region; 4],
    last: usize,
    next: usize,
}

impl Regions {
    fn region(&mut self, at: Vec3) -> &Region {
        if !self.cells[self.last].holds(at) {
            self.last = self
                .cells
                .iter()
                .position(|r| r.holds(at))
                .unwrap_or_else(|| {
                    let i = self.next;
                    self.next = (i + 1) % self.cells.len();
                    self.cells[i].update(at);
                    i
                });
        }
        &self.cells[self.last]
    }
}

thread_local! {static REGIONS:RefCell<Regions>=RefCell::new(Default::default());}

// The ground sweep also needs the unblended bands to bound corners
// of the absolute-value hills. Reuse the identical lattice samples.
pub(super) fn relief(p: Vec3) -> (f64, [f64; HILLS.len()], f64) {
    REGIONS.with_borrow_mut(|regions| {
        let region = regions.region(p);
        let read = |i: usize| region.cubes[i].at(p);
        (
            coast(read(0), read(1), read(2)),
            std::array::from_fn(|i| read(FIRST_HILL + i)),
            read(RIDGE),
        )
    })
}

fn local<const N: usize>(p: [Vec3; N]) -> [Levels; N] {
    REGIONS.with_borrow_mut(|regions| {
        let region = regions.region(p[0]);
        if p[1..].iter().all(|&v| region.holds(v)) {
            return field(p, 0., |i| p.map(|v| region.cubes[i].at(v)));
        }
        p.map(|v| {
            let region = regions.region(v);
            field([v], 0., |i| [region.cubes[i].at(v)])[0]
        })
    })
}

// Trial and replay endpoints often repeat. Check the exact inputs
// before returning an elevation or a terrain normal from another step.
fn slot(p: Vec3, t: f64) -> usize {
    let bits = p.x.to_bits() ^ p.z.to_bits().rotate_left(19) ^ t.to_bits().rotate_left(8);
    (bits.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 57) as usize
}

pub(super) fn levels(fixed: Vec3) -> Levels {
    type Entry = Option<(Vec3, Levels)>;
    thread_local! {static LEVELS:[Cell<Entry>;128]=const{[const{Cell::new(None)};128]};}
    LEVELS.with(|all| {
        let entry = &all[slot(fixed, fixed.y)];
        if let Some((u, s)) = entry.get()
            && u == fixed
        {
            return s;
        }
        let s = local([fixed * Body::Earth.radius()])[0];
        entry.set(Some((fixed, s)));
        s
    })
}

pub(super) fn normal(up: Vec3, ground: Vec3, time: f64, east: Vec3, north: Vec3) -> Vec3 {
    #[derive(Clone, Copy)]
    struct Saved {
        time: f64,
        up: Vec3,
        ground: Vec3,
        normal: Vec3,
    }
    thread_local! {static NORMALS:[Cell<Option<Saved>>;64]=const{[const{Cell::new(None)};64]};}
    NORMALS.with(|entries| {
        let entry = &entries[slot(ground, time) >> 1];
        if let Some(s) = entry.get()
            && s.up == up
            && s.ground == ground
            && s.time == time
        {
            return s.normal;
        }
        let sites = [ground + east, ground - east, ground + north, ground - north];
        let body = Body::Earth;
        let p = sites.map(|r| body.rotation().carry(r.normalized(), -time) * body.radius());
        let [a, b, c, d] = local(p).map(|q| q.floor);
        let normal = (up - east * ((a - b) * 0.5) - north * ((c - d) * 0.5)).normalized();
        entry.set(Some(Saved {
            up,
            ground,
            time,
            normal,
        }));
        normal
    })
}

#[test]
fn mesh_noise_exact_at_lattice_faces_and_after_cell_replacement() {
    let mut mesh = MeshNoise::default();
    for (i, &(inverse, _)) in MESH_WAVELENGTHS.iter().enumerate() {
        let (scale, seed) = mesh_band(i);
        assert_eq!(inverse.to_bits(), scale.recip().to_bits());
        for cell in -5..=5 {
            let x = f64::from(cell) * scale;
            for q in [
                x.next_down(),
                x,
                x.next_up(),
                x + 0.1 * scale,
                x - 0.1 * scale,
                x,
            ] {
                let p = Vec3::new(q, -q * 0.7, q * 0.3);
                assert_eq!(mesh.read(p, i).to_bits(), noise(p, scale, seed).to_bits());
            }
        }
    }
    // Fifteen cells, constant regardless of visited terrain or edits.
    assert_eq!(mesh.cells.len(), MESH_BANDS);
    assert!(size_of::<MeshNoise>() <= 1536);
}

#[test]
fn contact_stencil_and_corner_bounds_match_uncached_bands() {
    for band_index in 0..BANDS {
        let face = band(band_index).0;
        for x in [face.next_down(), face, face.next_up(), -face, 0.] {
            let site = Vec3::new(x, 510_000., 3100.);
            let ps = [
                site + Vec3::X,
                site - Vec3::X,
                site + Vec3::Z,
                site - Vec3::Z,
            ];
            assert_eq!(local(ps), field(ps, 0., |i| ps.map(|p| value(p, i))));
            let (shore, hills, ridge) = relief(site);
            assert_eq!(shore, coast(value(site, 0), value(site, 1), value(site, 2)));
            assert_eq!(hills, std::array::from_fn(|i| value(site, FIRST_HILL + i)));
            assert_eq!(ridge, value(site, RIDGE));
        }
    }
}

#[cfg(test)]
mod split_ridge_tests {
    use super::*;
    use crate::terrain::{Terrain, vale_bounds};
    use std::f64::consts::FRAC_1_SQRT_2;
    const EARTH: Body = Body::Earth;

    fn fixed(x: f64, z: f64) -> Vec3 {
        let r = EARTH.radius();
        Vec3::new(x, (r * r - x * x - z * z).sqrt(), z) * r.recip()
    }

    fn station(along: f64, left: f64) -> Vec3 {
        fixed(
            CENTER.x + (along + left) * FRAC_1_SQRT_2,
            CENTER.z + (along - left) * FRAC_1_SQRT_2,
        )
    }

    #[test]
    fn spurs_fit_the_dry_island_and_ground_envelopes() {
        let distance = (CENTER - Vec3::Y * EARTH.radius()).len();
        assert!(distance - EXTENT > 4000. && distance + EXTENT < 10_000.);
        // k = (1 - r²)³ on the unit disc. |k'| peaks at r² = 1/5,
        // and both Hessian eigenvalues have magnitude at most 6.
        // Bound the two sides separately, counting both central ribs.
        for side in [-1., 1.] {
            let (mut rise, mut slope, mut bend) = (0., 0., 0.);
            for s in &SPURS {
                let [t, u] = s.center;
                let [a, b] = s.radii;
                // The radial projection changes Y by less than 8 m here.
                assert!(t.hypot(u) + a.max(b) + 8. < EXTENT);
                let half = (a * s.sin).hypot(b * (1. - s.sin * s.sin).sqrt());
                if side * u + half < 0. {
                    continue;
                }
                rise += s.rise;
                slope += 1.72 * s.rise / a.min(b);
                bend += 6. * s.rise / a.min(b).powi(2);
            }
            assert!(rise < 830. && slope < 2.7 && bend < 0.021);
            assert!(2474. + rise < EARTH.terrain_bounds().1);
        }
        // Start outside the feature and reach it with the swept stencil.
        let edge = fixed(5000. + EXTENT + 1., 5000.);
        assert!(vale_bounds(edge, 0.).1 < vale_bounds(edge, 2.).1);
    }

    #[test]
    fn ridge_detail_fades_with_spacing_and_has_no_outer_step() {
        let mut peak = 0_f64;
        for i in -24..=24 {
            for j in -24..=24 {
                let p = station(100. * f64::from(i), 100. * f64::from(j)) * EARTH.radius();
                let full = split_ridge(p, 0.);
                peak = peak.max(full);
                if !near_split_ridge(p, 0.) {
                    assert_eq!(full, 0.);
                }
                assert_eq!(full, split_ridge(p, 64.));
                let mut last = full;
                for spacing in [80., 160., 320., 480., 700., 1000., 1160.] {
                    let h = split_ridge(p, spacing);
                    assert!((0. ..=last).contains(&h));
                    last = h;
                }
                assert_eq!(last, 0.);
            }
        }
        assert!((400. ..500.).contains(&peak));
    }

    #[test]
    fn flight_line_crosses_two_passes_and_keeps_the_runway_corridor() {
        let terrain = Terrain::default();
        for (up, expected) in [
            (station(0., 960.), 1087.844561),
            (station(0., 390.), 804.446889),
            (station(0., 0.), 928.698450),
            (station(0., -275.), 839.321697),
            (station(0., -940.), 1133.579871),
            (fixed(240., 65.), 0.),
            (fixed(5000., 0.), 393.920413),
            (fixed(7100., -1320.), 849.257531),
            (fixed(-5000., -5000.), 846.944708),
            (fixed(0., 14_000.), 1001.884589),
        ] {
            let h = terrain.height(EARTH, up, 0.);
            assert!((h - expected).abs() < 1e-5, "{up:?} {h} vs {expected}");
        }
        for left in [390., -275.] {
            for i in -160..=120 {
                let along = f64::from(i) * 10.;
                let up = station(along, left);
                let h = terrain.height(EARTH, up, 0.);
                assert!(h > 0. && h < 870., "flight line {along} {left} {h}");
            }
        }
    }

    #[test]
    fn survey_mesh_and_rotating_crater_share_the_fork() {
        let site = station(0., 680.);
        let mut edit = Terrain::default();
        edit.crater(EARTH, site, 16.).unwrap();
        let clean = Terrain::default();
        let loaded = Terrain::decode(&edit.encode()).unwrap();
        let delta = clean.height(EARTH, site, 0.) - loaded.height(EARTH, site, 0.);
        assert!((delta - 3.52).abs() < 1e-7);
        for terrain in [&clean, &edit, &loaded] {
            let mut mesh = terrain.mesh_sampler(EARTH);
            for offset in [-24., -16., -4., 0., 4., 16., 24.] {
                let fixed = station(offset, 680.);
                for step in [0., 4., 80., 160., 345., 700., 1160.] {
                    let packed = mesh.sample(fixed, step);
                    let scalar = terrain.sample(EARTH, fixed, step);
                    assert_eq!(packed.height.to_bits(), scalar.height.to_bits());
                    assert_eq!(packed.scar.to_bits(), scalar.scar.to_bits());
                    assert_eq!(packed.material, scalar.height + 32.);
                }
                let time = 14_000.;
                let up = EARTH.rotation().carry(fixed, time);
                let survey = terrain.survey(EARTH, up, time);
                let h = survey.surface.height;
                assert_eq!(h, terrain.height(EARTH, up, time));
                assert!((h - mesh.sample(fixed, 0.).height).abs() < 1e-7);
                let p = up * (EARTH.radius() + h);
                let east = up.clockwise().normalized();
                let north = up.cross(east);
                let sample = |p: Vec3| terrain.surface(EARTH, p.normalized(), time).height;
                let grade = |v| (sample(p + v) - sample(p - v)) * 0.5;
                let normal = (up - east * grade(east) - north * grade(north)).normalized();
                assert_eq!(normal, survey.normal);
                assert_eq!(survey.velocity, EARTH.surface_velocity(p));
            }
        }
    }
}
