//! Read-only, planet-fixed DEMs. See content/terrain/README.md for the
//! offline projection, spherical filters and little-endian pyramid layout.
use super::{Body, Vec3, smooth};
use std::f64::consts::TAU;

mod landing;
mod titan;
pub(super) use landing::lunar;
pub use landing::{Tile as SurveyTile, lunar_surveys};
pub(super) use titan::bed as titan_bed;
pub use titan::{Shorelines, TITAN_SHORES};

/// The immutable, north-up grid before procedural detail and edits.
/// Each 2:1 level halves the dimensions, from `width` down to eight.
pub struct Atlas {
    pub width: usize,
    /// Metres per signed little-endian sample.
    pub scale: f64,
    pub heights: &'static [[u8; 2]],
    /// Empty for global coverage. Otherwise one byte per premultiplied height.
    pub coverage: &'static [u8],
    bounds: (f64, f64),
}

impl Atlas {
    // Build inputs shared by headless, desktop and mobile. A malformed
    // header or a truncated pyramid fails at compile time.
    const fn new(data: &'static [u8], low: f64, high: f64) -> Self {
        let (header, payload) = data.split_at(12);
        assert!(matches!(header, [b'D', b'E', b'M', 1, _, _, 0..=1, 0, ..]));
        let width = u16::from_le_bytes([header[4], header[5]]) as usize;
        assert!(width.is_power_of_two() && width >= 8 && width <= 8192);
        let scale = f32::from_le_bytes([header[8], header[9], header[10], header[11]]);
        assert!(scale > 0. && scale.is_finite() && scale.to_bits() & 0x7f_ffff == 0);
        let count = 2 * (width * width - 16) / 3;
        assert!(payload.len() == (2 + header[6] as usize) * count);
        let (heights, coverage) = payload.split_at(2 * count);
        Self {
            width,
            scale: scale as f64,
            heights: heights.as_chunks().0,
            coverage,
            bounds: (low, high),
        }
    }
}

// Signed terrain limits in metres enclose the whole source range with room
// for interpolation, weathering and edits. Keep the same hard clamps in the
// final sample and all broad-phase tests, including on the irregular moons.
/// Source data for terrain sampling and derived display maps.
pub fn atlas(body: Body) -> Option<&'static Atlas> {
    macro_rules! map {
        ($name:literal, $low:expr, $high:expr) => {{
            static MAP: Atlas = Atlas::new(
                include_bytes!(concat!("../../content/terrain/", $name, ".dem")),
                $low,
                $high,
            );
            &MAP
        }};
    }
    use Body::*;
    Some(match body {
        Earth => map!("earth", -12000., 8000.),
        Moon => map!("moon", -12000., 13000.),
        Mercury => map!("mercury", -7500., 6500.),
        Venus => map!("venus", -5000., 12500.),
        Mars => map!("mars", -11000., 24000.),
        Phobos => map!("phobos", -3500., 3300.),
        Deimos => map!("deimos", -2600., 3000.),
        Ceres => map!("ceres", -30000., 20000.),
        Vesta => map!("vesta", -54000., 34000.),
        Io => map!("io", -12000., 26000.),
        Europa => map!("europa", -4500., 4500.),
        Ganymede => map!("ganymede", -4000., 4000.),
        Callisto => map!("callisto", -4000., 4000.),
        Enceladus => map!("enceladus", -7000., 7500.),
        Titan => map!("titan", -3000., 3000.),
        Iapetus => map!("iapetus", -26000., 29000.),
        Miranda => map!("miranda", -6500., 6500.),
        Titania => map!("titania", -9500., 9500.),
        Triton => map!("triton", -3500., 3500.),
        Pluto => map!("pluto", -6500., 8000.),
        Charon => map!("charon", -16500., 9500.),
        Sun | Jupiter | Saturn | Uranus | Neptune => return None,
    })
}

impl Body {
    /// Hard bounds on radial displacement, in metres relative to the mean
    /// radius. The ocean surface, seabed and local edits all fit this shell.
    pub fn terrain_bounds(self) -> (f64, f64) {
        match atlas(self) {
            Some(a) => a.bounds,
            None => (0., 0.),
        }
    }

