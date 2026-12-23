//! Parent-relative circular ephemerides and world markers at the map epoch.
use super::*;
use map_camera::Projection;

fn tint(body: Body) -> Color {
    let [r, g, b] = body.color().map(|v| (v.clamp(0., 1.) * 255.).round() as u8);
    u32::from_be_bytes([r, g, b, 255])
}

pub(super) struct Worlds {
    centers: [Vec3; Body::ALL.len()],
    disks: [(Vec3, f64); Body::ALL.len()],
    count: usize,
}

impl Worlds {
    pub fn new(map: &Projection, frame: Reference) -> Self {
        let centers = Body::ALL.map(|b| map.view_point(frame.center(b)));
        let mut disks = [(Vec3::ZERO, 0.); Body::ALL.len()];
        let mut count = 0;
        // Only resolved limbs need the per-chord clipping test.
        for (body, center) in Body::ALL.into_iter().zip(centers) {
            let radius = body.radius();
            if center.z + radius >= map.near
                && map.view_scale(center.z.max(map.near)) * radius >= 0.5
            {
                disks[count] = (center, radius);
                count += 1;
            }
        }
        Self {
            centers,
            disks,
            count,
        }
    }

    pub fn disks(&self) -> &[(Vec3, f64)] {
        &self.disks[..self.count]
    }

    pub fn orbits(&self, g: &mut Canvas, map: &Projection, time: f64) {
        let viewport = rect(0., 0., g.w, g.h);
        for body in Body::ALL {
            let Some(parent) = body.parent() else {
                continue;
            };
            let radius = body.orbit_radius() * map.scale;
            if radius < 12. || radius > g.w as f64 * 6. {
                continue;
            }
            // A quarter-turn provides the tangent in the actual inclined plane.
            let center = self.centers[parent as usize];
            let axes =
                [time, time + body.period() * 0.25].map(|t| map.view_vector(body.orbit_offset(t)));
            let color = mix(tint(body), 0xabc5e8ff, 0.55);
            map.circle(viewport, center, axes, None, |from, to| {
                let fade = (190. - 128. * to.t / std::f64::consts::TAU) as u8;
                map.orbit_segment(g, self.disks(), from.p, to.p, |g, a, b, hidden| {
                    g.line(a, b, 1.15, orbit_color(alpha(color, fade), hidden));
                });
            });
        }
    }

    pub fn markers(
        &self,
        g: &mut Canvas,
        map: &Projection,
        area: Rect,
        tags: &mut Tags,
        ship: Option<Point>,
        primary: Body,
    ) {
        // At interplanetary scale a gold ring locates the ship's host system.
        let host = if map.resolved(primary) {
            primary
        } else {
            primary.parent().unwrap()
        };
        let mut labels = [None; Body::ALL.len()];
        for body in Body::ORBIT_ORDER {
            let c = self.centers[body as usize];
            if !map.resolved(body) || c.z < map.near || map.occluded(c, self.disks()) {
                continue;
            }
            let p = map.screen(c);
            if !area.has(p.0, p.1) {
                continue;
            }
            let radius = map.view_scale(c.z) * body.radius();
            let color = mix(tint(body), WHITE, 0.23);
            if radius < 3. && ship.is_none_or(|s| distance_sq(p, s) > 16. * 16.) {
                g.circle(p.0, p.1, 5., DARK);
                g.circle(p.0, p.1, 3.5, color);
            }
            if !map.show_paths && body == host {
                g.ring(p.0, p.1, 8., 1.5, GOLD);
            }
            if radius < 80. || distance_sq(p, (g.mx, g.my)) < 35. * 35. {
                // Reserve every marker before placing the first label.
                tags.reserve(rect(p.0 - 8., p.1 - 8., 16., 16.));
                labels[body as usize] = Some((body, p, color));
            }
        }
        for (body, p, color) in labels.into_iter().flatten() {
            tags.callout(g, area, p, world_name(body), mix(color, WHITE, 0.55));
        }
    }
}

impl Chart {
    pub(crate) fn focus_system(&mut self) {
        self.select_focus(Focus::System);
    }

    pub(super) fn world_info(&mut self, g: &mut Canvas, body: Body) {
        let outer = body
            .children()
            .last()
            .copied()
            .filter(|_| body != Body::Solis);
        let r = rect(14., 107., 185., if outer.is_some() { 155. } else { 119. });
        g.rounded(r, 5., DARK);
        let (x, right) = (r.x + 12., r.right() - 12.);
        let kind = match body.parent() {
            None => "Star",
            Some(Body::Solis) if !body.is_solid() => "Gas giant",
            Some(Body::Solis) => "Planet",
            _ => "Moon",
        };
        g.txt(
            x,
            r.y + 9.,
            14.,
            mix(tint(body), WHITE, 0.35),
            BOLD,
            world_name(body),
        );
        g.right(right, r.y + 10., 12., WHITE, NORMAL, kind);
        for (i, label) in ["Orbits", "Radius", "Gravity", "Atmosphere"]
            .into_iter()
            .enumerate()
        {
            g.txt(x, r.y + 33. + i as f32 * 20., 12., MUTED, NORMAL, label);
        }
        g.right(
            right,
            r.y + 33.,
            12.,
            WHITE,
            MONO,
            body.parent().map_or("--", Body::name),
        );
        g.right(
            right,
            r.y + 53.,
            12.,
            WHITE,
            MONO,
            format_args!("{:.0} km", body.radius() / 1000.),
        );
        g.right(
            right,
            r.y + 73.,
            12.,
            WHITE,
            MONO,
            format_args!(
                "{:.3} g",
                body.mu() / body.radius().powi(2) / astral_explorers::flight::G0
            ),
        );
        if body.atmosphere() > 0. {
            g.right(
                right,
                r.y + 93.,
                12.,
                WHITE,
                MONO,
                format_args!("{:.0} km", body.atmosphere() / 1000.),
            );
        } else {
            g.right(right, r.y + 93., 12., WHITE, MONO, "Vacuum");
        }
        if let Some(moon) = outer
            && key(g, rect(x, r.y + 117., 161., 28.), "SHOW MOONS", false)
        {
            self.camera.release_focus();
            self.camera.magnify(body.radius() / moon.orbit_radius());
        }
    }

