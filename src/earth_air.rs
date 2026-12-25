//! U.S. Standard Atmosphere 1976. The lower model uses geopotential
//! height. Above the mesopause interpolate the tabulated geometric heights
//! so that changing composition is reflected in pressure and density.
//! Source and modeling cutoff in design/worlds.md.
use super::{ATMOSPHERE, Body, Layer};

/// Base geopotential metres, temperature (K), lapse rate (K/m), pressure
/// relative to sea level. All layers use the same hydrostatic constants.
const BASE: [[f64; 4]; 7] = [
    [0., 288.15, -0.0065, 1.],
    [11000., 216.65, 0., 0.223361105],
    [20000., 216.65, 0.001, 0.05403295],
    [32000., 228.65, 0.0028, 0.0085666784],
    [47000., 270.65, 0., 0.0010945601],
    [51000., 270.65, -0.0028, 0.00066063531],
    [71000., 214.65, -0.002, 0.000039046834],
];

/// Temperature (K), static pressure (atm), density (kg/m³).
const UPPER: [[f64; 3]; 14] = [
    [188.893, 4.3985e-06, 8.2195e-06], // 85 km
    [186.867, 1.8194e-06, 3.4400e-06], // 90 km
    [188.418, 7.4784e-07, 1.3873e-06], // 95 km
    [195.081, 3.1593e-07, 5.6044e-07], // 100 km
    [208.835, 1.4235e-07, 2.3325e-07], // 105 km
    [240.000, 7.0559e-08, 9.6734e-08], // 110 km
    [300.000, 3.9513e-08, 4.2794e-08], // 115 km
    [360.000, 2.5035e-08, 2.2199e-08], // 120 km
    [417.231, 1.7133e-08, 1.2918e-08], // 125 km
    [469.268, 1.2340e-08, 8.1494e-09], // 130 km
    [516.589, 9.2345e-09, 5.4647e-09], // 135 km
    [559.627, 7.1087e-09, 3.8313e-09], // 140 km
    [598.776, 5.5948e-09, 2.7805e-09], // 145 km
    [634.392, 4.4828e-09, 2.0752e-09], // 150 km
];

fn lower(z: f64) -> [f64; 3] {
    const R: f64 = 6_356_766.;
    const G_OVER_R: f64 = 0.034163195;
    let h = z * R / (z + R);
    let i = BASE.partition_point(|row| row[0] <= h) - 1;
    let [start, t0, lapse, p0] = BASE[i];
    let dh = h - start;
    let t = t0 + dh * lapse;
    let p = p0
        * if lapse == 0. {
            (-G_OVER_R * dh / t0).exp()
        } else {
            (t0 / t).powf(G_OVER_R / lapse)
        };
    [t, p, 1.225 * p * (288.15 / t)]
}

fn upper(z: f64) -> [f64; 3] {
    let band = (z - 85_000.) / 5000.;
    let i = (band as usize).min(UPPER.len() - 2);
    let q = band - i as f64;
    let [t0, p0, d0] = if i == 0 { lower(85_000.) } else { UPPER[i] };
    let [t1, p1, d1] = UPPER[i + 1];
    // Smoothly extinguish the last traces of drag before the conic handoff.
    let u = ((ATMOSPHERE - z) / 10_000.).min(1.);
    let fade = u * u * (3. - 2. * u);
    let log_lerp = |a: f64, b: f64| fade * a * (b / a).powf(q);
    [t0 + q * (t1 - t0), log_lerp(p0, p1), log_lerp(d0, d1)]
}

pub(super) fn sample(height: f64) -> Option<Layer> {
    if height >= ATMOSPHERE {
        return None;
    }
    let [temperature, pressure, density] = if height < 85_000. {
        lower(height.max(0.))
    } else {
        upper(height)
    };
    Some(Layer {
        body: Body::Earth,
        temperature,
        pressure,
        density,
        sound: (1.4 * 287.05287 * temperature).sqrt(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_air_matches_pressure_and_density_through_meteor_heights() {
        for (km, kelvin, pa, rho) in [
            (0., 288.15, 101325., 1.225),
            (10., 223.25, 26500., 0.41351),
            (20., 216.65, 5529.3, 0.08891),
            (50., 270.65, 79.779, 0.0010269),
            (70., 219.59, 5.2209, 8.2829e-5),
            (85., 188.89, 0.44568, 8.2195e-6),
            (100., 195.08, 0.032012, 5.6044e-7),
            (120., 360., 0.0025366, 2.2199e-8),
            (140., 559.63, 0.00072029, 3.8313e-9),
        ] {
            let layer = sample(km * 1000.).unwrap();
            assert!((layer.temperature - kelvin).abs() < 0.1, "{km} km");
            assert!(
                (layer.pressure * 101325. / pa - 1.).abs() < 0.001,
                "{km} km"
            );
            assert!((layer.density / rho - 1.).abs() < 0.001, "{km} km");
        }
        let mut last = sample(0.).unwrap();
        for h in 1..150_000 {
            let s = sample(f64::from(h)).unwrap();
            assert!(
                s.pressure < last.pressure && s.density < last.density && s.density > 0.,
                "{h} m"
            );
            last = s;
        }
        assert!(last.density < 1e-15 && sample(150_000.).is_none());
    }
}
