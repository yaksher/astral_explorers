//! Terrain outside the original landing mission. Large landforms scale
//! with the globe. Fine weathering is measured in metres on every world.
use super::{Body, Surface, TerrainStyle, Vec3, atlas, craters, noise, smooth};

// Remove an octave as its wavelength drops below the mesh spacing. At
// zero spacing the same expression gives the full contact surface.
fn weight(scale: f64, spacing: f64) -> f64 {
    1. - smooth(0.33 * scale, scale, spacing)
}

// Relief from overlapping impacts, with a separate bright ejecta signal.
fn impacts(up: Vec3, spacing: f64, scale: f64, seed: u32) -> (f64, f64) {
    let mut relief = 0.;
    let mut ejecta = 0.;
    for (i, size) in [scale, scale * 0.27, scale * 0.062, scale * 0.014]
        .into_iter()
        .enumerate()
    {
        if spacing >= size * 0.35 {
            break;
        }
        let (h, color) = craters(up, up, size, seed.wrapping_add(i as u32));
        let w = 1. - smooth(0.0625 * size, 0.35 * size, spacing);
        relief += h * w;
        ejecta += color * w;
    }
    (relief, ejecta)
}

// The envelope is smooth at the crest, including on the centre line
// where a sharp absolute value would cause the contact normal to jump.
fn ridge(x: f64, width: f64) -> f64 {
    1. - smooth(0., width, x.abs())
}

// Restore the reference ellipsoid when the map gives local relief.
// The long equatorial axis is longitude 0 (+Y), the second is +X.
// Do not add it to absolute radii or to maps relative to sea level.
fn figure(body: Body, up: Vec3) -> f64 {
    let (a, b, c) = match body {
        Body::Io => (1829400., 1819400., 1815700.),
        Body::Europa => (1562600., 1560300., 1559500.),
        Body::Enceladus => (256200., 251400., 248600.),
        Body::Iapetus => (745700., 745700., 712100.),
        _ => return 0.,
    };
    let r = Vec3::new(up.x / b, up.y / a, up.z / c);
    r.len().recip() - body.radius()
}

// The equatorial ridge is too tall for the photographic proxy.
// Approximate its prominent western arc with a tapered 70 km footprint.
fn iapetus_ridge(up: Vec3, step: f64) -> f64 {
    let along = -0.7660444431 * up.x - 0.6427876097 * up.y; // 130° W
    let span = smooth(0.5, 0.7660444431, along); // taper from 40° to 60°
    let width = 35000. / Body::Iapetus.radius();
    13000. * span * ridge(up.z, width) * weight(width, step)
}

