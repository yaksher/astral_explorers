//! Topography in rotating body coordinates. The contact query always
//! uses the full field. A renderer can omit bands smaller than its sample grid.
use crate::flight::{Body, TerrainStyle, Vec3};
mod atlas;
mod edits;
mod vale;
mod worlds;
pub use atlas::{
    Atlas as ElevationPyramid, Shorelines, SurveyTile, TITAN_SHORES, atlas as elevation_pyramid,
    lunar_surveys,
};
pub use edits::{Changes, EditError, MeshSampler, Terrain};

pub(crate) const APRON: f64 = 300.;

#[derive(Clone, Copy, Debug)]
pub struct Surface {
    pub height: f64,
    /// Signed bed elevation for oceans or the primary palette coordinate.
    pub material: f64,
    /// Earth's continuous [biome] coordinate or a second palette coordinate.
    pub biome: f64,
    /// Fresh ejecta from the outer edge (0) to the center of an impact (1).
    pub scar: f64,
}

pub fn height(body: Body, up: Vec3, time: f64) -> f64 {
    surface(body, up, time).height
}

pub(crate) fn surface(body: Body, up: Vec3, time: f64) -> Surface {
    let fixed = body.rotation().carry(up, -time);
    sample(body, fixed, 0.)
}

impl Surface {
    /// The visible ocean surface limits the radar and the flight map.
    /// Only the rock beneath it can support a solid contact.
    pub fn floor(self, body: Body) -> f64 {
        if body.has_ocean() && self.material < 0. {
            self.material
        } else {
            self.height
        }
    }
}

/// Solid ground at a single epoch. Velocity is relative to the primary,
/// expressed in the same inertial axes as the query direction.
#[derive(Clone, Copy, Debug)]
pub struct Survey {
    pub surface: Surface,
    pub normal: Vec3,
    pub velocity: Vec3,
    pub angular_velocity: Vec3,
    pub revision: usize,
}

/// Height includes the ocean. Only the underlying floor supports
/// contact. Clearance queries need neither climate nor visual material.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Levels {
    pub height: f64,
    pub floor: f64,
}

// Join the land to the visible ocean with a horizontal tangent. The
// signed seabed still determines contact and displaced water volume.
fn shore(h: f64) -> f64 {
    h * smooth(0., 35., h.abs())
}

impl Terrain {
    /// Intact concrete in Earth-fixed coordinates. Match launchSite in
    /// terrain.metal for the seven aprons, access lanes and service yards.
    pub fn paved(&self, up: Vec3, time: f64) -> bool {
        self.paved_fixed(Body::Earth.rotation().carry(up, -time))
    }

    /// Fraction of a hull impact's normal work carried by the hull.
    /// Reuse the solved contact position (primary-relative) and normal
    /// in inertial axes instead of surveying the floor again at every rim.
    pub(crate) fn firmness(&self, body: Body, site: Vec3, normal: Vec3, time: f64) -> f64 {
        if body != Body::Earth {
            return 1.;
        }
        let radius = site.len();
        let up = site * radius.recip();
        let fixed = body.rotation().carry(up, -time);
        if self.paved_fixed(fixed) {
            return 1.;
        }
        // Match terrain.metal's bare rock and highland bands, omitting
        // the view-dependent detail texture. Ice is also a hard surface.
        let height = radius - body.radius();
        let slope = (normal - up).len();
        let cold = smooth(0.14, 0.95, fixed.z.abs());
        let exposure = height + 1230. * (slope - 0.15) + 680. * cold;
        let rock = smooth(0.18, 0.46, slope).max(smooth(790., 2160., exposure));
        let climate = biome(fixed);
        let hard = rock.max(smooth(0.865, 0.957, climate));
        // Sand and wet lowlands yield more readily than dry, rooted soil.
        let wet = smooth(0.42, 0.56, climate) * (1. - smooth(0., 150., height));
        let soil =
            0.45 + 0.30 * smooth(0.05, 0.215, climate) * (1. - wet) * smooth(-1., 0., height);
        soil + (1. - soil) * hard
    }

