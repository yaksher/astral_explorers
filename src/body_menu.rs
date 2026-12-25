//! Pick the nearest rendered sphere, even when zoom places its center off screen.
use super::*;
use map_camera::Projection;

#[derive(Clone, Copy)]
pub(super) struct BodyMenu {
    body: Body,
    anchor: Point,
    pub bounds: Rect,
}

impl BodyMenu {
    fn new(body: Body, anchor: Point, area: Rect) -> Self {
        let x = (anchor.0 + 12.).clamp(area.x + 40., area.right() - 144.);
        let y = (anchor.1 + 8.).clamp(area.y, area.bottom() - 67.);
        Self {
            body,
            anchor,
            bounds: rect(x, y, 140., 65.),
        }
    }

    fn button(self) -> Rect {
        rect(self.bounds.x + 6., self.bounds.y + 28., 128., 31.)
    }

    pub fn draw(self, g: &mut Canvas) {
        let r = self.bounds;
        panel(g, r);
        g.txt(r.x + 12., r.y + 8., 12., ORBIT, BOLD, world_name(self.body));
        key(g, self.button(), "Focus View", false);
    }
}

/// All patches of the first future visit, including burns inside the sphere.
fn visit(track: &Track, body: Body) -> Option<std::ops::Range<usize>> {
    let data = &track.data;
    let primary = |i: usize| data.samples[data.patches[i].samples.start].body;
    let mut changes = (1..data.patches.len()).filter(|&i| primary(i) != primary(i - 1));
    let start = changes.find(|&i| primary(i) == body)?;
    Some(start..changes.next().unwrap_or(data.patches.len()))
}

/// A burn can split the approach across patches. Fit the closest point
/// and any capture orbit without including the distant transfer legs.
fn encounter_radius(track: &Track, body: Body) -> Option<f64> {
    let data = &track.data;
    let mut closest = f64::INFINITY;
    let mut farthest_apo: f64 = 0.;
    for patch in &data.patches[visit(track, body)?] {
        let samples = &data.samples[patch.samples.clone()];
        for s in [samples.first(), samples.last(), patch.apsides.peri.as_ref()]
            .into_iter()
            .flatten()
        {
            closest = closest.min(s.local_radius());
        }
        if let Some(apo) = patch.apsides.apo {
            farthest_apo = farthest_apo.max(apo.local_radius());
        }
    }
    Some(closest.max(farthest_apo))
}

/// Show the incoming conic, or the result of the last burn in this visit.
/// The same patch supplies the values and the hover targets in the panel.
#[derive(Clone, Copy)]
pub(super) struct ProjectedOrbit {
    pub sample: Sample,
    pub patch: usize,
    pub path: Path,
    pub entry: f64,
    pub impact: Option<f64>,
}

impl Chart {
    pub(super) fn projected_orbit(&self) -> Option<ProjectedOrbit> {
        let Focus::Body(body) = self.focus else {
            return None;
        };
        let orbit = |track: &Track, burn: usize, path| {
            let data = &track.data;
            let range = visit(track, body)?;
            let patch = range.end - 1;
            let arc = &data.patches[patch];
            (arc.burns >= burn).then(|| ProjectedOrbit {
                sample: data.samples[arc.samples.start],
                patch,
                path,
                entry: data.samples[data.patches[range.start].samples.start].time,
                impact: data
                    .impact
                    .filter(|_| range.end == data.patches.len())
                    .map(|s| s.time),
            })
        };
        self.planner
            .preview_start()
            .and_then(|burn| orbit(&self.planner.track, burn, Path::Planned(burn)))
            .or_else(|| orbit(&self.coast, 0, Path::Pilot))
    }

    pub(crate) fn focus_body(&mut self, body: Body) {
        self.select_focus(Focus::Body(body));
        // Fit once on selection. Further edits should move the path under
        // the cursor without changing the scale the pilot just chose.
        let mut radius = encounter_radius(&self.coast, body).unwrap_or(body.radius());
        if self.planner.preview_start().is_some()
            && let Some(planned) = encounter_radius(&self.planner.track, body)
        {
            radius = radius.max(planned);
        }
        self.camera
            .magnify(body.radius() / radius.max(body.radius()));
    }

    pub(crate) fn dismiss_body_menu(&mut self) -> bool {
        self.body_menu.take().is_some()
    }