pub(super) fn sample(body: Body, up: Vec3, spacing: f64) -> Surface {
    let radius = body.radius();
    let step = spacing / radius;
    let seed = body.seed();
    let broad = noise(up, 0.43, seed);
    let folds = noise(up, 0.17, seed.wrapping_add(1));
    let fine = if step < 0.056 {
        noise(up, 0.056, seed.wrapping_add(2)) * weight(0.056, step)
    } else {
        0.
    };
    let region = broad + 0.42 * folds + 0.16 * fine;
    let pole = up.z.abs() + 0.055 * folds + 0.025 * fine;

    // No displacement or terrain atlas for the gas worlds.
    let map = if body.is_solid() {
        atlas::sample(body, up, spacing)
    } else {
        atlas::Elevation {
            metres: 0.,
            missing: 0.,
        }
    };
    let relief = map.metres;
    let gap = map.missing * region;
    // Bed height, pigment and accent, then local weathering strength.
    // Pigment and accent become blend weights in terrain.metal.
    let (bed, pigment, accent, roughness) = match body.style() {
        TerrainStyle::Earth | TerrainStyle::Moon => unreachable!(),
        TerrainStyle::Sun => {
            // The photosphere emits light. No solid displacement.
            let granules = noise(up, 0.024, seed.wrapping_add(3)) * weight(0.024, step);
            (
                0.,
                0.58 + 0.28 * fine + 0.42 * granules,
                smooth(0.54, 0.92, region),
                0.,
            )
        }
        TerrainStyle::Mercury => {
            let lava = 1. - smooth(-1800., 450., relief);
            let (pits, rays) = impacts(up, step, 0.009, seed.wrapping_add(10));
            (
                relief + 0.55 * radius * pits * (1. - 0.75 * lava),
                0.55 + 0.31 * region + rays + relief / 18000.,
                lava,
                1. - 0.8 * lava,
            )
        }
        TerrainStyle::Venus => (
            relief,
            0.48 + 0.32 * broad + relief / 22000.,
            0.49 + 0.5 * folds,
            0.67,
        ),
        TerrainStyle::Phobos | TerrainStyle::Deimos => {
            let exposure = smooth(-1200., 1400., relief);
            (
                relief,
                0.44 + 0.44 * region + 0.15 * exposure,
                exposure,
                1.1,
            )
        }
        TerrainStyle::Enceladus => (
            relief,
            0.53 + 0.42 * folds,
            1. - smooth(-800., 600., relief),
            0.42,
        ),
        TerrainStyle::Mars => (
            relief,
            0.46 + 0.29 * region + relief / 32000.,
            smooth(0.82, 0.90, pole),
            0.48,
        ),
        TerrainStyle::Ceres => {
            let canyon = ridge(up.z + 0.23 * broad + 0.08 * folds + 0.02 * fine, 0.07);
            (relief + 1020. * gap, 0.57 + 0.40 * region, canyon, 0.98)
        }
        TerrainStyle::Saturn | TerrainStyle::Uranus | TerrainStyle::Neptune => {
            let latitude = up.z;
            let belt = (29. * latitude + region).sin();
            let jets = (66. * latitude + folds + 0.45 * fine).cos();
            let cap = smooth(0.65, 0.98, latitude.abs());
            let vortex = ridge((up - Vec3::new(0.77, -0.55, 0.31)).len(), 0.24);
            let detail = match body.style() {
                TerrainStyle::Saturn => 0.20 * belt + 0.11 * jets - 0.27 * cap,
                TerrainStyle::Neptune => 0.12 * belt + 0.10 * jets - 0.5 * vortex,
                _ => 0.075 * belt + 0.03 * jets + 0.21 * cap,
            };
            (0., 0.50 + detail + 0.09 * fine, cap, 0.)
        }
        TerrainStyle::Jupiter => {
            // Latitude bands wrap around an oval storm and its pale wall.
            let d = up - Vec3::new(0.8, 0.48, 0.36);
            let r = (d.dot(d) + 3. * d.z * d.z).sqrt();
            let vortex = ridge(r, 0.45);
            let latitude = up.z + 0.035 * region + 0.16 * d.y * vortex;
            let belts = 0.30 * (latitude * 27.).sin() + 0.17 * (latitude * 68. + folds).cos();
            let eye = ridge(r - 0.20 + 0.025 * fine, 0.09);
            (0., 0.5 + belts + 0.09 * fine - 0.32 * vortex, eye, 0.)
        }
        TerrainStyle::Titan => {
            // A gameplay waterline 900 m below the radar grid datum
            // floods about two percent of the surface, mostly at the poles.
            (relief + 900., 0., smooth(0.78, 0.96, pole), 0.30)
        }
        TerrainStyle::Europa => {
            // Icy plates and fissures extend into unphotographed areas.
            let fault = ridge(folds + 0.22 * fine, 0.16);
            let plate = smooth(-0.5, 0.64, broad);
            (
                relief + 540. * (plate - 0.5) - 370. * fault + 610. * gap,
                0.23 + 0.48 * plate + 0.29 * fine,
                fault,
                0.45,
            )
        }
        TerrainStyle::Ganymede => {
            let basin = ridge(region + 0.71, 0.39);
            let (pits, rays) = impacts(up, step, 0.009, seed.wrapping_add(10));
            (
                relief + 880. * gap + 0.5 * radius * pits,
                0.49 + 0.42 * region + rays,
                basin,
                1.19,
            )
        }
        TerrainStyle::Callisto => (
            relief + 960. * gap,
            0.51 + 0.49 * folds,
            smooth(0.3, 0.85, region),
            1.15,
        ),
        TerrainStyle::Io => (
            relief + 1100. * gap,
            0.5 + 0.46 * region,
            smooth(150., 2500., relief),
            1.45,
        ),
        TerrainStyle::Pluto => {
            let channel = ridge(broad + 0.31 * folds + 0.07 * fine, 0.096);
            (relief + 930. * gap, 0.5 + 0.55 * folds, channel, 0.31)
        }
    };
    let mut height = bed + figure(body, up);
    if body == Body::Iapetus {
        height += iapetus_ridge(up, step);
    }
    let mut color = pigment;
    if roughness > 0. {
        // Start below the finest grid spacing, even on kilometre-scale moons.
        let mut scale = atlas::cell_metres(body).min(8600.);
        for i in 0..5 {
            if spacing >= scale || scale < 8. {
                break;
            }
            let n = noise(up, scale / radius, seed.wrapping_add(30 + i)) * weight(scale, spacing);
            height += roughness * 0.032 * scale * n;
            color += 0.053 * n;
            scale *= 0.24;
        }
    }
    height = body.limit_height(height);
    let biome = accent.clamp(0., 1.);
    if body.has_ocean() {
        let floor = super::shore(height);
        Surface {
            height: floor.max(0.),
            material: floor,
            biome,
            scar: 0.,
        }
    } else {
        Surface {
            height,
            material: color.clamp(0., 1.),
            biome,
            scar: 0.,
        }
    }
}