    pub(crate) fn paved_fixed(&self, fixed: Vec3) -> bool {
        use crate::facilities::{RUNWAY_HALF_LENGTH, RUNWAY_HALF_WIDTH, RUNWAY_Z};
        let p = (fixed - Vec3::Y) * Body::Earth.radius();
        if p.dot(p) > 260_f64.powi(2) {
            return false;
        }
        let (x, z) = (p.x, p.z);
        if self.has_runway()
            && x.abs() <= f64::from(RUNWAY_HALF_LENGTH)
            && (z - f64::from(RUNWAY_Z)).abs() <= f64::from(RUNWAY_HALF_WIDTH)
        {
            return true;
        }
        let lane = x - 80. * (x / 80.).round().clamp(-3., 3.);
        self.has_launch_deck()
            && (lane.hypot(z) < 13.7
                || (x.abs() < 3.88 && z >= -25.)
                || (lane.abs() < 3.88 && (-25. ..=0.).contains(&z))
                || (z + 25.).abs() < 3.88
                || (x + 85.).abs() < 36. && (z + 56.).abs() < 22.
                || (x - 85.).abs() < 23. && (z + 56.).abs() < 17.
                || (x - 21.).abs() < 11. && (z + 9.).abs() < 5.)
    }

    pub fn height(&self, body: Body, up: Vec3, time: f64) -> f64 {
        self.levels(body, up, time).height
    }

    pub(crate) fn levels(&self, body: Body, up: Vec3, time: f64) -> Levels {
        self.fixed_levels(body, body.rotation().carry(up, -time))
    }

    pub(crate) fn fixed_levels(&self, body: Body, fixed: Vec3) -> Levels {
        if body == Body::Earth {
            // A new cut changes the relief, but the underlying height
            // field still uses the same cached lattice as unedited land.
            let base = if Self::on_apron(fixed, 0.) {
                if !self.apron_edited() {
                    return Levels {
                        height: 0.,
                        floor: 0.,
                    };
                }
                0.
            } else {
                let natural = vale::levels(fixed);
                if self.revision() == 0 {
                    return natural;
                }
                natural.floor
            };
            return self.edited_levels(body, fixed, base);
        }
        let s = self.point(body, fixed);
        Levels {
            height: s.height,
            floor: s.floor(body),
        }
    }

    // The plateau multiplier is zero here. The coast signal is at
    // least 0.42 - 300/68000 - sum(HILLS scales)/120000 > 0.22,
    // so the full field also rules out water. Check the entire edited
    // region, including a cut with its center outside the apron.
    pub(crate) fn flat_apron(&self, fixed: Vec3, guard: f64) -> bool {
        Self::on_apron(fixed, guard) && !self.apron_edited()
    }

    fn on_apron(fixed: Vec3, guard: f64) -> bool {
        let d = fixed - Vec3::Y;
        guard < APRON && d.dot(d) < ((APRON - guard) / Body::Earth.radius()).powi(2)
    }

    pub fn survey(&self, body: Body, up: Vec3, time: f64) -> Survey {
        let surface = self.surface(body, up, time);
        let ground = up * (body.radius() + surface.floor(body));
        Survey {
            surface,
            normal: self.normal(body, up, ground, time),
            velocity: body.surface_velocity(ground),
            angular_velocity: body.rotation().spin(),
            revision: self.revision(),
        }
    }

    /// Shared one-metre centered stencil. Evaluate the four offsets in
    /// the rotating frame, with a well-conditioned basis near each pole.
    pub(crate) fn normal(&self, body: Body, up: Vec3, ground: Vec3, time: f64) -> Vec3 {
        // Leave two metres for the projected one-metre stencil.
        // Keep the final normalization of the zero-slope case.
        if body == Body::Earth && self.flat_apron(body.rotation().carry(up, -time), 2.) {
            return up.normalized();
        }
        let east = if up.z.abs() < 0.9 {
            up.clockwise()
        } else {
            up.cross(Vec3::X)
        }
        .normalized();
        let north = up.cross(east);
        if body == Body::Earth && self.revision() == 0 {
            return vale::normal(up, ground, time, east, north);
        }
        let sample = |p: Vec3| self.levels(body, p.normalized(), time).floor;
        let slope = |dir| (sample(ground + dir) - sample(ground - dir)) * 0.5;
        (up - east * slope(east) - north * slope(north)).normalized()
    }
}

