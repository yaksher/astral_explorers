//! Nested equatorial surveys. See content/terrain/landing.md for registration.
use super::{Body, Vec3, angles, atlas, cubic, level, smooth};

const LAST: usize = 16;
static REGION: Tile = Tile::new(include_bytes!("../../../content/terrain/lunar-region.tile"));
static DESCENT: Tile = Tile::new(include_bytes!(
    "../../../content/terrain/lunar-descent.tile"
));

/// North-up, square equatorial survey. Levels halve from `width` down
/// to 16 posts. The centre is in radians and the finest step in metres.
#[non_exhaustive]
pub struct Tile {
    pub width: usize,
    /// Metres per signed little-endian sample.
    pub scale: f64,
    pub east: f64,
    pub north: f64,
    pub step: f64,
    pub heights: &'static [[u8; 2]],
}

/// The two source grids in order of increasing spatial resolution.
pub fn lunar_surveys() -> [&'static Tile; 2] {
    [&REGION, &DESCENT]
}

struct Footprint {
    u: f64,
    v: f64,
    weight: f64,
}

impl Tile {
    const fn new(data: &'static [u8]) -> Self {
        let (h, payload) = data.split_at(40);
        assert!(matches!(h, [b'T', b'I', b'L', 1, _, _, 16, 0, ..]));
        let width = u16::from_le_bytes([h[4], h[5]]) as usize;
        assert!(width.is_power_of_two() && width >= LAST && width <= 4096);
        assert!(payload.len() == 2 * (4 * width * width - LAST * LAST) / 3);
        let words = h.as_chunks().0;
        let scale = f64::from_le_bytes(words[1]);
        let east = f64::from_le_bytes(words[2]);
        let north = f64::from_le_bytes(words[3]);
        let step = f64::from_le_bytes(words[4]);
        assert!(scale > 0. && scale <= 1. && step > 0. && step <= 1000.);
        // Both windows are far from either pole and the longitude seam.
        assert!(east.abs() < 2. && north.abs() < 0.1);
        Self {
            width,
            scale,
            east,
            north,
            step,
            heights: payload.as_chunks().0,
        }
    }

    #[inline]
    fn footprint(&self, east: f64, north: f64, spacing: f64) -> Option<Footprint> {
        let size = self.step * self.width as f64;
        let to_uv = Body::Moon.radius() / size;
        let x = (east - self.east) * to_uv;
        let y = (self.north - north) * to_uv;
        // The outer tenth of even a 16-post level leaves a full 4x4
        // stencil. No local sample may wrap into the opposite edge.
        if x.abs() >= 0.4 || y.abs() >= 0.4 || spacing >= size / 16. {
            return None;
        }
        let taper = |offset: f64| 1. - smooth(0.3, 0.4, offset.abs());
        let weight = taper(x) * taper(y) * (1. - smooth(size / 64., size / 16., spacing));
        Some(Footprint {
            u: 0.5 + x,
            v: 0.5 + y,
            weight,
        })
    }

    #[inline]
    fn sample_level(&self, width: usize, p: &Footprint) -> f64 {
        let offset = 4 * (self.width * self.width - width * width) / 3;
        let (x, y) = (p.u * width as f64 - 0.5, p.v * width as f64 - 0.5);
        let (i, j) = (x as usize, y as usize);
        let rows = [j - 1, j, j + 1, j + 2].map(|row| {
            let base = offset + row * width + i - 1;
            let h = self.heights[base..base + 4].first_chunk::<4>().unwrap();
            cubic(h.map(|v| i16::from_le_bytes(v) as f64), x - i as f64)
        });
        cubic(rows, y - j as f64) * self.scale
    }

    fn sample(&self, p: &Footprint, spacing: f64) -> f64 {
        let (width, t) = level(self.width, LAST, spacing / self.step);
        let a = self.sample_level(width, p);
        if t == 0. {
            a
        } else {
            a + t * (self.sample_level(width / 2, p) - a)
        }
    }
}

pub(in crate::terrain) struct Lunar {
    pub metres: f64,
    /// Fractions that resolve regional and descent detail, respectively.
    pub regional: f64,
    pub fine: f64,
}

