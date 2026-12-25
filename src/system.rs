//! Circular ephemerides in common inertial axes. Each orbit and its sphere
//! are relative to the parent. Only published world poses are Vale-relative.
use super::{State, SurfaceRotation, TAU, Vec3, guidance, phase};
use crate::epoch::Epoch;
use Body::*;

use SurfaceKind::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TerrainStyle {
    Vale,
    Lune,
    Solis,
    Cinder,
    Vesper,
    Fleck,
    Rime,
    Sienna,
    Crag,
    Shale,
    Viridian,
    Azure,
    Glace,
    Flint,
    Umber,
    Sulfur,
    Niveus,
}

enum SurfaceKind {
    Rock,
    Ocean,
    Gas,
}

#[derive(Clone, Copy)]
pub(super) struct Atmosphere {
    pub top: f64,
    pub pressure: f64,
    pub scale: f64,
    pub temperature: f64,
}

const fn air(km: f64, atm: f64, scale_m: f64, kelvin: f64) -> Atmosphere {
    Atmosphere {
        top: km * 1000.,
        pressure: atm,
        scale: scale_m,
        temperature: kelvin,
    }
}
const VACUUM: Atmosphere = air(0., 0., 1., 0.);

struct Orbit {
    radius: f64,
    sphere: f64,
    phase: f64,
    tilt: f64,
}

const fn orbit(distance_megametres: f64, sphere_km: f64, phase: f64, tilt: f64) -> Orbit {
    Orbit {
        radius: distance_megametres * 1e6,
        sphere: sphere_km * 1000.,
        phase,
        tilt,
    }
}

struct World {
    name: &'static str,
    parent: Option<Body>,
    orbit: Orbit,
    spin: f64,
    radius_km: f64,
    mu: f64,
    air: Atmosphere,
    surface: SurfaceKind,
    style: TerrainStyle,
    seed: u32,
    color: [u8; 3],
    warp_km: [f64; 7],
}

// Keep the stable byte ID, display name, enumeration and lookup table in
// sync. Append new entries to preserve IDs. A style can be used repeatedly.
macro_rules! system {
    ($($id:ident { $($fields:tt)* })+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        #[repr(u8)]
        pub enum Body { $($id),+ }
        const COUNT: usize = [$(Body::$id),+].len();
        const WORLDS: [World; COUNT] = [$(World { name: stringify!($id), $($fields)* }),+];
        impl Body {
            pub const ALL: [Self; COUNT] = [$(Body::$id),+];
        }
    };
}