    /// Leave the initial right press available for orbiting the camera.
    /// Mask left clicks through a popup before the trajectory editor sees them.
    pub(super) fn body_input(
        &mut self,
        g: &mut Canvas,
        area: Rect,
        map: &Projection,
        frame: Reference,
    ) -> Option<Body> {
        let cursor = (g.mx, g.my);
        if g.i.right_pressed {
            self.body_menu = None;
            if !map.overview()
                && g.over(area)
                && !(self.planner.active()
                    && (g.over(node_controls::PANEL) || g.over(planner::FOCUS_BUTTON)))
                && self.planner.pressed_node(g, area, map).is_none()
                && let Some(body) = map.pick_body(cursor, frame)
            {
                self.body_menu = Some(BodyMenu::new(body, cursor, area));
            }
            return None;
        }
        let menu = self.body_menu?;
        if g.i.scroll != 0.
            || g.i.right_down && distance_sq(menu.anchor, cursor) > 16.
            || map.overview()
        {
            self.body_menu = None;
            return None;
        }
        if g.i.pressed {
            self.body_menu = None;
            let selected = g.over(menu.button());
            if selected || g.over(area) {
                (g.mx, g.my) = (-1000., -1000.);
            }
            return selected.then_some(menu.body);
        }
        if g.over(menu.bounds) {
            (g.mx, g.my) = (-1000., -1000.);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};
    use astral_explorers::craft::Craft;

    fn area() -> Rect {
        rect(210., 105., 925., 500.)
    }

    fn draw(chart: &mut Chart, f: &Flight, input: Input) -> Frame {
        let mut output = Frame::default();
        chart.draw(&mut Canvas::new(&mut output, &input), f, false);
        output
    }

    #[test]
    fn self_tracks_an_accelerating_craft_after_zoom_and_rotation() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.set_autopilot(true);
        f.launch();
        let mut chart = Chart::default();
        assert!(chart.focus == Focus::Craft);
        chart.camera.set_view(48., 35., 4.);
        let mut scale = None;
        for _ in 0..3 {
            let initial = f.vel;
            f.step(10.);
            assert!(f.under_thrust() && (f.vel - initial).len() > 1.);
            let frame = Reference::new(&f, chart.focus);
            let map = chart
                .camera
                .view(area(), chart.focus, frame, &f, &[], false);
            let ship = map.project(frame.position(f.sample())).unwrap();
            assert_eq!(ship, (area().cx(), area().cy()));
            assert_eq!(*scale.get_or_insert(map.scale), map.scale);
        }
    }

    #[test]
    fn focused_encounter_keeps_lunar_periapsis_visible_and_clickable() {
        use astral_explorers::flight::EARTH_G;
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        f.pos = Vec3::Y * (EARTH_RADIUS + 100_000.);
        f.vel = Vec3::X * (EARTH_G * EARTH_RADIUS.powi(2) / (EARTH_RADIUS + 100_000.)).sqrt();
        let mut chart = Chart::default();
        chart.add_node(Maneuver {
            time: 930.,
            prograde: 3170.,
            ..Default::default()
        });
        draw(&mut chart, &f, test_input());
        let peri = chart.planner.track.data.patches[2].apsides.peri.unwrap();
        assert_eq!(peri.body, Body::Moon);
        assert!(encounter_radius(&chart.coast, Body::Moon).is_none());
        chart.focus_body(Body::Moon);
        // Finish the focus transition before testing the settled pass.
        let pass = draw(
            &mut chart,
            &f,
            Input {
                dt: 0.,
                ..test_input()
            },
        );
        for text in ["MOON PASS", "PLAN", "797.37 km", "ENTRY"] {
            assert!(pass.texts.iter().any(|t| t.text == text), "{text}");
        }
        let frame = Reference::new(&f, chart.focus);
        let map = chart
            .camera
            .view(area(), chart.focus, frame, &f, &[], false);
        let point = map.project(peri.pos - moon_pos(peri.time)).unwrap();
        assert!(area().has(point.0, point.1));
        assert!(map.scale * peri.local_radius() < f64::from(area().h / 2.));
        let mut input = test_input();
        (input.mx, input.my) = point;
        let mut output = Frame::default();
        let pick = chart
            .planner
            .track
            .pick(&map, &Canvas::new(&mut output, &input), &f, 1)
            .unwrap();
        assert!((pick.time - peri.time).abs() < 0.01);
        assert!(chart.pins.iter().any(|pin| {
            pin.primary
                && pin.color == PLAN
                && pin.points[1]
                    .is_some_and(|(p, s)| s.time == peri.time && distance_sq(p, point) < 0.01)
        }));
        draw(
            &mut chart,
            &f,
            Input {
                mx: point.0,
                my: point.1,
                pressed: true,
                down: true,
                ..test_input()
            },
        );
        let (i, node) = chart.selected_node().unwrap();
        assert_eq!((i, node.time), (1, peri.time));
        draw(&mut chart, &f, test_input());
        let track = &chart.planner.track;
        let patch = track
            .data
            .patches
            .iter()
            .find(|p| p.burns == i + 1)
            .unwrap();
        assert!((track.points[patch.samples.start] - peri.local()).len() < 0.001);
        let after = chart
            .camera
            .view(area(), chart.focus, frame, &f, &[], false);
        assert_eq!(map.scale, after.scale);
        assert_eq!(f.body, Body::Earth);
        chart.follow_craft();
        let live = draw(&mut chart, &f, test_input());
        assert!(live.texts.iter().any(|t| t.text == "ORBITAL MAP"));
        assert!(chart.projected_orbit().is_none());
    }