// A sweep asks about both endpoints repeatedly, including each
// endpoint's four normal samples. Cache the exact unedited field in
// body coordinates. Filtering and edits must never enter this table.
fn point(body: Body, unit: Vec3) -> Surface {
    use std::cell::Cell;
    #[derive(Clone, Copy)]
    struct Entry {
        body: Body,
        unit: Vec3,
        surface: Surface,
    }
    const N: usize = 128;
    thread_local! {
        static SAMPLES: [Cell<Option<Entry>>; N] = const { [const { Cell::new(None) }; N] };
    }
    // Mix mantissa bits to keep adjacent positions in different slots.
    // The index never substitutes for the comparison of the full key.
    let bits =
        unit.x.to_bits() ^ unit.y.to_bits().rotate_left(22) ^ unit.z.to_bits().rotate_left(43);
    let i = (bits ^ (bits >> 24) ^ (bits >> 48)) as usize & (N - 1);
    SAMPLES.with(|entries| {
        let slot = &entries[i];
        if let Some(entry) = slot.get()
            && entry.body == body
            && entry.unit == unit
        {
            return entry.surface;
        }
        let surface = if matches!(body.style(), TerrainStyle::Moon) {
            lune::<true>(unit * body.radius(), unit, 0.)
        } else {
            sample(body, unit, 0.)
        };
        slot.set(Some(Entry {
            body,
            unit,
            surface,
        }));
        surface
    })
}

pub fn sample(body: Body, unit: Vec3, spacing: f64) -> Surface {
    let p = unit * body.radius();
    match body.style() {
        TerrainStyle::Earth => vale::sample(p, spacing),
        TerrainStyle::Moon => lune::<false>(p, unit, spacing),
        _ => worlds::sample(body, unit, spacing),
    }
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn hash(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    let mut n = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f)
        ^ seed;
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb_352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846c_a68b);
    n ^ (n >> 16)
}

// Sample in 3D so both poles and every edge of the cube share a single field.
fn noise(p: Vec3, scale: f64, seed: u32) -> f64 {
    let p = p * scale.recip();
    let (x, y, z) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let u = smooth(0., 1., p.x - x as f64);
    let v = smooth(0., 1., p.y - y as f64);
    let w = smooth(0., 1., p.z - z as f64);
    let row = |y, z| {
        let a = hash(x, y, z, seed) as f64;
        a + (hash(x + 1, y, z, seed) as f64 - a) * u
    };
    let layer = |z| row(y, z) * (1. - v) + row(y + 1, z) * v;
    (layer(z) * (1. - w) + layer(z + 1) * w) * (2. / u32::MAX as f64) - 1.
}

/// Earth's climate at a unit direction in the rotating frame. The six
/// colors run from desert through savanna, plains, forest and tundra to
/// glacier at intervals of 0.2. Coast and elevation are independent.
pub fn biome(unit: Vec3) -> f64 {
    climate(unit * Body::Earth.radius())
}

fn climate(p: Vec3) -> f64 {
    climate_bands(
        p,
        noise(p, Body::Earth.radius() * (24. / 600.), 87),
        noise(p, Body::Earth.radius() * (74. / 600.), 59),
    )
}

fn climate_bands(p: Vec3, local: f64, rain_noise: f64) -> f64 {
    let latitude = p.z.abs() / Body::Earth.radius();
    // A dry belt in each subtropical zone, broken up by regional rainfall.
    let dry = 1. - smooth(0., 0.37, (latitude - 0.39).abs());
    let rain = rain_noise + 0.34 * local + 0.14 - 0.26 * dry;
    let warm = 0.6 * smooth(-0.68, 0.68, rain);
    // Let the tree line and ice margins wander across the parallels.
    let cold = latitude + 0.07 * local;
    warm + (0.8 - warm) * smooth(0.66, 0.83, cold) + 0.2 * smooth(0.89, 0.98, cold)
}

/// Local tree cover from clearing (0) to dense grove (1). Sample only
/// at tree candidates so these small patches never alias in distant meshes.
pub fn grove(unit: Vec3) -> f64 {
    let p = unit * Body::Earth.radius();
    smooth(-0.05, 0.52, noise(p, 84., 21) + 0.52 * noise(p, 31., 137))
}