// Orbit = distance (Mm), sphere of influence (km), phase and tilt (rad).
// Inclinations use the common XY plane of Vale's equator and solar orbit.
// Positive spin is prograde about -Z in rad/s. Zero locks to the orbital rate.
const HOME_RADIUS_KM: f64 = 600.;
#[rustfmt::skip]
system! {
    Vale {
        parent: Some(Solis), orbit: orbit(13_599.840, 84_159., 2.493, 0.), spin: 174.94 / (1000. * HOME_RADIUS_KM),
        radius_km: HOME_RADIUS_KM, mu: 3.5316e12, air: air(70., 1., 5500., 288.),
        surface: Ocean, style: TerrainStyle::Vale, seed: 1000, color: [ 84,171,238],
        warp_km: [0.,0.,0.,120.,240.,480.,600.],
    }
    Lune {
        parent: Some(Vale), orbit: orbit(12., 2429.559, guidance::PHASE, 0.), spin: 0.,
        radius_km: 200., mu: 6.5138398e10, air: VACUUM,
        surface: Rock, style: TerrainStyle::Lune, seed: 1100, color: [194,198,211],
        warp_km: [5.,5.,10.,25.,50.,100.,200.],
    }
    Solis {
        parent: None, orbit: orbit(0., f64::INFINITY, 0., 0.), spin: TAU / 432000.,
        radius_km: 261600., mu: 1.1723328e18, air: air(600.,0.16,48000.,5600.),
        surface: Gas, style: TerrainStyle::Solis, seed: 1200, color: [255,210,115],
        warp_km: [600.,600.,1000.,2000.,4000.,8000.,16000.],
    }
    Cinder {
        parent: Some(Solis), orbit: orbit(5263.14, 9646., 0.7, 0.12), spin: TAU / 1210000.,
        radius_km: 250., mu: 1.6860938e11, air: VACUUM,
        surface: Rock, style: TerrainStyle::Cinder, seed: 1300, color: [186,128, 90],
        warp_km: [10.,10.,30.,50.,100.,200.,300.],
    }
    Vesper {
        parent: Some(Solis), orbit: orbit(9832.685, 85_109., 4.65, 0.037), spin: TAU / 80500.,
        radius_km: 700., mu: 8.1717302e12, air: air(90.,5.,7300.,408.),
        surface: Ocean, style: TerrainStyle::Vesper, seed: 1400, color: [201,131,236],
        warp_km: [0.,0.,0.,120.,240.,480.,600.],
    }
    Fleck {
        parent: Some(Vesper), orbit: orbit(31.5, 126.123, 0.95, 0.21), spin: TAU / 28255.,
        radius_km: 13., mu: 8.2894498e6, air: VACUUM,
        surface: Rock, style: TerrainStyle::Fleck, seed: 1500, color: [190,160,129],
        warp_km: [8.,8.,8.,20.,40.,80.,100.],
    }
    Rime {
        parent: Some(Vale), orbit: orbit(47., 2247.428, 1.2, 0.105), spin: TAU / 40400.,
        radius_km: 60., mu: 1.7658e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Rime, seed: 1600, color: [150,235,207],
        warp_km: [3.,3.,6.,12.,24.,48.,60.],
    }
    Sienna {
        parent: Some(Solis), orbit: orbit(20_726.155, 47_922., 3.4, 0.), spin: TAU / 65517.86,
        radius_km: 320., mu: 3.0136321e11, air: air(50.,0.066667,4100.,233.),
        surface: Rock, style: TerrainStyle::Sienna, seed: 1700, color: [226,109, 69],
        warp_km: [50.,50.,60.,100.,300.,600.,800.],
    }
    Crag {
        parent: Some(Sienna), orbit: orbit(3.2, 1049.599, 5.1, 0.003), spin: 0.,
        radius_km: 130., mu: 1.8568369e10, air: VACUUM,
        surface: Rock, style: TerrainStyle::Crag, seed: 1800, color: [149,143,142],
        warp_km: [5.,5.,10.,25.,50.,100.,200.],
    }
    Shale {
        parent: Some(Solis), orbit: orbit(40_839.348, 32_833., 5.67, 0.087), spin: TAU / 34800.,
        radius_km: 138., mu: 2.1484489e10, air: VACUUM,
        surface: Rock, style: TerrainStyle::Shale, seed: 1900, color: [173,168,159],
        warp_km: [10.,10.,30.,50.,100.,200.,300.],
    }
    Viridian {
        parent: Some(Solis), orbit: orbit(68_773.56, 2_455_985., 1.38, 0.023), spin: TAU / 36000.,
        radius_km: 6000., mu: 2.82528e14, air: air(200.,15.,16000.,200.),
        surface: Gas, style: TerrainStyle::Viridian, seed: 2000, color: [134,213, 82],
        warp_km: [200.,200.,200.,200.,300.,600.,1200.],
    }
    Azure {
        parent: Some(Viridian), orbit: orbit(27.184, 3723.646, 0.42, 0.), spin: 0.,
        radius_km: 500., mu: 1.962e12, air: air(50.,0.6,4500.,280.),
        surface: Ocean, style: TerrainStyle::Azure, seed: 2100, color: [ 90,169,217],
        warp_km: [30.,30.,60.,120.,240.,480.,600.],
    }
    Glace {
        parent: Some(Viridian), orbit: orbit(43.152, 2406.401, 2.23, 0.), spin: 0.,
        radius_km: 300., mu: 2.074815e11, air: VACUUM,
        surface: Rock, style: TerrainStyle::Glace, seed: 2200, color: [143,204,232],
        warp_km: [24.5,24.5,24.5,40.,60.,80.,100.],
    }
    Flint {
        parent: Some(Viridian), orbit: orbit(68.5, 10_856.518, 4.49, 0.), spin: 0.,
        radius_km: 600., mu: 2.82528e12, air: VACUUM,
        surface: Rock, style: TerrainStyle::Flint, seed: 2300, color: [192,181,156],
        warp_km: [30.,30.,60.,120.,240.,480.,600.],
    }
    Umber {
        parent: Some(Viridian), orbit: orbit(128.5, 1221.06, 5.5, 0.262), spin: 0.,
        radius_km: 65., mu: 2.4868349e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Umber, seed: 2400, color: [163,120, 93],
        warp_km: [24.5,24.5,24.5,40.,60.,80.,100.],
    }
    Sulfur {
        parent: Some(Viridian), orbit: orbit(179.89, 1042.138, 1.2, 0.074), spin: 0.,
        radius_km: 44., mu: 7.2170208e8, air: VACUUM,
        surface: Rock, style: TerrainStyle::Sulfur, seed: 2500, color: [209,201,101],
        warp_km: [5.,5.,5.,8.,12.,30.,90.],
    }
    Niveus {
        parent: Some(Solis), orbit: orbit(90_118.82, 119_083., 3.87, 0.107), spin: TAU / 19460.,
        radius_km: 210., mu: 7.4410815e10, air: VACUUM,
        surface: Rock, style: TerrainStyle::Niveus, seed: 2600, color: [223,224,225],
        warp_km: [4.,4.,20.,30.,40.,70.,150.],
    }
}