    pub(super) fn limit_height(self, height: f64) -> f64 {
        let (low, high) = self.terrain_bounds();
        height.clamp(low, high)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Elevation {
    /// Includes the observed fraction of a partially covered texel.
    pub metres: f64,
    pub missing: f64,
}

// Interpolating cubic with a common centered derivative on each shared
// edge. Use a reflected row past the constant polar row to reach it flat.
#[inline]
fn cubic([a, b, c, d]: [f64; 4], t: f64) -> f64 {
    b + 0.5 * t * (c - a + t * (2. * a - 5. * b + 4. * c - d + t * (3. * (b - c) + d - a)))
}

// +Y is the prime meridian at launch, +X points east, -Z north.
fn angles(unit: Vec3) -> (f64, f64) {
    (unit.x.atan2(unit.y), -unit.z.clamp(-1., 1.).asin())
}

// A dyadic patch step is 4/pi times a global mip interval. Leave that
// range on one level. Blend smoothly for arbitrary sample spacing.
#[inline]
fn level(full: usize, last: usize, ratio: f64) -> (usize, f64) {
    if ratio <= 4. / 3. {
        return (full, 0.);
    }
    let index = (ratio.to_bits() >> 52) as u32 - 1023;
    let width = full >> index.min(full.ilog2() - last.ilog2());
    let phase = ratio * (width as f64 / full as f64);
    let blend = if width == last || phase <= 4. / 3. {
        0.
    } else {
        smooth(4. / 3., 2., phase)
    };
    (width, blend)
}

impl Atlas {
    #[inline]
    fn sample_level(&self, width: usize, u: f64, v: f64) -> Elevation {
        let offset = 2 * (self.width * self.width - width * width) / 3;
        let last = width / 2 - 1;
        let x = u * width as f64 + (width as f64 - 0.5);
        let y = (v * width as f64 - 0.5).clamp(0., last as f64);
        let i = x as usize;
        let j = (y as usize).min(last - 1);
        let dx = x - i as f64;
        let dy = y - j as f64;
        let columns = [i - 1, i, i + 1, i + 2].map(|x| x & (width - 1));
        let rows =
            [j.abs_diff(1), j, j + 1, last - last.abs_diff(j + 2)].map(|r| offset + r * width);
        let h = rows.map(|r| {
            cubic(
                columns.map(|c| i16::from_le_bytes(self.heights[r + c]) as f64),
                dx,
            )
        });
        let missing = if self.coverage.is_empty() {
            0.
        } else {
            let mask = rows.map(|r| cubic(columns.map(|c| self.coverage[r + c] as f64), dx));
            1. - (cubic(mask, dy) / 255.).clamp(0., 1.)
        };
        Elevation {
            metres: cubic(h, dy) * self.scale,
            missing,
        }
    }

    fn sample(&self, unit: Vec3, angular_spacing: f64) -> Elevation {
        let (east, north) = angles(unit);
        self.sample_at(east, north, angular_spacing)
    }

    fn sample_at(&self, east: f64, north: f64, angular_spacing: f64) -> Elevation {
        // Pixel centers are half a texel inside the equirectangular edges.
        let u = 0.5 + east / TAU;
        let v = 0.25 - north / TAU;
        let ratio = angular_spacing * (self.width as f64 / TAU);
        let (width, t) = level(self.width, 8, ratio);
        let a = self.sample_level(width, u, v);
        if t == 0. {
            return a;
        }
        let b = self.sample_level(width / 2, u, v);
        Elevation {
            metres: a.metres + (b.metres - a.metres) * t,
            missing: a.missing + (b.missing - a.missing) * t,
        }
    }
}

pub(super) fn sample(body: Body, unit: Vec3, spacing: f64) -> Elevation {
    atlas(body)
        .expect("solid body")
        .sample(unit, spacing / body.radius())
}

pub(super) fn cell_metres(body: Body) -> f64 {
    TAU * body.radius() / atlas(body).expect("solid body").width as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(lat: f64, east: f64) -> Vec3 {
        let (s, c) = lat.to_radians().sin_cos();
        let (e, n) = east.to_radians().sin_cos();
        Vec3::new(e * c, n * c, -s)
    }

    #[test]
    fn ganymede_stereo_reaches_the_rotating_contact_surface_and_mesh() {
        let body = Body::Ganymede;
        let mut terrain = crate::terrain::Terrain::default();
        for fixed in [site(11.074, -27.246), site(0.527, 1.582)] {
            // At the native grid spacing weathering and small impacts
            // have faded out. Contact retains the full local detail.
            let cell = cell_metres(body);
            let grid = sample(body, fixed, cell);
            assert_eq!(terrain.mesh_sample(body, fixed, cell).height, grid.metres);
            let time = 127_000.;
            let up = body.rotation().carry(fixed, time);
            let floor = terrain.mesh_sample(body, fixed, 1.).floor(body);
            assert!((terrain.height(body, up, time) - floor).abs() < 1e-6);
            terrain.excavate(body, fixed, 16., 2.).unwrap();
            let cut = terrain.survey(body, up, time);
            assert!((cut.surface.floor(body) - (floor - 2.)).abs() < 1e-6);
            assert_eq!(terrain.mesh_sample(body, fixed, 1.).height, floor - 2.);
            assert_eq!(sample(body, fixed, cell).metres, grid.metres);
        }
    }

    #[test]
    fn every_solid_world_has_one_bounded_pyramid() {
        for body in Body::ALL {
            let Some(map) = atlas(body) else {
                assert!(!body.is_solid());
                assert_eq!(body.terrain_bounds(), (0., 0.));
                continue;
            };
            assert!(body.is_solid());
            let (low, high) = body.terrain_bounds();
            assert!(body.radius() + low > 0. && low < 0. && high > 0.);
            for &sample in map.heights {
                let h = i16::from_le_bytes(sample) as f64 * map.scale;
                assert!((low..=high).contains(&h), "{body:?} raw {h} m");
            }
            // Check the first, interior and final texels at all levels
            // against a sequential decoder independent of the offset formula.
            let (mut width, mut base) = (map.width, 0);
            while width >= 8 {
                let count = width * width / 2;
                for k in [0, count / 3, count - 1] {
                    let u = (k % width) as f64 + 0.5;
                    let v = (k / width) as f64 + 0.5;
                    let value = map.sample_level(width, u / width as f64, v / width as f64);
                    assert_eq!(
                        value.metres,
                        i16::from_le_bytes(map.heights[base + k]) as f64 * map.scale
                    );
                    let mask = map.coverage.get(base + k).copied().unwrap_or(255);
                    assert_eq!(value.missing, 1. - f64::from(mask) / 255.);
                }
                base += count;
                width /= 2;
            }
            assert_eq!(base, map.heights.len());
        }
    }

    #[test]
    fn signed_landmarks_are_north_up_and_east_positive() {
        use Body::*;
        for (body, lat, lon, low, high) in [
            (Earth, 11.35, 142.2, -11000., -8000.), // Mariana Trench
            (Moon, 0.67, 23.47, -2300., -1500.),    // Apollo 11
            (Mars, 18.65, -133.8, 18500., 22000.),  // Olympus Mons
            (Venus, 64.75, 3.25, 8900., 11000.),    // Maxwell Montes
            (Io, -10., 88.77, 12000., 16500.),      // Boösaule Montes
            (Iapetus, 29., -90., -8600., -7500.),   // Falsaron
            (Iapetus, 1.2, -95., 6700., 8000.),     // surveyed ridge
            (Iapetus, 0., -130., 12000., 14500.),   // fallback ridge
            (Titan, 79., 112., -1200., -1000.),
            // JunoCam stereo at the central pit of Tros and the large dome.
            (Ganymede, 11.074, -27.246, -1360., -1170.),
            (Ganymede, 0.527, 1.582, 1800., 2300.),
            (Vesta, 0., 0., 26000., 29000.),
            (Mercury, 27.66, 57.37, -5500., -4600.), // Rachmaninoff
        ] {
            let here = sample(body, site(lat, lon), 0.);
            assert!((low..high).contains(&here.metres), "{body:?} {here:?}");
            assert!(here.missing < 0.01);
        }
        let covered = sample(Miranda, site(-45., -80.), 0.);
        let gap = sample(Miranda, site(75., -80.), 0.);
        assert!(covered.missing < 0.01 && covered.metres > 1900.);
        assert_eq!((gap.metres, gap.missing), (0., 1.));
    }

    #[test]
    fn iapetus_contact_adds_the_reference_figure_once() {
        let body = Body::Iapetus;
        let terrain = crate::terrain::Terrain::default();
        for (lat, lon) in [(29., -90.), (1.2, -95.), (0., -130.), (85., 120.)] {
            let up = site(lat, lon);
            let radius = ((1. - up.z * up.z) / 745700_f64.powi(2)
                + up.z * up.z / 712100_f64.powi(2))
            .sqrt()
            .recip();
            let relief = sample(body, up, 0.).metres;
            let contact = terrain.height(body, up, 0.);
            let detail = contact + body.radius() - radius - relief;
            assert!(detail.abs() < 600., "at {lat}, {lon} got {detail} m");
            assert_eq!(terrain.mesh_sample(body, up, 1.).height, contact);
        }
    }

    #[test]
    fn meridian_poles_and_mip_transitions_are_continuous() {
        for body in Body::ALL {
            let Some(map) = atlas(body) else { continue };
            let check = |a: Elevation, b: Elevation| {
                assert!((a.metres - b.metres).abs() < 0.0001, "{body:?} {a:?} {b:?}");
                assert!((a.missing - b.missing).abs() < 1e-7);
            };
            let mut pixel = TAU / map.width as f64;
            while pixel <= TAU / 8. {
                for latitude in [-80., -24., 0., 45., 88.] {
                    let left = site(latitude, 180. - 1e-10);
                    let right = site(latitude, -180. + 1e-10);
                    check(map.sample(left, pixel), map.sample(right, pixel));
                    for t in [4. / 3., 1.5, 2.] {
                        check(
                            map.sample(left, (t - 1e-10) * pixel),
                            map.sample(left, (t + 1e-10) * pixel),
                        );
                    }
                }
                for sign in [-1., 1.] {
                    check(
                        map.sample(site(sign * 89.9999, 7.), pixel),
                        map.sample(Vec3::Z * -sign, pixel),
                    );
                }
                pixel *= 2.;
            }
        }
    }

    #[test]
    fn sampling_filters_narrow_relief_and_blends_between_levels() {
        let map = atlas(Body::Mars).unwrap();
        let summit = site(18.65, -133.8);
        let pixel = TAU / map.width as f64;
        let top = map.sample(summit, 0.).metres;
        let coarse = map.sample(summit, 128. * pixel).metres;
        assert!(top - coarse > 10_000.);
        let next = map.sample(summit, 2. * pixel).metres;
        let middle = map.sample(summit, (5. / 3.) * pixel).metres;
        assert!((middle - (top + next) * 0.5).abs() < 1e-9);
    }
}
