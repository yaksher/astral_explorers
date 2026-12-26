//! Titan's Cassini radar shorelines. See content/terrain/titan.md.
use super::{Vec3, level, smooth};

/// Projected metres, distinct from the game's Titan radius.
const RADIUS: f64 = 2_575_000.;

/// North and south polar windows, followed by their shared mip chain.
/// Each pixel carries a signed distance code and fractional liquid area.
#[non_exhaustive]
pub struct Shorelines {
    pub side: usize,
    pub quantum: f64,
    /// Easting, northing and pixel step in the survey plane, in metres.
    pub windows: [[f64; 3]; 2],
    pub texels: &'static [[u8; 2]],
}

pub static TITAN_SHORES: Shorelines =
    Shorelines::read(include_bytes!("../../../content/terrain/titan.sea"));

impl Shorelines {
    const fn read(data: &'static [u8]) -> Self {
        const fn field(data: &[u8], i: usize) -> f64 {
            let v = f32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
            assert!(v.is_finite());
            v as f64
        }
        let (h, pixels) = data.split_at(36);
        assert!(matches!(h, [b'S', b'E', b'A', 1, _, _, 0, 0, ..]));
        let side = u16::from_le_bytes([h[4], h[5]]) as usize;
        assert!(side == 512 && pixels.len() == 16 * (side * side - 4) / 3);
        let windows = [
            [field(h, 12), field(h, 16), field(h, 20)],
            [field(h, 24), field(h, 28), field(h, 32)],
        ];
        assert!(field(h, 8) == 256. && windows[0][2] > 0. && windows[1][2] > 0.);
        Self {
            side,
            quantum: field(h, 8),
            windows,
            texels: pixels.as_chunks().0,
        }
    }

    // Same bilinear distances as the orbital display, clamped to one
    // window even on the coarsest levels. Zero lies between 127 and 128.
    fn code(&self, pole: usize, u: f64, v: f64, n: usize) -> f64 {
        let offset = 8 * (self.side * self.side - n * n) / 3;
        let x = (u * n as f64 - 0.5).clamp(0., (n - 1) as f64);
        let y = (v * n as f64 - 0.5).clamp(0., (n - 1) as f64);
        let i = (x as usize).min(n - 2);
        let j = (y as usize).min(n - 2);
        let row = |k: usize| {
            let at = offset + (2 * k + pole) * n + i;
            let a = self.texels[at][0] as f64;
            a + (x - i as f64) * (self.texels[at + 1][0] as f64 - a)
        };
        let a = row(j);
        a + (y - j as f64) * (row(j + 1) - a)
    }

    fn distance(&self, up: Vec3, spacing: f64) -> f64 {
        let dry = 127.5 * self.quantum;
        if up.z.abs() < 0.6 {
            return dry;
        }
        let pole = usize::from(up.z > 0.);
        let [cx, cy, step] = self.windows[pole];
        let scale = 2. / (1. + up.z.abs());
        let extent = self.side as f64 * step;
        let x = (RADIUS * scale * up.x - cx) / extent;
        let y = (RADIUS * scale * up.y * up.z.signum() - cy) / extent;
        let edge = x.abs().max(y.abs());
        if edge >= 0.48 {
            return dry;
        }
        let (n, t) = level(self.side, 4, spacing * scale / step);
        let at = |width| self.code(pole, x + 0.5, y + 0.5, width);
        let mut value = at(n);
        if t > 0. {
            value += (at(n / 2) - value) * t;
        }
        let d = (value - 127.5) * self.quantum;
        d + smooth(0.44, 0.48, edge) * (dry - d)
    }
}

/// A single gameplay waterline requires dry depressions to stay above it.
/// Keep the original relief above 140 m and join it with matching slope.
/// The profiles beneath liquid are estimates, independent of ISS brightness.
pub(in crate::terrain) fn bed(up: Vec3, spacing: f64, h: f64) -> f64 {
    let d = TITAN_SHORES.distance(up, spacing);
    if d < 0. {
        let depth = if up.z > 0. { 50. } else { 160. };
        let t = (-d / 24000.).min(1.);
        return -depth * t * (2. - t);
    }
    let land = if h >= 140. {
        h
    } else {
        140. * 140. / (280. - h)
    };
    let bank = (2000. + 20. * land).min(32000.);
    if d >= bank {
        return land;
    }
    let t = d / bank;
    land * t * (2. - t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{Body, Terrain, sample};

    fn site(lat: f64, east: f64) -> Vec3 {
        let (z, r) = lat.to_radians().sin_cos();
        let (x, y) = east.to_radians().sin_cos();
        Vec3::new(x * r, y * r, -z)
    }

    #[test]
    fn radar_shorelines_override_the_altitude_threshold_in_both_directions() {
        let titan = Body::Titan;
        for (lat, east, wet) in [
            (68., 50., true),   // Kraken Mare, above the old waterline
            (79., 112., true),  // Ligeia Mare
            (85., 20., true),   // Punga Mare
            (-72., 174., true), // Ontario Lacus
            (68., -10., false),
            (-72., 54., false), // deep southern depression
        ] {
            let p = site(lat, east);
            let s = sample(titan, p, 0.);
            let floor = s.floor(titan);
            assert_eq!(s.height == 0., wet);
            assert_eq!(floor < 0., wet);
            assert_eq!(sample(titan, p, 1.).material, floor);
            let mut terrain = Terrain::default();
            terrain.excavate(titan, p, 40., 4.).unwrap();
            let cut = terrain.levels(titan, p, 0.);
            assert!((cut.floor - (floor - 4.)).abs() < 1e-8);
            assert_eq!(cut.height, cut.floor.max(0.));
        }
    }

    #[test]
    fn projected_liquid_area_matches_the_offline_survey_check() {
        // Reproduce the independent ray check's bilinear column on the
        // equirectangular height grid, including the far meridian.
        let mut wet = 0.;
        let mut total = 0.;
        for j in 0..512 {
            let lat = 90. - (j as f64 + 0.5) * 360. / 1024.;
            let weight = lat.to_radians().cos();
            for i in 0..1024 {
                let p = site(lat, (i as f64 + 0.5) * 360. / 1024. - 180.);
                if TITAN_SHORES.distance(p, 0.) < 0. {
                    wet += weight;
                }
                total += weight;
            }
        }
        assert!((wet / total - 0.010235).abs() < 0.000001);
    }

    #[test]
    fn beds_join_smoothly_and_distance_mips_are_continuous() {
        // Follow a transect across the outer shore and an interior island.
        let mut crossings = 0;
        let mut last = bed(site(68., 35.), 0., 915.);
        for i in 1..=12000 {
            let p = site(68., 35. + i as f64 * 0.001);
            let h = bed(p, 0., 915.);
            crossings += usize::from((h < 0.) != (last < 0.));
            assert!((last - h).abs() < 3.);
            last = h;
        }
        assert_eq!(crossings, 3);
        for (lat, east) in [(68., 45.), (-72., 171.)] {
            let p = site(lat, east);
            let step = TITAN_SHORES.windows[usize::from(p.z > 0.)][2] * (1. + p.z.abs()) / 2.;
            for i in 0..8 {
                let cutoff = step * (1 << i) as f64;
                let before = TITAN_SHORES.distance(p, cutoff - 0.00001);
                let after = TITAN_SHORES.distance(p, cutoff + 0.00001);
                assert!((before - after).abs() < 0.0001);
            }
        }
    }
}
