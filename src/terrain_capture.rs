//! Native terrain-only stills for inspecting registration, slopes and materials.

use crate::{landscape::View, platform, terrain_quality::TerrainQuality};
use astral_explorers::flight::{Body, Vec3};

const USAGE: &str = "Expected terrain BODY [LATITUDE EAST_LONGITUDE [LIGHT_ANGLE [ZOOM]]]";
const DISTANCE: f64 = 4.5; // outer radii from the center

struct Globe {
    body: Body,
    axes: [Vec3; 3],
    sun: Vec3,
    zoom: f64,
}

impl Globe {
    fn parse(args: &[String]) -> Result<Self, &'static str> {
        if !matches!(args.len(), 1 | 3..=5) {
            return Err(USAGE);
        }
        let body = Body::named(&args[0])
            .filter(|b| b.is_solid())
            .ok_or("Expected a world with a solid surface")?;
        let number = |i: usize, default: f64, lo: f64, hi: f64| {
            let Some(value) = args.get(i) else {
                return Ok(default);
            };
            value
                .parse::<f64>()
                .ok()
                .filter(|v| (lo..=hi).contains(v))
                .ok_or(USAGE)
        };
        let lat = number(1, 0., -90., 90.)?.to_radians();
        let lon = number(2, 0., -180., 180.)?.to_radians();
        let light = number(3, 38., -90., 90.)?.to_radians();
        let zoom = number(4, 1., 0.5, 4.)?;
        // Body-fixed axes at time zero. Longitude also fixes roll at a pole.
        let (s, c) = lon.sin_cos();
        let (u, v) = lat.sin_cos();
        let right = Vec3::new(c, -s, 0.);
        let up = Vec3::new(-s * u, -c * u, -v);
        let forward = up.cross(right);
        let sun = forward * -light.cos() - right * light.sin();
        Ok(Self {
            body,
            axes: [right, up, forward],
            sun,
            zoom,
        })
    }

    fn render(&self, size: [f32; 2], quality: TerrainQuality, frame: &mut platform::Frame) {
        let [w, h] = size;
        let scene = &mut frame.scene;
        scene.fill(0.);
        scene[..7].copy_from_slice(&[w, h, 2., 0., 0., w, h]);
        // Fit the entire bounded shell, including relief on irregular moons.
        // Tighten the mesh threshold with the optical magnification, as on the chart.
        let radius = self.body.radius() + self.body.terrain_bounds().1;
        let focal = f64::from(w.min(h)) * 0.455 * (DISTANCE * DISTANCE - 1.).sqrt() * self.zoom;
        let lens = focal / (f64::from(h) * 3_f64.sqrt() * 0.5);
        let view = View {
            axes: self.axes,
            size: size.map(f64::from),
            focal,
            angle: quality.radians() / lens.max(1.),
            map: true,
            time: 0.,
        };
        view.submit_map_lens(scene, (w * 0.5, h * 0.5));
        // The isolated lens is always centered. Supply the same two
        // projection scales to both GPUs so limb coverage is reproducible.
        scene[31] = 2. * scene[18] / w;
        scene[32] = 2. * scene[18] / h;
        frame.terrain.begin();
        frame
            .terrain
            .draw_globe(self.body, radius * DISTANCE, self.sun, &view, scene);
    }
}

pub(crate) fn capture(
    path: &str,
    args: &[String],
    quality: TerrainQuality,
) -> Result<(), &'static str> {
    let globe = Globe::parse(args)?;
    platform::screenshot(path, 1440, 900, |i, f| {
        globe.render([i.width, i.height], quality, f)
    })
    .then_some(())
    .ok_or("Failed to render terrain or write image")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::landscape::terrain_key;

    fn globe(args: &str) -> Result<Globe, &'static str> {
        Globe::parse(
            &args
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn validates_surface_and_camera() {
        for invalid in [
            "",
            "Sun",
            "Mars 0",
            "Moon -91 0",
            "Mercury 45 181",
            "Earth 0 0 NaN",
            "Venus -69 -125 -94",
            "Pluto 0 0 0 0",
            "Io 0 0 0 inf",
            "Mars 0 0 0 4 x",
        ] {
            assert!(globe(invalid).is_err(), "{invalid}");
        }
        for body in Body::ALL {
            assert_eq!(globe(body.name()).is_ok(), body.is_solid());
        }
    }

    #[test]
    fn north_up_at_equator_poles_and_seam() {
        for (args, direction, east) in [
            ("Moon", Vec3::Y, Vec3::X),
            ("Moon 0 90", Vec3::X, Vec3::Y * -1.),
            ("Moon 90 0", Vec3::Z * -1., Vec3::X),
            ("Moon -90 0", Vec3::Z, Vec3::X),
            ("Moon 0 -180", Vec3::Y * -1., Vec3::X * -1.),
            ("Moon 0 180", Vec3::Y * -1., Vec3::X * -1.),
        ] {
            let g = globe(args).unwrap();
            let [right, up, forward] = g.axes;
            assert!((forward + direction).len() < 1e-12);
            assert!((right - east).len() < 1e-12);
            assert!((up - right.cross(forward)).len() < 1e-12);
            assert!(up.z <= 0. && g.sun.dot(right) < 0.);
            assert!((g.sun.len() - 1.).abs() < 1e-12);
        }
    }

    #[test]
    fn default_capture_fits_each_globe_without_other_geometry() {
        let mut frame = platform::Frame::default();
        for body in Body::ALL.into_iter().filter(|b| b.is_solid()) {
            let g = globe(body.name()).unwrap();
            g.render([1440., 900.], TerrainQuality::default(), &mut frame);
            let scene = &frame.scene;
            assert_eq!(&scene[16..18], &[720., 450.]);
            assert_eq!(scene[29], 0.);
            assert_eq!(scene[31], scene[18] / 720.);
            assert_eq!(scene[32], scene[18] / 450.);
            assert_eq!(scene[42], -1.);
            assert_eq!(scene[46], f32::from(terrain_key(body)));
            assert_eq!(&scene[56..68], &[0.; 12]);
            assert!(!frame.terrain.vertices.is_empty());
            for p in &frame.terrain.vertices {
                assert_eq!(p.biome.min(0), -terrain_key(body));
                let [x, y, z] = p.view;
                assert!(z > 0. && x.hypot(y) * scene[18] / z <= 410., "{body:?}");
            }
        }
    }

    #[test]
    fn lens_magnifies_without_moving_the_camera() {
        let mut frame = platform::Frame::default();
        let mut base = None;
        for zoom in [1, 4] {
            let g = globe(&format!("Deimos 76 81 -90 {zoom}")).unwrap();
            assert!((g.sun - g.axes[0]).len() < 1e-12);
            g.render([900., 1440.], TerrainQuality::default(), &mut frame);
            let scene = &frame.scene;
            assert_eq!(&scene[16..18], &[450., 720.]);
            assert_eq!(scene[18], *base.get_or_insert(scene[18]) * zoom as f32);
            let radius = g.body.radius() + g.body.terrain_bounds().1;
            assert_eq!(scene[37], (radius * DISTANCE) as f32);
        }
    }
}