const HILLS: [(f64, f64, u32); 6] = [
    (15000., 320., 75),
    (5200., 169., 17),
    (1750., 87., 11),
    (540., 27., 64),
    (160., 6., 81),
    (41., 0.95, 47),
];

/// A zero crossing of the noise field is a corner of its absolute
/// value. Most candidates near a contact are smooth. Refine only
/// inconclusive bands, keeping the common query on the value path.
fn corner(p: Vec3, scale: f64, seed: u32, reach: f64, n: f64) -> f64 {
    // Smoothstep over [-1,1] has partials <=3 per cell. The Hessian
    // has diagonal <=12 and off-diagonal <=9, so its norm is <=30.
    const D: f64 = 5.2;
    let r = reach / scale;
    if n.abs() > D * r {
        return 0.;
    }
    const EPS: f64 = 1e-5;
    let grad = [Vec3::X, Vec3::Y, Vec3::Z]
        .map(|axis| (noise(p + axis * (scale * EPS), scale, seed) - n) / EPS);
    // Each forward difference errs by <= 15 epsilon per coordinate.
    // Include rounding in the upper bound on the gradient norm.
    let slope = (grad.iter().map(|x| x * x).sum::<f64>()).sqrt() + 0.0003;
    if n.abs() > r * (slope + 15. * r) {
        0.
    } else {
        (slope + 30. * r).min(D) / scale
    }
}

/// Split the terrain error into smooth curvature and a slope only
/// for corners reachable by the footprint's one-metre stencil. Using
/// the planet-wide slope on a horizontal slide forces nanosecond
/// steps as clearance goes to zero. Neither height nor normals change.
pub(crate) fn vale_bounds(fixed: Vec3, reach: f64) -> (f64, f64) {
    let p = fixed * Body::Earth.radius();
    let site = (p - Vec3::Y * Body::Earth.radius()).len();
    // Outside the launch island the cubic map and the local noise are
    // smooth. Bound the ocean crossing as a possible corner and include
    // it along with the old island creases during the transition.
    let coast_rate = if site + reach >= vale::ISLAND {
        let floor = vale::levels(fixed).floor;
        if floor.abs() <= 10. * reach { 10. } else { 0. }
    } else {
        0.
    };
    if site - reach > vale::OFFSHORE {
        return (coast_rate, 0.1);
    }
    let (coast, values, ridge) = vale::relief(p);
    let plain = 0.42 - site / 68000.;
    // The two coast branches differ at a rate below 0.00011/m.
    let mut rate = if (coast - plain).abs() <= 0.00011 * reach {
        0.6
    } else {
        0.
    };
    let mut coast = coast.max(plain);
    let mut hills = 0.;
    for ((scale, amplitude, seed), n) in HILLS.into_iter().zip(values) {
        coast += n * (scale / 120000.);
        hills += amplitude * (0.44 - n.abs());
        rate += 2.1 * amplitude * corner(p, scale, seed, reach, n);
    }
    rate += 1470. * 4. * corner(p, 39000., 16, reach, ridge);
    let ridge = ridge.abs();
    let relief = 440. + hills * 2.1 + 1470. * (1. - ridge).powi(4);
    // Sum of all relief gradients < 3.2. The 55 m floor and
    // transition to the seabed can introduce additional corners.
    if (relief - 55.).abs() <= 3.2 * reach {
        rate += 3.2;
    }
    let shore = if coast.abs() <= 0.00036 * reach {
        0.6
    } else {
        0.
    };
    // Even the earliest end of the apron blend lies at 6300 m.
    // Bound the smooth bands by second derivatives (noise Hessian
    // norm <= 30 / scale²), with room for the varying stencil normal.
    let weight = smooth(APRON, 6300., site + reach);
    // Split Ridge adds no creases. Its height Hessian is bounded
    // by 0.021/m. Include the one-metre normal stencil and projection
    // only when the swept footprint can reach the ridge.
    let mut bend = 0.1 + 5. * weight;
    if vale::near_split_ridge(p, reach) {
        bend += 0.1;
    }
    (rate * weight + shore + coast_rate, bend)
}

