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
            let radius = map.orbit_span(parent, body.orbit_radius());
            if radius < 12. || radius > g.w as f64 * 6. {
                continue;
            }
            // A quarter-turn provides the tangent in the actual inclined plane.
            let center = self.centers[parent as usize];
            let axes =
                [time, time + body.period() * 0.25].map(|t| map.view_vector(body.orbit_offset(t)));
            let color = mix(tint(body), 0xabc5e8ff, 0.55);
            map.circle(viewport, center, axes, |from, to| {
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
    pub(super) fn track(&mut self, focus: Focus, f: &Flight) {
        self.select_focus(focus);
        let sample = if focus == Focus::Target {
            self.map_target(f).unwrap()
        } else {
            f.sample()
        };
        self.camera.track(focus, sample);
    }

    // Cycle only reachable burns. Looking at a different node must not
    // change the selected burn, SAS direction or scheduled warp stop.
    pub(super) fn focus_keys(&mut self, g: &Canvas, f: &Flight) {
        if g.hit(b'`') {
            self.track(Focus::Craft, f);
        } else if g.hit(b'\t') {
            let reverse =
                g.i.hits[crate::platform::SHIFT_TAB] != 0 || g.i.keys[crate::platform::SHIFT] != 0;
            let targets = std::iter::once(Focus::Craft)
                .chain(self.planner.reachable().map(Focus::Node))
                .chain(self.map_target(f).map(|_| Focus::Target))
                .chain(Body::ORBIT_ORDER.into_iter().map(Focus::Body));
            let current = match self.focus {
                Focus::Path => Focus::Craft,
                Focus::System => Focus::Body(Body::Sun),
                focus => focus,
            };
            let mut previous = targets.clone().next_back().unwrap();
            let mut next = Focus::Craft;
            for focus in targets {
                if reverse && focus == current {
                    next = previous;
                    break;
                }
                if !reverse && previous == current {
                    next = focus;
                    break;
                }
                previous = focus;
            }
            self.track(next, f);
        }
    }

    pub(super) fn double_click(
        &self,
        g: &mut Canvas,
        area: Rect,
        map: &Projection,
        frame: Reference,
        f: &Flight,
    ) -> Option<Focus> {
        if !g.i.pressed
            || g.i.hits[crate::platform::DOUBLE_CLICK] == 0
            || !g.over(area)
            || map.overview()
            || self.body_menu.is_some()
            || self.planner.active()
                && (g.over(node_controls::PANEL) || g.over(planner::FOCUS_BUTTON))
        {
            return None;
        }
        let cursor = (g.mx, g.my);
        let near = |s| {
            map.project(frame.position(s))
                .is_some_and(|p| distance_sq(p, cursor) <= 144.)
        };
        let focus = if let Some(i) = self.planner.pressed_node(g, area, map) {
            Focus::Node(i)
        } else if map.show_paths && near(f.sample()) {
            Focus::Craft
        } else if let Some(marker) = self.vessels.hit(cursor) {
            marker.target.then_some(Focus::Target)?
        } else {
            Focus::Body(map.pick_body(cursor, frame)?)
        };
        // The same press can't also create a maneuver underneath the target.
        (g.mx, g.my) = (-1000., -1000.);
        Some(focus)
    }

    pub(crate) fn focus_system(&mut self) {
        self.select_focus(Focus::System);
    }

    pub(super) fn world_info(&mut self, g: &mut Canvas, body: Body) {
        let outer = body
            .children()
            .last()
            .copied()
            .filter(|_| body != Body::Sun);
        let pressure_limit = body.pressure_limit_atm().filter(|_| body != Body::Sun);
        let pressure_row = if pressure_limit.is_some() { 20. } else { 0. };
        let height = if outer.is_some() { 155. } else { 119. } + pressure_row;
        let r = rect(14., 107., 185., height);
        g.rounded(r, 5., DARK);
        let (x, right) = (r.x + 12., r.right() - 12.);
        let kind = match body.parent() {
            None => "Star",
            Some(Body::Sun) if matches!(body, Body::Ceres | Body::Pluto) => "Dwarf planet",
            Some(Body::Sun) if body == Body::Vesta => "Asteroid",
            Some(Body::Sun) if matches!(body, Body::Uranus | Body::Neptune) => "Ice giant",
            Some(Body::Sun) if !body.is_solid() => "Gas giant",
            Some(Body::Sun) => "Planet",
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
        if let Some(limit) = pressure_limit {
            g.txt(x, r.y + 113., 12., MUTED, NORMAL, "Pressure limit");
            g.right(
                right,
                r.y + 113.,
                12.,
                WHITE,
                MONO,
                format_args!("{limit} atm"),
            );
        }
        if let Some(moon) = outer
            && key(
                g,
                rect(x, r.y + 117. + pressure_row, 161., 28.),
                "SHOW MOONS",
                false,
            )
        {
            self.camera.release_focus();
            self.camera.magnify(body.radius() / moon.orbit_radius());
        }
    }

    pub(super) fn world_selector(&mut self, g: &mut Canvas, primary: Body) {
        let current = match self.focus {
            Focus::System => Body::Sun,
            Focus::Body(body) => body,
            _ => primary,
        };
        match selector(g, (g.w - 254., 59.), self.focus, current) {
            Some(Focus::System) => self.focus_system(),
            Some(Focus::Body(body)) => self.focus_body(body),
            _ => {}
        }
    }
}

/// Both maps share the same system button and order of planets and moons.
pub(super) fn selector(
    g: &mut Canvas,
    (x, y): Point,
    focus: Focus,
    current: Body,
) -> Option<Focus> {
    let mut picked = None;
    if key(g, rect(x, y, 82., 30.), "SYSTEM", focus == Focus::System) {
        picked = Some(Focus::System);
    }
    let name = rect(x + 122., y, 94., 30.);
    if key(g, name, world_name(current), focus == Focus::Body(current)) {
        picked = Some(Focus::Body(current));
    }
    let order = Body::ORBIT_ORDER;
    for (left, label, shortcut, step) in [(86., "<", b'[', order.len() - 1), (220., ">", b']', 1)] {
        if key(g, rect(x + left, y, 32., 30.), label, false) || g.hit(shortcut) {
            let index = order.iter().position(|&b| b == current).unwrap();
            picked = Some(Focus::Body(order[(index + step) % order.len()]));
        }
    }
    picked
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
    fn body_card_pressure_limits_fit_and_show_moons_remains_clickable() {
        use crate::{platform::measure, ui_scale::UiScale};

        let text_right = |t: &crate::platform::Text| t.x + measure(&t.text, t.size, t.font);
        for scale in [UiScale::MIN, UiScale::MAX] {
            for (body, kind, pressure, moons) in [
                (Body::Jupiter, "Gas giant", Some("8 atm"), true),
                (Body::Saturn, "Gas giant", Some("8 atm"), true),
                (Body::Uranus, "Ice giant", Some("6 atm"), true),
                (Body::Neptune, "Ice giant", Some("7 atm"), true),
                (Body::Earth, "Planet", None, true),
                (Body::Moon, "Moon", None, false),
            ] {
                let mut chart = Chart {
                    focus: Focus::Body(body),
                    ..Chart::default()
                };
                chart.camera.set_view(48., 35., 2.);
                let mut frame = Frame::default();
                let input = test_input();
                let mut canvas = Canvas::scaled(&mut frame, &input, scale);
                chart.world_info(&mut canvas, body);
                let factor = canvas.scale;
                let text = &canvas.f.texts[..canvas.text_count];
                assert_eq!(
                    text.len(),
                    10 + usize::from(moons) + 2 * usize::from(pressure.is_some())
                );
                let extra = if pressure.is_some() { 20. } else { 0. };
                let card = rect(14., 107., 185., if moons { 155. } else { 119. } + extra);
                for t in text {
                    assert!(t.x >= card.x * factor - 0.01, "{:?}: {}", body, t.text);
                    assert!(text_right(t) <= card.right() * factor + 0.01);
                    assert!(t.y >= card.y * factor && t.y + t.size <= card.bottom() * factor);
                    assert!(text_right(t) <= input.width && t.y + t.size <= input.height);
                }
                let label = |name: &str| text.iter().find(|t| t.text == name).unwrap();
                assert!(text_right(label(world_name(body))) < label(kind).x);
                for name in ["Orbits", "Radius", "Gravity", "Atmosphere"] {
                    let left = label(name);
                    let right = text.iter().find(|t| t.y == left.y && t.x > left.x).unwrap();
                    assert!(text_right(left) < right.x, "{body:?}: {name}");
                }
                if let Some(pressure) = pressure {
                    let left = label("Pressure limit");
                    let right = label(pressure);
                    assert_eq!(left.y, right.y);
                    assert!(text_right(left) < right.x, "{body:?}: Pressure limit");
                    assert!(left.y > label("Atmosphere").y + left.size);
                    assert!(left.y + left.size < label("SHOW MOONS").y);
                } else {
                    assert!(!text.iter().any(|t| t.text == "Pressure limit"));
                }
                if moons {
                    assert!(!text.iter().any(|t| t.text == "Vacuum"));
                } else {
                    assert_eq!(label("Vacuum").y, label("Atmosphere").y);
                }
                let mut mouse = test_input();
                if moons {
                    let button = label("SHOW MOONS");
                    let hit = rect(26., 224. + extra, 161., 28.);
                    assert!(
                        button.x >= hit.x * factor && text_right(button) <= hit.right() * factor
                    );
                    assert!(
                        button.y >= hit.y * factor
                            && button.y + button.size <= hit.bottom() * factor
                    );
                    mouse.mx = (button.x + text_right(button)) / 2.;
                    mouse.my = button.y + button.size / 2.;
                } else {
                    assert!(!text.iter().any(|t| t.text == "SHOW MOONS"));
                    mouse.mx = 106.5 * factor;
                    mouse.my = 238. * factor;
                }
                mouse.pressed = true;
                let mut before = Output::default();
                chart.save_pose(&mut before);
                chart.world_info(&mut Canvas::scaled(&mut frame, &mouse, scale), body);
                let mut after = Output::default();
                chart.save_pose(&mut after);
                assert_eq!(before.0 != after.0, moons);
                assert!(chart.focus == Focus::Body(body));
            }
        }
    }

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
        for &planet in Body::Sun.children() {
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
                assert!(!map.resolved(moon) && close.resolved(moon), "{moon:?}");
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
            if body == Body::Sun {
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

    #[test]
    fn map_buttons_still_fit_after_orbiting_and_double_clicking() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let initial = f.sample();
        let mut chart = Chart::default();
        let mut frame = Frame::default();
        let mut draw = |chart: &mut Chart, input: crate::platform::Input| {
            let mut g = Canvas::new(&mut frame, &input);
            chart.draw(&mut g, &f, false);
            g.f.scene
        };
        let mut input = test_input();
        input.keys[crate::platform::LEFT] = 1;
        input.dt = 0.1;
        let tilted = draw(&mut chart, input);
        assert!((tilted[20] - 0.1_f32.sin()).abs() < 1e-6);
        let click = |x, y| crate::platform::Input {
            mx: x,
            my: y,
            pressed: true,
            down: true,
            ..test_input()
        };
        let panel = map_panel(test_input().width);
        draw(&mut chart, click(panel.x + 134., panel.y + 50.));
        assert!(chart.focus == Focus::Path);
        let settled = crate::platform::Input {
            dt: 0.,
            ..test_input()
        };
        draw(&mut chart, settled.clone());
        draw(&mut chart, click(panel.x + 37., panel.y + 50.));
        assert!(chart.focus == Focus::Craft);
        draw(&mut chart, click(test_input().width - 218., 72.));
        assert!(chart.focus == Focus::System);
        let scene = draw(&mut chart, settled.clone());
        // Earth's coordinates are in the same camera space sent to Metal.
        let x = scene[16] + scene[18] * scene[8] / scene[10];
        let y = scene[17] - scene[18] * scene[9] / scene[10];
        let mut twice = click(x, y);
        twice.hits[crate::platform::DOUBLE_CLICK] = 1;
        draw(&mut chart, twice);
        assert!(chart.focus == Focus::Body(Body::Earth));
        assert!(chart.selected_node().is_none());
        let mut reset = test_input();
        reset.hits[b'`' as usize] = 1;
        draw(&mut chart, reset);
        assert!(chart.focus == Focus::Craft);
        assert_eq!(f.sample(), initial);
    }

    #[test]
    fn parent_orbit_switch_keeps_the_focused_moon_and_selected_burn() {
        use crate::ui_scale::UiScale;

        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut chart = Chart::default();
            chart.add_node(Maneuver {
                time: 150.,
                prograde: 2.,
                ..Default::default()
            });
            chart.refresh(&f);
            chart.focus_body(Body::Moon);
            let selected = chart.selected_node().unwrap();
            let mut frame = Frame::default();
            let mut input = test_input();
            let panel = map_panel(input.width / scale.factor());
            input.mx = panel.cx() * scale.factor();
            input.my = (panel.y + 333.) * scale.factor();
            assert!(!chart.rotate_parent);
            for (rotating, label) in [(true, "ROTATING FRAME"), (false, "PARENT ORBITS")] {
                input.pressed = true;
                input.down = true;
                chart.draw(&mut Canvas::scaled(&mut frame, &input, scale), &f, false);
                input.pressed = false;
                input.down = false;
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                chart.draw(&mut g, &f, false);
                assert!(g.f.texts[..g.text_count].iter().any(|t| t.text == label));
                assert_eq!(chart.rotate_parent, rotating);
                assert!(chart.focus == Focus::Body(Body::Moon));
                assert_eq!(chart.selected_node(), Some(selected));
                let end = chart.coast.data.samples.last().unwrap();
                let fixed = end.pos - moon_pos(f.time);
                let displayed = *chart.coast.points.last().unwrap();
                assert_eq!((displayed - fixed).len() > 1., rotating);
                assert!(((displayed + moon_pos(f.time)).len() - end.local_radius()).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn tab_focus_is_independent_of_burn_selection_and_round_trips() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut chart = Chart::default();
        for time in [150., 350.] {
            chart.add_node(Maneuver {
                time,
                prograde: 2.,
                ..Default::default()
            });
        }
        chart.refresh(&f);
        let selected = chart.selected_node();
        let cue = chart.target();
        let tab = |chart: &mut Chart, reverse| {
            let mut input = test_input();
            input.hits[b'\t' as usize] = 1;
            input.hits[crate::platform::SHIFT_TAB] = u8::from(reverse);
            chart.focus_keys(&Canvas::new(&mut Frame::default(), &input), &f);
        };
        tab(&mut chart, false);
        assert!(chart.focus == Focus::Node(0));
        let mut bytes = Output::default();
        chart.save_pose(&mut bytes);
        let mut restored = Chart::load_pose(&mut Input(&bytes.0), f.time).unwrap();
        restored.refresh(&f);
        assert!(restored.focus == chart.focus);
        assert_eq!(restored.selected_node(), selected);
        tab(&mut restored, false);
        assert!(restored.focus == Focus::Node(1));
        tab(&mut restored, false);
        assert!(restored.focus == Focus::Body(Body::Sun));
        tab(&mut restored, true);
        assert!(restored.focus == Focus::Node(1));
        assert_eq!(restored.target(), cue);
        restored.add_node(Maneuver {
            time: 50.,
            ..Default::default()
        });
        assert!(restored.focus == Focus::Node(2));
        restored.remove_selected_node(&f);
        assert!(restored.focus == Focus::Node(1));
        tab(&mut restored, true);
        tab(&mut restored, true);
        assert!(restored.focus == Focus::Craft);
        tab(&mut restored, true);
        assert!(restored.focus == Focus::Body(*Body::ORBIT_ORDER.last().unwrap()));
    }
}