    #[test]
    fn focused_encounter_uses_the_coast_for_both_arrival_directions() {
        let v = astral_explorers::flight::moon_vel(0.);
        for (from, to, direction) in [
            (Body::Earth, Body::Moon, 1.),
            (Body::Moon, Body::Earth, -1.),
        ] {
            let mut f = Flight::try_new(&Craft::default()).unwrap();
            f.orbit_test();
            f.body = from;
            f.pos = moon_pos(0.) + v.normalized() * (direction * MOON_SOI + 1000.);
            f.vel = v * 0.5;
            let mut chart = Chart::default();
            chart.refresh(&f);
            chart.focus_body(to);
            let ui = draw(&mut chart, &f, test_input());
            let pass = chart.projected_orbit().unwrap();
            assert_eq!(pass.sample.body, to);
            assert_eq!(pass.entry, pass.sample.time);
            assert!(ui.texts.iter().any(|t| t.text == "COAST"));
            let path = &chart.coast;
            let i = path.data.patches[pass.patch].samples.start;
            assert!((path.points[i] - pass.sample.local()).len() < 1e-6);
            let incoming = path.data.samples[i - 1];
            let expected = if from == Body::Earth {
                // The parent arc ends relative to Earth's current center.
                incoming.local() + Body::Earth.relative_position(to, f.time)
            } else {
                pass.sample.local()
            };
            assert!((path.points[i - 1] - expected).len() < 1e-6);
            if to == Body::Moon {
                assert_eq!(pass.impact, Some(path.data.impact.unwrap().time));
                assert!(ui.texts.iter().any(|t| t.text == "IMPACT"));
            }
        }
    }

    #[test]
    fn right_click_focuses_either_body_and_drag_cancels_the_menu() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let mut chart = Chart::default();
        for body in [Body::Earth, Body::Moon] {
            chart.focus_body(Body::Earth);
            chart.camera.magnify(EARTH_RADIUS / MOON_ORBIT);
            let frame = Reference::new(&f, chart.focus);
            let map = chart
                .camera
                .view(area(), chart.focus, frame, &f, &[], false);
            let (mx, my) = map.project(frame.center(body)).unwrap();
            let open = |chart: &mut Chart| {
                draw(
                    chart,
                    &f,
                    Input {
                        mx,
                        my,
                        right_pressed: true,
                        right_down: true,
                        ..test_input()
                    },
                )
            };
            open(&mut chart);
            assert_eq!(chart.body_menu.unwrap().body, body);
            draw(
                &mut chart,
                &f,
                Input {
                    mx: mx + 15.,
                    my,
                    right_down: true,
                    ..test_input()
                },
            );
            assert!(chart.body_menu.is_none());
            draw(&mut chart, &f, test_input());
            chart.camera = MapCamera::default();
            chart.camera.magnify(EARTH_RADIUS / MOON_ORBIT);
            let output = open(&mut chart);
            let button = output
                .texts
                .iter()
                .find(|t| t.text == "Focus View")
                .unwrap();
            draw(
                &mut chart,
                &f,
                Input {
                    mx: button.x + 6.,
                    my: button.y + 5.,
                    pressed: true,
                    down: true,
                    ..test_input()
                },
            );
            assert!(chart.focus == Focus::Body(body));
            assert!(chart.body_menu.is_none() && !chart.planner.active());
            chart.follow_craft();
            assert!(chart.focus == Focus::Craft);
        }
    }
}