/// Test the five sampling paths separately when a corner is near the
/// footprint. The central height and each of the four slope samples
/// have to be smooth. A crease between samples cannot kink the normal.
pub(crate) fn smooth_stencil(mid: Vec3, travel: f64, floor: Option<f64>) -> bool {
    // Near a pole the tangent basis may switch during this step.
    // Fall back to the bounds covering the full swept footprint.
    if mid.z.abs() >= 0.89 || travel > 2. {
        return false;
    }
    // If we only have a chord midpoint, projecting a one-metre
    // offset at sea level instead of the actual floor can move it
    // by 6 mm. A sampled midpoint already supplies that radius.
    // Allow for transport of the basis and radial projection.
    let (height, margin) = match floor {
        Some(h) => (h, 1e-7),
        None => (0., 0.02),
    };
    let reach = 1.02 * travel + margin;
    let east = mid.clockwise().normalized();
    let north = mid.cross(east);
    let p = mid * (Body::Earth.radius() + height);
    [p, p + east, p - east, p + north, p - north]
        .into_iter()
        .all(|point| vale_bounds(point.normalized(), reach).0 == 0.)
}

// Jitter sites in space and project those near the shell onto it. A crater
// reaches at most 0.34 cells sideways and 0.52 radially. With jitter below
// 0.28 only the eight corners enclosing the sample can possibly contribute.
#[derive(Clone, Copy)]
struct Site {
    center: Vec3,
    bits: u32,
}

#[inline]
fn sites(q: Vec3, seed: u32, mut visit: impl FnMut(Site)) {
    let (x, y, z) = (q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32);
    let make = |i, j, k| {
        let bits = hash(i, j, k, seed);
        let jitter = |shift: u32| ((bits >> shift) & 255) as f64 * (0.55 / 255.) - 0.275;
        Site {
            center: Vec3::new(
                i as f64 + jitter(0),
                j as f64 + jitter(8),
                k as f64 + jitter(16),
            ),
            bits,
        }
    };
    // Build all eight centers together before the per-site tests.
    // The low bit selects Z, preserving the X, Y, Z loop order.
    let corners: [Site; 8] = std::array::from_fn(|n| {
        let t = n as i32;
        make(x + (t >> 2), y + ((t >> 1) & 1), z + (t & 1))
    });
    for site in corners {
        visit(site);
    }
}

// Keep the nearby jitter sites per octave. Consecutive ground probes can
// move and change slope without changing which sites are within reach.
struct Neighborhood {
    anchor: Option<Vec3>,
    nearby: [Site; 8],
    count: usize,
}

impl Neighborhood {
    const EMPTY: Self = Self {
        anchor: None,
        nearby: [Site {
            center: Vec3::ZERO,
            bits: 0,
        }; 8],
        count: 0,
    };

    fn at(&mut self, q: Vec3, seed: u32) -> &[Site] {
        if self
            .anchor
            .is_none_or(|p| (p - q).dot(p - q) > 0.0625 * 0.0625)
        {
            self.anchor = Some(q);
            self.count = 0;
            // Any contributor must be within sqrt(0.39) of the probe,
            // hence within sqrt(0.39) + 1/16 < 0.7 of this anchor. Sites
            // outside its eight corners are at least 1 - 0.275 away.
            // This also covers crossing a cell face. Preserve site order.
            sites(q, seed, |site| {
                let d = site.center - q;
                if d.dot(d) <= 0.49 {
                    self.nearby[self.count] = site;
                    self.count += 1;
                }
            });
        }
        &self.nearby[..self.count]
    }
}

impl Site {
    #[inline]
    fn contribute(self, q: Vec3, up: Vec3, depth: &mut f64, albedo: &mut f64) {
        let d = self.center - q;
        if d.dot(d) > 0.39 {
            return;
        }
        let radial = d.dot(up);
        let r = 0.056 + 0.184 * (((self.bits >> 24) as f64) / 255.).powi(2);
        let v = d - up * radial;
        if v.dot(v) >= (1.4 * r).powi(2) {
            return;
        }
        let t = v.len() / r;
        let bowl = 1. - smooth(0.16, 1., t);
        let rim = smooth(0.74, 1., t) * (1. - smooth(1., 1.4, t));
        let strength = 1. - smooth(0.23, 0.52, radial.abs());
        *depth += r * strength * (0.049 * rim - 0.19 * bowl);
        *albedo += strength * (0.31 * rim - 0.21 * bowl);
    }
}