    pub(super) fn world_selector(&mut self, g: &mut Canvas, primary: Body) {
        let current = match self.focus {
            Focus::System => Body::Solis,
            Focus::Body(body) => body,
            _ => primary,
        };
        let x = g.w - 254.;
        if key(
            g,
            rect(x, 59., 82., 30.),
            "SYSTEM",
            self.focus == Focus::System,
        ) {
            self.focus_system();
        }
        let name = rect(x + 122., 59., 94., 30.);
        if key(
            g,
            name,
            world_name(current),
            self.focus == Focus::Body(current),
        ) {
            self.focus_body(current);
        }
        let order = Body::ORBIT_ORDER;
        for (left, label, shortcut, step) in
            [(86., "<", b'[', order.len() - 1), (220., ">", b']', 1)]
        {
            if key(g, rect(x + left, 59., 32., 30.), label, false) || g.hit(shortcut) {
                let index = order.iter().position(|&b| b == current).unwrap();
                self.focus_body(order[(index + step) % order.len()]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        platform::{Frame, test_input},
        view_bytes::{Input, Output},
    };
    use astral_explorers::craft::Craft;

    const AREA: Rect = rect(210., 105., 925., 500.);

    #[test]
    fn system_fits_planets_and_shows_moons_at_parent_scale() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let mut camera = MapCamera::default();
        let frame = Reference::new(&f, Focus::System);
        let map = camera.view(AREA, Focus::System, frame, &f, &[], false);
        assert!(!map.overview() && !map.show_paths);
        let mut output = Frame::default();
        let input = test_input();
        let mut canvas = Canvas::new(&mut output, &input);
        let worlds = Worlds::new(&map, frame);
        worlds.orbits(&mut canvas, &map, 0.);
        assert!(canvas.f.vertices.len() > 500);
        worlds.markers(&mut canvas, &map, AREA, &mut Tags::default(), None, f.body);
        for &planet in Body::Solis.children() {
            let p = map.project(frame.center(planet)).unwrap();
            assert!(AREA.has(p.0, p.1));
            assert_eq!(map.pick_body(p, frame), Some(planet));
            assert!(
                canvas
                    .f
                    .texts
                    .iter()
                    .any(|t| t.text.eq_ignore_ascii_case(planet.name())),
                "{planet:?}"
            );
            let Some(outer) = planet.children().last() else {
                continue;
            };
            let focus = Focus::Body(planet);
            let local = Reference::new(&f, focus);
            camera.release_focus();
            camera.magnify(planet.radius() / outer.orbit_radius());
            let close = camera.view(AREA, focus, local, &f, &[], false);
            for &moon in planet.children() {
                assert!(!map.resolved(moon) && close.resolved(moon));
                let p = close.project(local.center(moon)).unwrap();
                assert!(AREA.has(p.0, p.1));
                assert_eq!(close.pick_body(p, local), Some(moon));
            }
        }
    }

    #[test]
    fn every_world_can_be_focused_cycled_and_restored() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let mut chart = Chart::default();
        chart.focus_system();
        for body in Body::ORBIT_ORDER {
            let mut output = Frame::default();
            let mut input = test_input();
            if body == Body::Solis {
                input.pressed = true;
                input.mx = input.width - 100.;
                input.my = 74.;
            } else {
                input.hits[b']' as usize] = 1;
            }
            chart.world_selector(&mut Canvas::new(&mut output, &input), f.body);
            assert!(chart.focus == Focus::Body(body), "{body:?}");
            let frame = Reference::new(&f, chart.focus);
            let map = chart.camera.view(AREA, chart.focus, frame, &f, &[], false);
            assert_eq!(
                map.project(frame.center(body)),
                Some((AREA.cx(), AREA.cy()))
            );
            assert_eq!(map.pick_body((AREA.cx(), AREA.cy()), frame), Some(body));
            chart.flown.push((Sample { body, ..f.sample() }, None));
            let mut bytes = Output::default();
            chart.save_pose(&mut bytes);
            let mut data = Input(&bytes.0);
            let restored = Chart::load_pose(&mut data, f.time).unwrap();
            assert!(restored.focus == chart.focus && data.0.is_empty());
            assert_eq!(restored.flown, chart.flown);
        }
    }
}