impl Body {
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|b| b.name().eq_ignore_ascii_case(name))
    }
    pub fn from_id(id: u8) -> Option<Self> {
        Self::ALL.get(id as usize).copied()
    }
    const fn data(self) -> &'static World {
        &WORLDS[self as usize]
    }
    pub fn name(self) -> &'static str {
        self.data().name
    }
    pub const fn radius(self) -> f64 {
        self.data().radius_km * 1000.
    }
    pub const fn mu(self) -> f64 {
        self.data().mu
    }
    pub fn color(self) -> [f32; 3] {
        self.data().color.map(|c| c as f32 / 255.)
    }
    pub const fn soi(self) -> f64 {
        self.data().orbit.sphere
    }
    pub const fn orbit_radius(self) -> f64 {
        self.data().orbit.radius
    }
    pub fn has_ocean(self) -> bool {
        matches!(self.data().surface, Ocean)
    }
    pub fn is_solid(self) -> bool {
        !matches!(self.data().surface, Gas)
    }
    pub fn style(self) -> TerrainStyle {
        self.data().style
    }
    pub fn seed(self) -> u32 {
        self.data().seed
    }
    pub const fn parent(self) -> Option<Self> {
        self.data().parent
    }
    pub const fn atmosphere(self) -> f64 {
        self.air().top
    }
    pub(super) const fn air(self) -> Atmosphere {
        self.data().air
    }
    pub(super) fn time_warp_altitudes(self) -> [f64; super::TIME_WARP_RATES.len()] {
        let mut bands = [0.; super::TIME_WARP_RATES.len()];
        bands[1..].copy_from_slice(
            &self
                .data()
                .warp_km
                .map(|km| (km * 1000.).max(self.atmosphere())),
        );
        bands
    }
    /// Assembly bay circular orbit. Stay outside the atmosphere and
    /// comfortably inside even a small moon's sphere of influence.
    pub fn test_altitude(self) -> f64 {
        (self.atmosphere() + 30_000.).max(100_000_f64.min(self.radius() * 0.5))
    }
    pub fn angular_speed(self) -> f64 {
        let spin = self.data().spin;
        if spin == 0. { self.mean_motion() } else { spin }
    }
    pub fn children(self) -> &'static [Body] {
        let i = self as usize;
        &TREE.children[TREE.start[i]..TREE.start[i + 1]]
    }
    pub const ORBIT_ORDER: [Body; COUNT] = TREE.order;
    pub(crate) fn rotation(self) -> SurfaceRotation {
        SurfaceRotation(self.angular_speed())
    }
    pub fn surface_velocity(self, r: Vec3) -> Vec3 {
        self.rotation().velocity(r)
    }
    pub(super) fn mean_motion(self) -> f64 {
        self.parent()
            .map_or(0., |p| (p.mu() / self.orbit_radius().powi(3)).sqrt())
    }
    pub fn period(self) -> f64 {
        TAU / self.mean_motion()
    }
    fn at_angle(self, angle: f64) -> State {
        let (x, y) = angle.sin_cos();
        let (s, c) = self.data().orbit.tilt.sin_cos();
        let r = Vec3::new(x, y, 0.) * self.orbit_radius();
        let v = r.clockwise() * self.mean_motion();
        let tilt = |a: Vec3| Vec3::new(a.x, a.y * c, a.y * s);
        State {
            r: tilt(r),
            v: tilt(v),
        }
    }
    pub(super) fn orbit(self, t: f64) -> State {
        self.at_angle(self.data().orbit.phase + t * self.mean_motion())
    }
    pub fn orbit_offset(self, t: f64) -> Vec3 {
        self.orbit(t).r
    }
    // Walk to the common ancestor. Siblings never subtract two
    // heliocentric coordinates to obtain a short separation.
    fn relative(
        mut self,
        mut origin: Self,
        mut orbit: impl FnMut(Self) -> Option<State>,
    ) -> Option<State> {
        let mut shift = State::default();
        while self != origin {
            if TREE.depth[self as usize] >= TREE.depth[origin as usize] {
                shift = shift.translated_by(orbit(self)?);
                self = self.parent()?;
            } else {
                shift = shift.relative_to(orbit(origin)?);
                origin = origin.parent()?;
            }
        }
        Some(shift)
    }
    pub(super) fn relative_at(self, origin: Self, epoch: Epoch) -> Option<State> {
        self.relative(origin, |b| {
            let angle = phase::orbit_angle(
                epoch,
                b.orbit_radius(),
                b.parent()?.mu(),
                b.data().orbit.phase,
            )?;
            Some(b.at_angle(angle))
        })
    }
    pub(super) fn relative_state(self, origin: Self, t: f64) -> State {
        self.relative(origin, |b| Some(b.orbit(t))).unwrap()
    }
    pub fn relative_position(self, origin: Self, t: f64) -> Vec3 {
        self.relative_state(origin, t).r
    }
    pub(super) fn center(self, t: f64) -> State {
        self.relative_state(Vale, t)
    }
    pub fn position(self, t: f64) -> Vec3 {
        self.center(t).r
    }
    pub fn velocity(self, t: f64) -> Vec3 {
        self.center(t).v
    }

    // Bound the error of a round trip through Vale-relative coordinates.
    // Close to home keep the tighter tolerances used for grazing paths.
    pub(super) fn edge_tolerance(self) -> f64 {
        (4. * f64::EPSILON * TREE.extent[self as usize]).max(1e-7)
    }

    pub(super) fn center_acceleration(self) -> f64 {
        let mut acceleration = 0.;
        self.relative(Vale, |b| {
            acceleration += b.parent()?.mu() / b.orbit_radius().powi(2);
            Some(State::default())
        })
        .unwrap();
        acceleration
    }
}

