//! Terrain outside the original landing mission. Large landforms scale
//! with the globe. Fine weathering is measured in metres on every world.
use super::{Body, MAX_HEIGHT, Surface, TerrainStyle, Vec3, craters, noise, smooth};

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

pub(super) fn sample(body: Body, up: Vec3, spacing: f64) -> Surface {
    let radius = body.radius();
    let step = spacing / radius;
    let seed = body.seed();
    let broad = noise(up, 0.43, seed);
    let folds = noise(up, 0.17, seed.wrapping_add(1));
    let fine = noise(up, 0.056, seed.wrapping_add(2)) * weight(0.056, step);
    let region = broad + 0.42 * folds + 0.16 * fine;
    let pole = up.z.abs() + 0.055 * folds + 0.025 * fine;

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
            // Oxblood flood basalts occupy the low parts of copper uplands.
            let lava = 1. - smooth(-0.52, -0.08, region);
            let (pits, rays) = impacts(up, step, 0.33, seed.wrapping_add(10));
            let height = 720. + 1210. * region + 0.61 * radius * pits;
            (
                height * (1. - 0.85 * lava),
                0.56 + 0.36 * region + rays,
                lava,
                1. - 0.8 * lava,
            )
        }
        TerrainStyle::Venus => {
            // Broad two-step volcanic mesas under a dense ochre sky.
            let mesa = smooth(0.17, 0.40, region) + 0.63 * smooth(0.50, 0.69, region);
            (
                260. + 1260. * region + 610. * mesa,
                0.5 + 0.4 * broad,
                0.49 + 0.5 * folds,
                0.67,
            )
        }
        TerrainStyle::Phobos => {
            // A bilobed rock with a sunken waist and a sloping long axis.
            let axis = 0.8 * up.x + 0.6 * up.z;
            let waist = ridge(axis + 0.12, 0.39);
            let shape = 2160. * axis * axis - 730. * waist - 640. * up.y * up.y;
            (shape + 650. * region, 0.52 + 0.44 * region, waist, 1.15)
        }
        TerrainStyle::Enceladus => {
            // Absolutely level salt pans between abrupt mint escarpments.
            let cliff = smooth(-0.23, 0.23, region);
            let hill = smooth(0.18, 0.82, region);
            (
                cliff * (1150. + 280. * folds + 660. * hill),
                0.53 + 0.42 * folds,
                1. - cliff,
                cliff * 0.71,
            )
        }
        TerrainStyle::Mars => {
            // Wind-carved red strata, with pale tops at the poles.
            let dunes = (up.x * 115. + up.z * 46. + 5. * folds + 3. * fine).sin();
            let strata = (region * 15.).sin();
            let bed = 810. + 1320. * region + 71. * strata + 96. * dunes * weight(0.036, step);
            (
                bed,
                0.48 + 0.32 * region + 0.16 * strata,
                smooth(0.82, 0.90, pole),
                0.48,
            )
        }
        TerrainStyle::Deimos => {
            // A family of parallel folded mountain ranges over dark rock.
            let fold = (12. * up.y + 9. * up.z + 5.2 * region).cos();
            let spine = (0.5 + 0.5 * fold).powi(3);
            (
                350. + 750. * broad + 1570. * spine,
                0.51 + 0.45 * region,
                spine,
                1.34,
            )
        }
        TerrainStyle::Ceres => {
            // A single winding canyon, with a narrow gorge inside it.
            let line = up.z + 0.23 * broad + 0.08 * folds + 0.02 * fine;
            let canyon = (ridge(line, 0.10) + ridge(line, 0.032)) * smooth(-0.4, 0., up.x);
            (
                520. + 860. * region - 1100. * canyon,
                0.57 + 0.40 * region,
                0.5 * canyon,
                0.98,
            )
        }
        TerrainStyle::Saturn | TerrainStyle::Uranus | TerrainStyle::Neptune => {
            let latitude = if body.style() == TerrainStyle::Uranus {
                // The ice giant and its moons lie almost on their sides.
                up.z * -0.136 + up.y * 0.991
            } else {
                up.z * 0.893 + up.y * 0.45
            };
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
            // Small strings of volcanic islands with drowned calderas.
            let chain = ridge(broad + 0.24 * folds, 0.31);
            let cone = chain * smooth(-0.37, 0.56, folds + 0.32 * fine);
            let bed = -820. + 2210. * cone - 1180. * smooth(0.76, 1., cone) + 280. * fine;
            (bed, 0., smooth(0.78, 0.96, pole), 0.53)
        }
        TerrainStyle::Europa => {
            // Icy plates split by narrow blue fissures.
            let fault = ridge(folds + 0.22 * fine, 0.16);
            let plate = smooth(-0.50, 0.64, broad);
            (
                370. + 1350. * plate - 1060. * fault,
                0.23 + 0.48 * plate + 0.29 * fine,
                fault,
                0.45,
            )
        }
        TerrainStyle::Ganymede => {
            // Pale impact breccia above enormous ochre basins.
            let (pits, rays) = impacts(up, step, 0.38, seed.wrapping_add(10));
            let basin = ridge(region + 0.71, 0.39);
            let bed = 880. + 910. * region - 850. * basin + 0.25 * radius * pits;
            (bed, 0.49 + 0.42 * region + rays, basin, 1.19)
        }
        TerrainStyle::Callisto => {
            // A tilted oblate moon with a giant pale-rimmed excavation.
            let r = (up - Vec3::new(-0.48, 0.8, -0.36)).len();
            let rim = ridge(r - 0.57, 0.11);
            let bowl = 1. - smooth(0.28, 0.57, r);
            let shape = 950. - 1950. * (0.8 * up.z - 0.6 * up.y).powi(2);
            (
                shape + 1020. * region + 820. * rim - 1700. * bowl,
                0.51 + 0.49 * folds,
                rim,
                1.15,
            )
        }
        TerrainStyle::Io => {
            // Amber spires rise where two sets of young ridges intersect.
            let peak = ridge(broad, 0.43) * ridge(folds + 0.16 * fine, 0.46);
            (
                350. + 630. * region + 1680. * peak,
                0.5 + 0.46 * region,
                peak,
                1.45,
            )
        }
        TerrainStyle::Pluto => {
            // Pale ice shelves divided by meandering exposures of bedrock.
            let channel = ridge(broad + 0.31 * folds + 0.07 * fine, 0.096);
            (
                860. + 630. * region - 860. * channel,
                0.5 + 0.55 * folds,
                channel,
                0.31,
            )
        }
    };
    let mut height = bed;
    let mut color = pigment;
    if roughness > 0. {
        let mut scale = (0.037 * radius).min(8600.);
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
    height = height.clamp(-MAX_HEIGHT, MAX_HEIGHT);
    let biome = accent.clamp(0., 1.);
    if body.has_ocean() {
        // Join the visible land to the sea with a horizontal tangent.
        // Contact below the waterline still uses the signed bed.
        let floor = height * smooth(0., 35., height.abs());
        Surface {
            height: floor.max(0.),
            material: floor,
            biome,
        }
    } else {
        Surface {
            height,
            material: color.clamp(0., 1.),
            biome,
        }
    }
}