pub(in crate::terrain) fn lunar(unit: Vec3, spacing: f64) -> Lunar {
    let (east, north) = angles(unit);
    let global = || {
        atlas(Body::Moon)
            .unwrap()
            .sample_at(east, north, spacing / Body::Moon.radius())
            .metres
    };
    let Some(region) = REGION.footprint(east, north, spacing) else {
        return Lunar {
            metres: global(),
            regional: 0.,
            fine: 0.,
        };
    };
    // Avoid reading a second pyramid except in the transition bands.
    let regional = region.weight;
    let wide = || REGION.sample(&region, spacing);
    let (metres, fine) = if let Some(p) = DESCENT.footprint(east, north, spacing) {
        let h = DESCENT.sample(&p, spacing);
        let mix = if p.weight == 1. {
            h
        } else {
            h + (1. - p.weight) * (wide() - h)
        };
        (mix, regional * p.weight)
    } else {
        (wide(), 0.)
    };
    let metres = if regional == 1. {
        metres
    } else {
        metres + (1. - regional) * (global() - metres)
    };
    Lunar {
        metres,
        regional,
        fine,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::{Terrain, sample};

    fn unit(east: f64, north: f64) -> Vec3 {
        let (x, y) = east.sin_cos();
        let (z, r) = north.sin_cos();
        Vec3::new(x * r, y * r, -z)
    }

    #[test]
    fn local_mips_interpolate_the_packed_posts_in_order() {
        for tile in [&REGION, &DESCENT] {
            let (mut offset, mut width) = (0, tile.width);
            while width >= LAST {
                let edge = (width as f64 * 0.1).ceil() as usize;
                for (i, j) in [
                    (edge, edge),
                    (width / 2, width / 3),
                    (width - edge - 1, width - edge - 1),
                ] {
                    let p = Footprint {
                        u: (i as f64 + 0.5) / width as f64,
                        v: (j as f64 + 0.5) / width as f64,
                        weight: 1.,
                    };
                    let expected = tile.heights[offset + j * width + i];
                    assert_eq!(
                        tile.sample(&p, (tile.width / width) as f64 * tile.step),
                        i16::from_le_bytes(expected) as f64 * tile.scale,
                    );
                }
                offset += width * width;
                width /= 2;
            }
            assert_eq!(offset, tile.heights.len());
        }
    }

    #[test]
    fn descent_uses_kaguya_at_contact_and_switches_back_to_lola_in_orbit() {
        let east = (-98.21458938_f64).to_radians();
        let north = (-0.003775325_f64).to_radians();
        let site = unit(east, north);
        let terrain = Terrain::default();
        let body = Body::Moon;
        let h = lunar(site, 0.);
        assert_eq!((h.fine, h.regional), (1., 1.));
        // Independent matrix evaluation of the two cubic stencils before noise.
        assert!((h.metres - 605.0052597255891).abs() < 1e-7);
        let p = REGION.footprint(east, north, 0.).unwrap();
        assert!((REGION.sample(&p, 0.) - 608.1514351015738).abs() < 1e-7);
        let contact = terrain.height(body, site, 0.);
        assert!((h.metres - contact).abs() < 0.19);
        assert_eq!(terrain.mesh_sample(body, site, 1.).height, contact);
        for (v, spacing) in [(site, 4000.), (unit(east + 0.02, north), 0.), (Vec3::Z, 1.)] {
            let h = lunar(v, spacing);
            assert_eq!((h.regional, h.fine), (0., 0.));
            assert_eq!(h.metres, super::super::sample(body, v, spacing).metres);
        }
    }

    #[test]
    fn transitions_are_continuous_across_both_windows_and_all_mips() {
        let body = Body::Moon;
        let terrain = Terrain::default();
        for tile in [&DESCENT, &REGION] {
            let span = tile.width as f64 * tile.step / body.radius();
            for (dx, dy) in [(1., 0.), (0., 1.), (-1., -1.), (0., -1.), (-1., 1.)] {
                for edge in [0., 0.3, 0.35, 0.4, 0.5] {
                    let at = |s| unit(tile.east + dx * span * s, tile.north + dy * span * s);
                    let center = at(edge);
                    let exact = sample(body, center, 0.);
                    let cached = terrain.surface(body, center, 0.);
                    assert_eq!(
                        (exact.height, exact.material),
                        (cached.height, cached.material)
                    );
                    for l in 0..=6 {
                        let step = tile.step * (1 << l) as f64;
                        for spacing in [step, 4. / 3. * step] {
                            let a = sample(body, at(edge - 1e-10), spacing - 1e-7);
                            let b = sample(body, at(edge + 1e-10), spacing + 1e-7);
                            assert!((a.height - b.height).abs() < 0.0001);
                            assert!((a.material - b.material).abs() < 0.00001);
                        }
                    }
                }
            }
        }
    }
}