// Build the adjacency lists and map traversal at compile time. Every body
// must be reachable from the star, with siblings sorted by orbital radius.
struct Hierarchy {
    start: [usize; COUNT + 1],
    children: [Body; COUNT - 1],
    depth: [usize; COUNT],
    extent: [f64; COUNT],
    order: [Body; COUNT],
}
const TREE: Hierarchy = Hierarchy::build();
impl Hierarchy {
    const fn build() -> Self {
        let mut tree = Self {
            start: [0; COUNT + 1],
            children: [Solis; COUNT - 1],
            depth: [0; COUNT],
            extent: [0.; COUNT],
            order: [Solis; COUNT],
        };
        let mut i = 0;
        let mut n = 0;
        while i < COUNT {
            let mut j = 0;
            while j < COUNT {
                let body = Body::ALL[j];
                if let Some(parent) = body.parent()
                    && parent as usize == i
                {
                    let mut k = n;
                    while k > tree.start[i]
                        && tree.children[k - 1].data().orbit.radius > body.data().orbit.radius
                    {
                        tree.children[k] = tree.children[k - 1];
                        k -= 1;
                    }
                    tree.children[k] = body;
                    n += 1;
                }
                j += 1;
            }
            i += 1;
            tree.start[i] = n;
        }
        assert!(Solis.parent().is_none() && n == COUNT - 1);
        assert!(tree.visit(Solis, 0, 0) == COUNT);
        tree
    }
    const fn visit(&mut self, b: Body, depth: usize, mut next: usize) -> usize {
        self.depth[b as usize] = depth;
        self.extent[b as usize] = match b {
            Vale => 0.,
            Solis => Vale.orbit_radius(),
            _ => self.extent[b.parent().unwrap() as usize] + b.orbit_radius(),
        };
        self.order[next] = b;
        next += 1;
        let mut i = self.start[b as usize];
        while i < self.start[b as usize + 1] {
            next = self.visit(self.children[i], depth + 1, next);
            i += 1;
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::Craft,
        flight::{Flight, Forecast, Maneuver, OrbitalState, Status},
    };

    fn vessel(body: Body) -> Flight {
        let craft = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test_at(body);
        f
    }

    #[test]
    fn catalog_has_disjoint_nested_spheres_and_safe_test_orbits() {
        for (parent, children) in [
            (
                Solis,
                &[Cinder, Vesper, Vale, Sienna, Shale, Viridian, Niveus][..],
            ),
            (Vesper, &[Fleck]),
            (Vale, &[Lune, Rime]),
            (Sienna, &[Crag]),
            (Viridian, &[Azure, Glace, Flint, Umber, Sulfur]),
        ] {
            for &child in children {
                assert_eq!(child.parent(), Some(parent));
            }
        }
        for b in Body::ALL {
            assert_eq!(Body::named(b.name()), Some(b));
            assert_eq!(Body::from_id(b as u8), Some(b));
            assert!(b.mu() > 0. && b.radius() > 0.);
            assert!(b.time_warp_altitudes().is_sorted());
            let mut outer = b.radius() + b.test_altitude();
            assert!(outer > b.clear_radius(100.));
            for &child in b.children() {
                assert_eq!(child.parent(), Some(b));
                assert!(child.orbit_radius() - child.soi() > outer, "{child:?}");
                outer = child.orbit_radius() + child.soi();
            }
            assert!(outer < b.soi(), "{b:?}");
            let mut f = vessel(b);
            assert!(f.time_warp_limit().0 >= 5.);
            assert!(!f.autopilot && !f.in_atmosphere());
            let h = b.test_altitude();
            assert!((f.center_altitude() - h).abs() < 0.001);
            f.step_to(35.);
            assert_eq!((f.status, f.body), (Status::Flying, b));
            assert!((f.center_altitude() - h).abs() < 0.001);
        }
    }

    #[test]
    fn vale_equator_and_lune_follow_the_planetary_plane_prograde() {
        let equator = Vec3::Y * Vale.radius();
        let pole = equator.cross(Vale.surface_velocity(equator)).normalized();
        // Sienna is a second zero-inclination planet. Check the actual
        // ephemerides, including velocity at a quarter turn from launch.
        for body in [Vale, Lune, Sienna] {
            for fraction in [0., 0.25, 0.5, 0.75] {
                let state = body.orbit(body.period() * fraction);
                let normal = state.r.cross(state.v).normalized();
                assert!((normal - pole).len() < 1e-12, "{body:?} {normal:?}");
            }
        }
    }

    #[test]
    fn moving_frames_keep_local_moon_offsets_and_velocity() {
        for b in Body::ALL {
            let Some(p) = b.parent() else { continue };
            let t = 321_000.;
            let diff = (b.position(t + 0.25) - b.position(t - 0.25)) * 2.;
            assert!((diff - b.velocity(t)).len() < 0.001, "{b:?}");
            let state = OrbitalState {
                primary: b,
                epoch: Epoch::new(321000, 0).unwrap(),
                position: Vec3::new(0.015, 100., 200.),
                velocity: Vec3::Z * 13.,
            };
            let parent = state.in_frame(p).unwrap();
            assert!((parent.position - state.position - b.orbit_offset(t)).len() < 0.001);
            let back = parent.in_frame(b).unwrap();
            assert!((back.position - state.position).len() < 0.0001);
            assert!((back.velocity - state.velocity).len() < 1e-9);
        }
    }

    #[test]
    fn forecast_and_flight_cross_every_sphere_both_ways() {
        for child in Body::ALL {
            let Some(parent) = child.parent() else {
                continue;
            };
            for (from, to, sign) in [(parent, child, -1.), (child, parent, 1.)] {
                let mut f = vessel(from);
                f.pos = child.position(0.) + Vec3::Z * (child.soi() - sign * 1000.);
                f.vel = child.velocity(0.) + Vec3::Z * (sign * 1000.);
                let mut map = Forecast::default();
                f.forecast_into(
                    &mut map,
                    &[Maneuver {
                        time: 2.,
                        ..Default::default()
                    }],
                );
                assert!(map.patches.len() >= 2, "{from:?} -> {to:?}");
                let out = map.samples[map.patches[0].samples.end - 1];
                let entry = map.samples[map.patches[1].samples.start];
                assert_eq!((out.body, entry.body), (from, to));
                assert_eq!(
                    (out.pos, out.vel, out.time),
                    (entry.pos, entry.vel, entry.time)
                );
                assert!((entry.time - 1.).abs() < 0.01, "{entry:?}");
                f.step_to(2.);
                assert_eq!(f.body, to, "{from:?} -> {to:?}");
                assert!(
                    (f.coast_epoch().unwrap() - entry.time).abs() < 1e-5,
                    "{from:?} -> {to:?}"
                );
            }
        }
    }

    #[test]
    fn distant_warp_floors_stop_inside_the_slower_band() {
        for (b, floor) in [(Niveus, 30_000.), (Azure, 120_000.), (Viridian, 200_000.)] {
            let mut f = vessel(b);
            f.pos = b.position(0.) + Vec3::Y * (b.radius() + floor + 100.);
            f.vel = b.velocity(0.) + (Vec3::X - Vec3::Y) * 100.;
            assert!(f.time_warp_limit().0 >= 100.);
            f.time_warp_to(2., 100.);
            assert!(f.time > 0.8 && f.time < 1.1, "{b:?} {}", f.time);
            assert!(f.time_warp_limit().0 < 100., "{b:?}");
        }
    }

    #[test]
    fn slow_escapes_show_the_parent_patch() {
        for b in [Vale, Viridian, Niveus] {
            let mut f = vessel(b);
            let r = b.radius() + b.test_altitude();
            f.pos = b.position(0.) + Vec3::Y * r;
            f.vel = b.velocity(0.) + Vec3::Z * (2. * b.mu() / r + 10_000.).sqrt();
            let mut path = Forecast::default();
            f.forecast_into(&mut path, &[]);
            assert!(path.patches.len() >= 2, "{b:?}");
            let start = path.samples[path.patches[1].samples.start];
            assert_eq!(start.body, Solis);
            assert!(((start.pos - b.position(start.time)).len() - b.soi()).abs() < 0.01);
        }
    }

    #[test]
    fn outer_stellar_orbit_closes_within_the_forecast_budget() {
        let mut f = vessel(Solis);
        let r = 80e9;
        f.pos = Solis.position(0.) + Vec3::Y * r;
        f.vel = Solis.velocity(0.) + Vec3::X * (Solis.mu() / r).sqrt();
        let mut path = Forecast::default();
        f.forecast_into(&mut path, &[]);
        assert!(path.closed, "{} samples", path.samples.len());
    }

    #[test]
    fn local_air_drives_pressure_drag_and_entry_warp_limits() {
        for (body, top, pressure) in [
            (Vesper, 90000., 5.),
            (Sienna, 50000., 0.066667),
            (Azure, 50000., 0.6),
            (Viridian, 200000., 15.),
            (Vale, 70000., 1.),
        ] {
            let mut f = vessel(body);
            let center = body.center(0.);
            let at = |height| Vec3::Y * (body.radius() + height);
            f.pos = center.r + at(0.);
            assert!((f.pressure_atm() - pressure).abs() < 1e-6);
            f.pos = center.r + at(top * 0.1);
            f.vel = center.v + body.surface_velocity(at(top * 0.1)) + Vec3::X * 120.;
            let data = f.air_data().unwrap();
            assert!((data.speed - 120.).abs() < 1e-6);
            assert!(data.density > 0. && f.aerodynamic_loads().any(|l| l.drag.len() > 0.));
            f.pos = center.r + at(top + 20.);
            f.vel = center.v - Vec3::Y * 100.;
            assert!(!f.in_atmosphere() && f.air_data().is_none());
            f.time_warp_to(2., 5.);
            assert!(f.in_atmosphere() && f.time < 0.21, "{body:?} {}", f.time);
            assert_eq!(f.time_warp_limit().0, 1.);
        }
    }

    #[test]
    fn ocean_buoyancy_and_absence_of_solid_support_on_gas_giants() {
        let mut craft = Craft::empty();
        craft.insert(crate::craft::Part::Capsule, 0).unwrap();
        for b in [Vesper, Azure, Viridian] {
            let mut f = Flight::try_new(&craft).unwrap();
            f.orbit_test_at(b);
            let up = (0..72)
                .map(|i| Vec3::Y.rotated(Vec3::Z, TAU * i as f64 / 72.))
                .find(|&up| !b.is_solid() || f.terrain().sample(b, up, 0.).material < -50.)
                .unwrap();
            let r = up * (b.radius() + 0.1);
            f.pos = b.position(0.) + r;
            f.vel = b.velocity(0.) + b.surface_velocity(r) - up;
            f.step(1. / 60.);
            if b.is_solid() {
                let wet = f.immersion().unwrap();
                assert!(wet.depth > 50. && wet.buoyancy > 0.);
            } else {
                assert_eq!(f.status, Status::Crashed);
                assert!(f.immersion().is_none());
            }
        }
    }
}
