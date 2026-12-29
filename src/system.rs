//! Circular ephemerides in common inertial axes. Each orbit and its sphere
//! are relative to the parent. Only published world poses are Earth-relative.
use super::{State, SurfaceRotation, TAU, Vec3, guidance, phase};
use crate::epoch::Epoch;
use Body::*;

use SurfaceKind::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TerrainStyle {
    Earth,
    Moon,
    Sun,
    Mercury,
    Venus,
    Phobos,
    Enceladus,
    Mars,
    Deimos,
    Ceres,
    Jupiter,
    Titan,
    Europa,
    Ganymede,
    Callisto,
    Io,
    Pluto,
    Saturn,
    Uranus,
    Neptune,
}

enum SurfaceKind {
    Rock,
    Ocean,
    Gas { limit_atm: f64 },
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
    warp_km: [f64; super::TIME_WARP_RATES.len() - 1],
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
// Inclinations use the common XY plane of Earth's equator and solar orbit.
// Positive spin is prograde about -Z in rad/s. Zero locks to the orbital rate.
// JPL mean radii and GM (km³/s² × 1e9 → m³/s²). See design/worlds.md.
// Laplace spheres use a (GM / GM_parent)^0.4, rounded to metres, with
// an 85 km play area for the two small moons inside Mars's deep well.
// Reserve 1M× for twice the 100k× altitude, leaving a slower approach
// band. Phobos and Deimos instead split the remaining altitude to the
// sphere boundary (rounded to km) so both rates remain reachable.
#[rustfmt::skip]
system! {
    Earth {
        parent: Some(Sun), orbit: orbit(149597.8707, 924646.789, 2.493, 0.), spin: TAU / 86164.0905,
        radius_km: 6371.0084, mu: 398600.435507e9, air: air(150., 1., 8434., 288.15),
        surface: Ocean, style: TerrainStyle::Earth, seed: 1000, color: [ 84,171,238],
        warp_km: [0.,0.,0.,200.,240.,480.,600.,1200.],
    }
    Moon {
        parent: Some(Earth), orbit: orbit(384.4, 66182.923, guidance::PHASE, 0.), spin: 0.,
        radius_km: 1737.4, mu: 4902.800118e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Moon, seed: 1100, color: [194,198,211],
        warp_km: [5.,5.,10.,25.,50.,100.,200.,400.],
    }
    Sun {
        parent: None, orbit: orbit(0.0, f64::INFINITY, 0., 0.), spin: TAU / 2192832.,
        radius_km: 695700., mu: 132712440041.27942e9, air: air(600.,0.16,48000.,5600.),
        surface: Gas { limit_atm: 0.12 }, style: TerrainStyle::Sun, seed: 1200, color: [255,210,115],
        warp_km: [600.,600.,1000.,2000.,4000.,8000.,16000.,32000.],
    }
    Mercury {
        parent: Some(Sun), orbit: orbit(57909.05, 112409.32, 0.7, 0.122), spin: TAU / 5067031.,
        radius_km: 2439.4, mu: 22031.86855e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Mercury, seed: 1300, color: [183,165,147],
        warp_km: [10.,10.,30.,50.,100.,200.,300.,600.],
    }
    Venus {
        parent: Some(Sun), orbit: orbit(108208.0, 616272.033, 4.65, 0.059), spin: -TAU / 20996798.,
        radius_km: 6051.8, mu: 324858.592e9, air: air(110.,90.,10500.,730.),
        surface: Rock, style: TerrainStyle::Venus, seed: 1400, color: [246,196,118],
        warp_km: [0.,0.,0.,120.,240.,480.,600.,1200.],
    }
    Phobos {
        parent: Some(Mars), orbit: orbit(9.376, 85.0, 0.95, 0.019), spin: 0.,
        radius_km: 11.08, mu: 0.0007087e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Phobos, seed: 1500, color: [190,160,129],
        warp_km: [8.,8.,8.,20.,40.,60.,70.,72.],
    }
    Enceladus {
        parent: Some(Saturn), orbit: orbit(238.4, 488.529, 1.2, 0.466), spin: 0.,
        radius_km: 252.1, mu: 7.2103667e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Enceladus, seed: 1600, color: [191,235,244],
        warp_km: [3.,3.,6.,12.,24.,48.,60.,120.],
    }
    Mars {
        parent: Some(Sun), orbit: orbit(227939.2, 577227.481, 3.4, 0.032), spin: TAU / 88642.68,
        radius_km: 3389.5, mu: 42828.37362e9, air: air(50.,0.006,6800.,214.),
        surface: Rock, style: TerrainStyle::Mars, seed: 1700, color: [226,109,69],
        warp_km: [50.,50.,60.,100.,300.,600.,800.,1600.],
    }
    Deimos {
        parent: Some(Mars), orbit: orbit(23.463, 85.0, 5.1, 0.031), spin: 0.,
        radius_km: 6.2, mu: 0.0000962e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Deimos, seed: 1800, color: [149,143,142],
        warp_km: [5.,5.,10.,25.,50.,60.,70.,74.],
    }
    Ceres {
        parent: Some(Sun), orbit: orbit(413690.0, 76952.06, 5.67, 0.185), spin: TAU / 32667.,
        radius_km: 469.7, mu: 62.628888644e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Ceres, seed: 1900, color: [173,168,159],
        warp_km: [10.,10.,30.,50.,100.,200.,300.,600.],
    }
    Jupiter {
        parent: Some(Sun), orbit: orbit(778570.0, 48219776.23, 1.38, 0.023), spin: TAU / 35730.,
        radius_km: 69911., mu: 126686531.9e9, air: air(200.,15.,16000.,200.),
        surface: Gas { limit_atm: 8. }, style: TerrainStyle::Jupiter, seed: 2000, color: [221,174,133],
        warp_km: [200.,200.,200.,200.,300.,600.,1200.,2400.],
    }
    Titan {
        parent: Some(Saturn), orbit: orbit(1221.9, 43322.299, 0.42, 0.471), spin: 0.,
        radius_km: 2574.76, mu: 8978.1371e9, air: air(90.,1.45,9500.,94.),
        surface: Ocean, style: TerrainStyle::Titan, seed: 2100, color: [219,154,76],
        warp_km: [30.,30.,60.,120.,240.,480.,600.,1200.],
    }
    Europa {
        parent: Some(Jupiter), orbit: orbit(671.1, 9725.282, 2.23, 0.008), spin: 0.,
        radius_km: 1560.8, mu: 3202.7121e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Europa, seed: 2200, color: [211,218,223],
        warp_km: [24.5,24.5,24.5,40.,60.,80.,100.,200.],
    }
    Ganymede {
        parent: Some(Jupiter), orbit: orbit(1070.4, 24349.742, 4.49, 0.003), spin: 0.,
        radius_km: 2631.2, mu: 9887.83275e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Ganymede, seed: 2300, color: [192,181,156],
        warp_km: [30.,30.,60.,120.,240.,480.,600.,1200.],
    }
    Callisto {
        parent: Some(Jupiter), orbit: orbit(1882.7, 37680.91, 5.5, 0.003), spin: 0.,
        radius_km: 2410.3, mu: 7179.2834e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Callisto, seed: 2400, color: [163,120,93],
        warp_km: [24.5,24.5,24.5,40.,60.,80.,100.,200.],
    }
    Io {
        parent: Some(Jupiter), orbit: orbit(421.8, 7836.289, 1.2, 0.001), spin: 0.,
        radius_km: 1821.49, mu: 5959.91547e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Io, seed: 2500, color: [232,197,83],
        warp_km: [5.,5.,5.,8.,12.,30.,90.,180.],
    }
    Pluto {
        parent: Some(Sun), orbit: orbit(5906380.0, 3146931.604, 3.87, 0.299), spin: -TAU / 551856.,
        radius_km: 1188.3, mu: 869.61381776e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Pluto, seed: 2600, color: [223,204,185],
        warp_km: [4.,4.,20.,30.,40.,70.,150.,300.],
    }
    Saturn {
        parent: Some(Sun), orbit: orbit(1433530.0, 54807601.125, 0.89, 0.043), spin: TAU / 38362.,
        radius_km: 58232., mu: 37931206.234e9, air: air(230.,16.,19500.,148.),
        surface: Gas { limit_atm: 8. }, style: TerrainStyle::Saturn, seed: 2700, color: [238,210,154],
        warp_km: [230.,230.,230.,230.,400.,600.,1200.,2400.],
    }
    Uranus {
        parent: Some(Sun), orbit: orbit(2872460.0, 51793978.354, 4.2, 0.013), spin: -TAU / 62064.,
        radius_km: 25362., mu: 5793951.257e9, air: air(180.,12.,13800.,90.),
        surface: Gas { limit_atm: 6. }, style: TerrainStyle::Uranus, seed: 2800, color: [147,223,227],
        warp_km: [180.,180.,180.,220.,320.,480.,960.,1920.],
    }
    Neptune {
        parent: Some(Sun), orbit: orbit(4495060.0, 86590225.067, 5.3, 0.031), spin: TAU / 57996.,
        radius_km: 24622., mu: 6835103.145e9, air: air(185.,14.,14800.,86.),
        surface: Gas { limit_atm: 7. }, style: TerrainStyle::Neptune, seed: 2900, color: [80,132,239],
        warp_km: [185.,185.,185.,220.,320.,480.,960.,1920.],
    }
    Vesta {
        parent: Some(Sun), orbit: orbit(353350.0, 39277.215, 3.16, 0.124), spin: TAU / 19231.,
        radius_km: 262.7, mu: 17.288232879e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Callisto, seed: 3000, color: [172,149,123],
        warp_km: [5.,5.,10.,20.,40.,60.,100.,200.],
    }
    Iapetus {
        parent: Some(Saturn), orbit: orbit(3561.7, 22515.172, 0.39, 0.27), spin: 0.,
        radius_km: 734.3, mu: 120.51511e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Ganymede, seed: 3100, color: [168,155,143],
        warp_km: [5.,5.,10.,20.,40.,60.,100.,200.],
    }
    Miranda {
        parent: Some(Uranus), orbit: orbit(129.9, 458.994, 0.7, 1.63), spin: 0.,
        radius_km: 235.8, mu: 4.3e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Ceres, seed: 3200, color: [173,166,165],
        warp_km: [5.,5.,10.,20.,40.,60.,100.,200.],
    }
    Titania {
        parent: Some(Uranus), orbit: orbit(436.3, 7532.325, 1.76, 1.707), spin: 0.,
        radius_km: 788.9, mu: 226.9e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Europa, seed: 3300, color: [193,195,200],
        warp_km: [5.,5.,10.,20.,40.,60.,100.,200.],
    }
    Triton {
        parent: Some(Neptune), orbit: orbit(354.76, 11967.079, 1.35, 2.74), spin: -TAU / 507773.,
        radius_km: 1352.6, mu: 1428.49546e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Pluto, seed: 3400, color: [207,190,193],
        warp_km: [5.,5.,10.,20.,40.,60.,100.,200.],
    }
    Charon {
        parent: Some(Pluto), orbit: orbit(19.596, 8447.399, 2.4, 1.96), spin: 0.,
        radius_km: 606.0, mu: 106.1e9, air: VACUUM,
        surface: Rock, style: TerrainStyle::Ganymede, seed: 3500, color: [148,141,136],
        warp_km: [5.,5.,10.,20.,40.,60.,100.,200.],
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
    /// The dynamics use the measured GM directly, retaining its higher
    /// precision. Only convert to kg when reporting the physical mass.
    pub const fn mass_kg(self) -> f64 {
        self.mu() / 6.67430e-11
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
        self.pressure_limit_atm().is_none()
    }
    /// Terminal static pressure for a vehicle in a bottomless atmosphere.
    /// The reference radius sets the cloud deck, never a contact surface.
    pub fn pressure_limit_atm(self) -> Option<f64> {
        match self.data().surface {
            Gas { limit_atm } => Some(limit_atm),
            Rock | Ocean => None,
        }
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
    /// Automatic speed switch heights in metres (Surface on descent, Orbit
    /// on ascent). Real Solar System's Earth.cfg overrides the defaults in
    /// NavballSwitchAltitude.cfg to bracket the 100 km Kármán line.
    pub(super) fn navball_altitudes(self) -> (f64, f64) {
        if self == Earth {
            return (self.radius() * 0.0153822006, self.radius() * 0.0160100455);
        }
        let high = if self.atmosphere() > 0. {
            self.atmosphere() * 0.8
        } else {
            (self.radius() * 0.01).max(1000.)
        };
        (high * 0.95, high)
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
        self.relative_state(Earth, t)
    }
    pub fn position(self, t: f64) -> Vec3 {
        self.center(t).r
    }
    pub fn velocity(self, t: f64) -> Vec3 {
        self.center(t).v
    }

    // Bound the error of a round trip through Earth-relative coordinates.
    // Close to home keep the tighter tolerances used for grazing paths.
    pub(super) fn edge_tolerance(self) -> f64 {
        (4. * f64::EPSILON * TREE.extent[self as usize]).max(1e-7)
    }

    pub(super) fn center_acceleration(self) -> f64 {
        let mut acceleration = 0.;
        self.relative(Earth, |b| {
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
            children: [Sun; COUNT - 1],
            depth: [0; COUNT],
            extent: [0.; COUNT],
            order: [Sun; COUNT],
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
        assert!(Sun.parent().is_none() && n == COUNT - 1);
        assert!(tree.visit(Sun, 0, 0) == COUNT);
        tree
    }
    const fn visit(&mut self, b: Body, depth: usize, mut next: usize) -> usize {
        self.depth[b as usize] = depth;
        self.extent[b as usize] = match b {
            Earth => 0.,
            Sun => Earth.orbit_radius(),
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
    fn worlds_have_physical_radii_masses_and_orbital_speeds() {
        // Rounded independent physical values catch accidental use of a
        // family GM, a diameter or a gameplay scale in the flight model.
        for (body, kilometres, kg) in [
            (Sun, 695_700., 1.9884e30),
            (Mercury, 2439.4, 3.301e23),
            (Venus, 6051.8, 4.867e24),
            (Earth, 6371.0084, 5.9722e24),
            (Moon, 1737.4, 7.346e22),
            (Mars, 3389.5, 6.417e23),
            (Jupiter, 69911., 1.8981e27),
            (Saturn, 58232., 5.683e26),
            (Uranus, 25362., 8.681e25),
            (Neptune, 24622., 1.024e26),
            (Pluto, 1188.3, 1.303e22),
        ] {
            assert_eq!(body.radius(), kilometres * 1000.);
            assert!((body.mass_kg() / kg - 1.).abs() < 0.001, "{body:?}");
        }
        assert_eq!(Moon.orbit_radius(), 384_400_000.);
        assert_eq!(Earth.orbit_radius(), 149_597_870_700.);
        assert!((Earth.mu() / (Earth.radius() + 100_000.)).sqrt().round() == 7848.);
        assert!((1.62..1.63).contains(&(Moon.mu() / Moon.radius().powi(2))));
        assert!((27. ..28.).contains(&(Moon.period() / 86400.)));
    }

    #[test]
    fn catalog_has_disjoint_nested_spheres_and_safe_test_orbits() {
        for (parent, children) in [
            (
                Sun,
                &[
                    Mercury, Venus, Earth, Mars, Vesta, Ceres, Jupiter, Saturn, Uranus, Neptune,
                    Pluto,
                ][..],
            ),
            (Earth, &[Moon]),
            (Mars, &[Phobos, Deimos]),
            (Jupiter, &[Io, Europa, Ganymede, Callisto]),
            (Saturn, &[Enceladus, Titan, Iapetus]),
            (Uranus, &[Miranda, Titania]),
            (Neptune, &[Triton]),
            (Pluto, &[Charon]),
        ] {
            assert_eq!(parent.children(), children);
        }
        for b in Body::ALL {
            assert_eq!(Body::named(b.name()), Some(b));
            assert_eq!(Body::from_id(b as u8), Some(b));
            assert!(b.mu() > 0. && b.radius() > 0.);
            let bands = b.time_warp_altitudes();
            assert!(bands.is_sorted());
            assert!(
                bands[8] > bands[7] && b.radius() + bands[8] < b.soi(),
                "{b:?}"
            );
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
            assert!(f.orbital_reference(), "{b:?} test orbit");
            let h = b.test_altitude();
            assert!((f.center_altitude() - h).abs() < 0.001);
            f.step_to(35.);
            assert_eq!((f.status, f.body), (Status::Flying, b));
            assert!((f.center_altitude() - h).abs() < 0.001);
        }
    }

    #[test]
    fn earth_equator_and_moon_follow_the_planetary_plane_prograde() {
        let equator = Vec3::Y * Earth.radius();
        let pole = equator.cross(Earth.surface_velocity(equator)).normalized();
        for body in [Earth, Moon] {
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
            let dt = if b.edge_tolerance() > 0.0005 {
                5.
            } else {
                0.25
            };
            let diff = (b.position(t + dt) - b.position(t - dt)) * (0.5 / dt);
            assert!((diff - b.velocity(t)).len() < 0.001, "{b:?}");
            let state = OrbitalState {
                primary: b,
                epoch: Epoch::new(321000, 0).unwrap(),
                position: Vec3::new(0.015, 100., 200.),
                velocity: Vec3::Z * 13.,
            };
            let parent = state.in_frame(p).unwrap();
            assert!(
                (parent.position - state.position - b.orbit_offset(t)).len()
                    < 0.001_f64.max(b.edge_tolerance())
            );
            let back = parent.in_frame(b).unwrap();
            assert!((back.position - state.position).len() < 0.0001_f64.max(b.edge_tolerance()));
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
        for (b, floor) in [(Pluto, 30_000.), (Titan, 120_000.), (Jupiter, 200_000.)] {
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
        for b in [Earth, Jupiter, Pluto] {
            let mut f = vessel(b);
            let r = b.radius() + b.test_altitude();
            f.pos = b.position(0.) + Vec3::Y * r;
            f.vel = b.velocity(0.) + Vec3::Z * (2. * b.mu() / r + 10_000.).sqrt();
            let mut path = Forecast::default();
            f.forecast_into(&mut path, &[]);
            assert!(path.patches.len() >= 2, "{b:?}");
            let start = path.samples[path.patches[1].samples.start];
            assert_eq!(start.body, Sun);
            assert!(((start.pos - b.position(start.time)).len() - b.soi()).abs() < 0.01);
        }
    }

    #[test]
    fn outer_stellar_orbit_closes_within_the_forecast_budget() {
        let mut f = vessel(Sun);
        let r = 80e9;
        f.pos = Sun.position(0.) + Vec3::Y * r;
        f.vel = Sun.velocity(0.) + Vec3::X * (Sun.mu() / r).sqrt();
        let mut path = Forecast::default();
        f.forecast_into(&mut path, &[]);
        assert!(path.closed, "{} samples", path.samples.len());
    }

    #[test]
    fn local_air_drives_pressure_drag_and_entry_warp_limits() {
        for (body, top, pressure) in [
            (Venus, 110000., 90.),
            (Mars, 50000., 0.006),
            (Titan, 90000., 1.45),
            (Jupiter, 200000., 15.),
            (Earth, 150000., 1.),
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

    fn inbound(body: Body, part: crate::craft::Part) -> Flight {
        let limit = body.pressure_limit_atm().unwrap();
        let mut craft = Craft::empty();
        craft.insert(part, 0).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test_at(body);
        let (mut low, mut high) = (0., body.atmosphere());
        for _ in 0..60 {
            let h = (low + high) / 2.;
            if body.pressure_at_altitude(h) > limit {
                low = h;
            } else {
                high = h;
            }
        }
        let r = Vec3::Y * (body.radius() + high + 0.25);
        f.pos = body.position(0.) + r;
        f.vel = body.velocity(0.) + body.surface_velocity(r) - Vec3::Y * 50.;
        f
    }

    #[test]
    fn pressure_limit_matches_preview_and_leaves_no_live_hardware() {
        use crate::craft::Part;
        assert!(Venus.pressure_at_altitude(0.) > 8. && Venus.pressure_limit_atm().is_none());
        for b in [Jupiter, Saturn, Uranus, Neptune, Sun] {
            let mut f = inbound(b, Part::Capsule);
            let limit = b.pressure_limit_atm().unwrap();
            let mut forecast = Forecast::default();
            f.forecast_into(&mut forecast, &[]);
            let predicted = forecast.impact.unwrap();
            assert!(f.pressure_atm() < limit && !f.pressure_loss());
            f.step_to(0.25);
            assert!(f.time > 0. && f.time < 0.01, "{b:?} {}", f.time);
            assert!(f.pressure_loss() && f.center_altitude() > 1000.);
            assert!((predicted.time - f.time).abs() < 1e-5, "{b:?}");
            assert!((f.pressure_atm() - limit).abs() < 1e-6);
            assert!(f.impact_damage().iter().all(|&d| d == 100));
            assert!(f.immersion().is_none() && !f.stage());
            let last = f.time;
            f.step_to(1.);
            assert!(f.time > last && f.pressure_loss());
            assert_eq!(
                f.events()
                    .iter()
                    .filter(|e| matches!(e.cue, super::super::Cue::Fracture))
                    .count(),
                1
            );
        }
    }

    #[test]
    fn pressure_loss_retires_debris_remapping_the_surviving_target() {
        use crate::{craft::Part, flight::debris::release_whole};
        let mut f = vessel(Earth);
        let mut tank = inbound(Saturn, Part::Tank);
        f.debris.push(release_whole(&tank));
        f.debris.push(release_whole(&vessel(Moon)));
        f.target = Some(super::super::TargetSlot::Debris(1));
        f.step_to(0.05);
        assert_eq!(f.debris.len(), 1);
        assert_eq!(f.target().unwrap().body, Moon);
        tank.step_to(0.05);
        assert!(tank.pressure_loss());
        assert_eq!(tank.propellants(0), Some([0.; 3]));
    }

    #[test]
    fn ocean_buoyancy_and_absence_of_solid_support_on_gas_giants() {
        let mut craft = Craft::empty();
        craft.insert(crate::craft::Part::Capsule, 0).unwrap();
        for b in [Earth, Titan, Jupiter, Saturn, Uranus, Neptune] {
            let mut f = Flight::try_new(&craft).unwrap();
            f.orbit_test_at(b);
            // Gulf of Guinea and a northern Titan basin (79° N, 112° E).
            let up = match b {
                Earth => Vec3::Y.rotated(Vec3::Z, 5_f64.to_radians()),
                Titan => Vec3::Y
                    .rotated(Vec3::X, -79_f64.to_radians())
                    .rotated(Vec3::Z, -112_f64.to_radians()),
                _ => Vec3::Y,
            };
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