fn craters(p: Vec3, up: Vec3, scale: f64, seed: u32) -> (f64, f64) {
    let q = p * scale.recip();
    let mut depth = 0.;
    let mut albedo = 0.;
    sites(q, seed, |site| {
        site.contribute(q, up, &mut depth, &mut albedo)
    });
    (depth * scale, albedo)
}

fn lune<const LOCAL: bool>(p: Vec3, up: Vec3, spacing: f64) -> Surface {
    // Substitute measured relief for each synthetic band as the finer
    // surveys take over. Keep material and geometry on the same weights.
    let survey = atlas::lunar(up, spacing);
    let mut height = survey.metres;
    let coarse = 1. - survey.regional;
    let small = 1. - survey.fine;
    let rock = noise(p, 53000., 102) + 0.48 * noise(p, 21000., 9);
    let mut material = 0.20 + 0.48 * smooth(-2900., 100., height + 460. * rock) + 0.10 * rock;
    const BANDS: [(f64, u32); 4] = [(14000., 43), (3150., 83), (675., 67), (155., 23)];
    let gains = [coarse, coarse, coarse, small];
    thread_local! {
        static LUNAR: std::cell::RefCell<[Neighborhood; BANDS.len()]> =
            const { std::cell::RefCell::new([const { Neighborhood::EMPTY }; BANDS.len()]) };
    }
    if LOCAL {
        LUNAR.with_borrow_mut(|cells| {
            for ((cell, (scale, seed)), gain) in cells.iter_mut().zip(BANDS).zip(gains) {
                if gain == 0. {
                    continue;
                }
                let q = p * scale.recip();
                let (mut depth, mut shade) = (0., 0.);
                for site in cell.at(q, seed) {
                    site.contribute(q, up, &mut depth, &mut shade);
                }
                height += gain * (depth * scale);
                material += gain * shade;
            }
        });
    } else {
        for ((scale, seed), gain) in BANDS.into_iter().zip(gains) {
            if spacing >= scale * 0.35 {
                break;
            }
            if gain == 0. {
                continue;
            }
            let (h, shade) = craters(p, up, scale, seed);
            let weight = gain * (1. - smooth(0.0625 * scale, 0.35 * scale, spacing));
            height += weight * h;
            material += weight * shade;
        }
    }
    for (scale, seed, gain) in [
        (6500., 16, coarse),
        (1450., 57, coarse),
        (330., 114, coarse),
        (85., 31, small),
        (21., 19, small),
        (12., 54, 0.6 * survey.fine),
        (4., 116, 0.4 * survey.fine),
    ] {
        if spacing >= scale {
            break;
        }
        if gain == 0. {
            continue;
        }
        let n = gain * noise(p, scale, seed) * (1. - smooth(0.33 * scale, scale, spacing));
        height += scale * 0.021 * n;
        material += 0.056 * n;
    }
    Surface {
        height: Body::Moon.limit_height(height),
        material,
        biome: 0.,
        scar: 0.,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hull_firmness_tracks_pavement_exposed_rock_and_soft_ground() {
        let mut terrain = Terrain::default();
        let body = Body::Earth;
        let radius = body.radius();
        let pad = Vec3::Y * radius;
        let up = (pad + Vec3::X * 40.).normalized();
        let soil = terrain.firmness(body, up * radius, up, 0.);
        assert!(soil > 0. && soil < 1.);
        assert!(terrain.firmness(body, up * (radius - 2.), up, 0.) < soil);
        assert_eq!(terrain.firmness(body, up * (radius + 3000.), up, 0.), 1.);
        let slope = up.rotated(Vec3::Z, 0.6);
        assert_eq!(terrain.firmness(body, up * radius, slope, 0.), 1.);
        assert_eq!(terrain.firmness(body, pad, Vec3::Y, 0.), 1.);
        terrain.excavate(body, Vec3::Y, 4., 0.5).unwrap();
        assert!(terrain.firmness(body, pad, Vec3::Y, 0.) < 1.);
    }

    #[test]
    fn relief_rotates_with_the_body_and_the_pad_stays_level() {
        for body in Body::ALL {
            for p in [
                Vec3::X,
                Vec3::Y,
                Vec3::Z,
                Vec3::new(1., 1., 1.).normalized(),
            ] {
                let time = 21000.;
                let moved = p.rotated(Vec3::Z, -body.angular_speed() * time);
                assert!((height(body, p, 0.) - height(body, moved, time)).abs() < 1e-7);
                assert_eq!(sample(body, p, 0.).height, sample(body, p, 1.).height);
            }
        }
        let near = (Vec3::Y * Body::Earth.radius() + Vec3::X * 250.).normalized();
        assert_eq!(height(Body::Earth, near, 0.), 0.);
    }

    #[test]
    fn lunar_stencils_match_independent_samples_across_cell_faces() {
        let body = Body::Moon;
        // Approach from either side of a lattice plane, just inside
        // and outside the reuse radius of each band.
        for scale in [155., 675., 3150., 14000., 59000., 255_000., 520_000.] {
            for i in 0..128 {
                let (y, z) = (i as f64 * 2.39996323).sin_cos();
                for step in [-0.03, 0.03, 0.04, -0.02, -0.04] {
                    let up =
                        Vec3::new(step * scale, y * body.radius(), z * body.radius()).normalized();
                    let exact = sample(body, up, 0.);
                    let local = point(body, up);
                    assert_eq!(
                        (local.height, local.material),
                        (exact.height, exact.material)
                    );
                }
            }
        }
    }

    #[test]
    fn planetary_relief_is_distinct_bounded_and_shared_with_the_mesh() {
        let terrain = Terrain::default();
        let mut profiles = std::collections::HashSet::new();
        for body in Body::ALL {
            let mut floor = f64::INFINITY;
            let mut peak = f64::NEG_INFINITY;
            let mut darkest = f64::INFINITY;
            let mut brightest = f64::NEG_INFINITY;
            let mut wet = 0;
            let mut flats = 0;
            let mut profile = [0; 16];
            for i in 0..2048 {
                let z = (i as f64 + 0.5) / 1024. - 1.;
                let (x, y) = (i as f64 * 2.39996323).sin_cos();
                let r = (1. - z * z).sqrt();
                let up = Vec3::new(x * r, y * r, z);
                let s = terrain.mesh_sample(body, up, 1.);
                let levels = terrain.levels(body, up, 0.);
                assert_eq!(s.height, levels.height, "{body:?}");
                assert_eq!(s.floor(body), levels.floor, "{body:?}");
                let (low, high) = body.terrain_bounds();
                assert!((low..=high).contains(&levels.floor));
                assert!((0. ..=1.).contains(&s.biome));
                floor = floor.min(levels.floor);
                peak = peak.max(s.height);
                darkest = darkest.min(s.material);
                brightest = brightest.max(s.material);
                wet += usize::from(levels.floor < s.height);
                flats += usize::from(s.height == 0.);
                if i % 128 == 0 {
                    profile[i / 128] = levels.floor.round() as i32;
                }
            }
            assert!(brightest - darkest > 0.25, "{body:?}");
            if body.is_solid() {
                assert!(peak - floor > 1000., "{body:?}");
                assert!(
                    profiles.insert(profile),
                    "{body:?} duplicates an earlier world"
                );
            } else {
                assert_eq!((floor, peak), (0., 0.));
            }
            if body == Body::Titan {
                // Approximately 1% by area. The exact projection check
                // samples all 524,288 grid centres in atlas::titan.
                assert!((12..34).contains(&wet), "Titan has {wet} wet samples");
            } else if body == Body::Earth {
                assert!((1300..1600).contains(&wet), "Earth has {wet} wet samples");
            } else {
                assert_eq!(wet, 0);
            }
            if body == Body::Enceladus {
                // Cassini resolves a signed ice surface across the old level pans.
                assert!(floor < -1000. && peak > 1000. && flats == 0);
            }
        }
    }

    #[test]
    fn t07_rotating_apron_matches_the_full_field_and_respects_nearby_cuts() {
        let b = Body::Earth;
        let at = |metres| (Vec3::Y * b.radius() + Vec3::X * metres).normalized();
        let clean = Terrain::default();
        // A cut on the far side disables the shortcut without touching
        // these samples. A cut centered outside still reaches inside.
        let mut reference = clean.clone();
        reference.excavate(b, at(-100.), 8., 0.5).unwrap();
        let mut cut = clean.clone();
        cut.excavate(b, at(APRON + 2.), 16., 0.5).unwrap();
        assert!(clean.flat_apron(at(296.), 2.));
        assert!(!reference.flat_apron(at(296.), 2.) && !cut.flat_apron(at(296.), 0.));
        for t in [0., 54321.75] {
            for d in [0., 250., 296., 298.5, 299.9, 300., 300.1, 305., 550.] {
                let up = b.rotation().carry(at(d), t);
                let ground = up * b.radius();
                assert_eq!(
                    clean.normal(b, up, ground, t),
                    reference.normal(b, up, ground, t)
                );
                for terrain in [&clean, &cut] {
                    let s = terrain.surface(b, up, t);
                    let levels = terrain.levels(b, up, t);
                    assert_eq!((levels.height, levels.floor), (s.height, s.floor(b)));
                }
            }
            // Step across a 41 m band edge and across the rotation
            // seam. The distant edit forces four scalar slope samples.
            for x in [-451.0000005, -451., -450.9999995, 451., 2312.5, 140115.] {
                for z in [0., -327.8, 503_000.] {
                    let y = (b.radius().powi(2) - x * x - z * z).sqrt();
                    let up = b.rotation().carry(Vec3::new(x, y, z).normalized(), t);
                    let levels = clean.levels(b, up, t);
                    assert_eq!(levels, reference.levels(b, up, t));
                    let ground = up * (b.radius() + levels.floor);
                    assert_eq!(
                        clean.normal(b, up, ground, t),
                        reference.normal(b, up, ground, t)
                    );
                }
            }
            let wet = cut.levels(b, b.rotation().carry(at(296.), t), t);
            assert!(wet.height == 0. && wet.floor < 0.);
        }
    }

    #[test]
    fn launch_plain_has_clearings_and_groves_at_all_mesh_levels() {
        let ground = Vec3::Y * Body::Earth.radius();
        let mut clear = 0;
        let mut trees = 0;
        for i in -16..=16 {
            for j in -16..=16 {
                let up = (ground + Vec3::new(i as f64 * 12., 0., j as f64 * 12.)).normalized();
                assert!((0.38..0.42).contains(&biome(up)));
                assert_eq!(sample(Body::Earth, up, 15000.).biome, biome(up));
                clear += usize::from(grove(up) < 0.1);
                trees += usize::from(grove(up) > 0.9);
            }
        }
        assert!(clear > 100 && trees > 100, "{clear} clear, {trees} wooded");
    }

    #[test]
    fn land_biomes_oceans_highlands_and_craters_span_both_hemispheres() {
        for sign in [-1., 1.] {
            assert_eq!(biome(Vec3::Z * sign), 1.);
            let mut land = [0; 6];
            let mut sea = 0;
            let mut hills = 0;
            let mut pits = 0;
            let mut rims = 0;
            for i in 0..4096 {
                let z = sign * (i as f64 + 0.5) / 4096.;
                let (x, y) = (i as f64 * 2.39996323).sin_cos();
                let r = (1. - z * z).sqrt();
                let up = Vec3::new(x * r, y * r, z);
                let vale = sample(Body::Earth, up, 0.);
                assert!((0. ..=Body::Earth.terrain_bounds().1).contains(&vale.height));
                let b = biome(up);
                assert!((0. ..=1.).contains(&b));
                assert_eq!(b, vale.biome);
                if vale.material >= 0. {
                    land[(b * 5.).round() as usize] += 1;
                }
                sea += usize::from(vale.material < 0.);
                hills += usize::from(vale.height > 600.);
                let (h, _) = craters(up * Body::Moon.radius(), up, 59000., 139);
                pits += usize::from(h < -100.);
                rims += usize::from(h > 50.);
            }
            assert!(land.iter().all(|&n| n > 20), "{land:?}");
            assert!(sea > 800 && hills > 60, "{sea} sea, {hills} hills");
            assert!(pits > 40 && rims > 20, "{pits} pits, {rims} rims");
        }
    }
}
