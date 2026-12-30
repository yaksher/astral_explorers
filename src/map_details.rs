//! Keep a reference to the event, never its old screen position or countdown.
use super::*;
use map_camera::Projection;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Apsis(usize),
    Impact,
    Crossing { from: Body },
    Point(f64),
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Id {
    path: Path,
    body: Body,
    patch: usize,
    kind: Kind,
}

pub(super) struct Pin {
    id: Id,
    bounds: Option<Rect>,
    incoming: bool,
}

fn toggle(pins: &mut Vec<Pin>, id: Id) {
    if let Some(i) = pins.iter().position(|pin| pin.id == id) {
        pins.remove(i);
    } else {
        pins.push(Pin {
            id,
            bounds: None,
            incoming: false,
        });
    }
}

impl Id {
    pub fn apsis(path: Path, body: Body, patch: usize, i: usize) -> Self {
        Self {
            path,
            body,
            patch,
            kind: Kind::Apsis(i),
        }
    }
    pub fn impact(path: Path, body: Body, patch: usize) -> Self {
        Self {
            path,
            body,
            patch,
            kind: Kind::Impact,
        }
    }
    pub fn crossing(path: Path, event: &map_track::Encounter) -> Self {
        Self {
            path,
            body: event.sample.body,
            patch: event.patch,
            kind: Kind::Crossing { from: event.from },
        }
    }
    /// The same crossing has one physical state but may have two display
    /// positions. Keep a single marker wherever the two symbols would overlap.
    pub fn marker_points(
        self,
        map: &Projection,
        s: Sample,
        visible: impl Fn(Vec3, Point) -> bool,
    ) -> [Option<Point>; 2] {
        let project = |s| {
            let v = map.origin.position(s);
            map.project(v).filter(|&p| visible(v, p))
        };
        let first = project(s);
        let other = match self.kind {
            Kind::Crossing { from } if map.origin.anchor(from) != map.origin.anchor(s.body) => {
                project(Sample { body: from, ..s }).filter(|&p| {
                    first.is_none_or(|q| distance_sq(p, q) >= (2. * CROSSING_RADIUS).powi(2))
                })
            }
            _ => None,
        };
        [first, other]
    }
    pub fn color(self, origin: Body) -> Color {
        match self.kind {
            Kind::Crossing { from } => self.path.color(self.patch - 1, from, origin),
            _ => self.path.color(self.patch, self.body, origin),
        }
    }
    fn sample(self, chart: &Chart, f: &Flight) -> Option<Sample> {
        let track = match self.path {
            Path::Pilot => &chart.coast,
            Path::Target if !chart.partner.data.samples.is_empty() => &chart.partner,
            Path::Planned(n) if chart.planner.preview_start() == Some(n) => &chart.planner.track,
            _ => return None,
        };
        let data = &track.data;
        let patch = data.patches.get(self.patch)?;
        let s = match self.kind {
            Kind::Apsis(0) => patch.apsides.apo?,
            Kind::Apsis(_) => track.periapsis(self.patch)?,
            Kind::Impact if self.patch + 1 == data.patches.len() => data.impact?,
            Kind::Crossing { from }
                if data.samples[patch.samples.start.checked_sub(1)?].body == from =>
            {
                data.samples[patch.samples.start]
            }
            Kind::Point(t) => track.at_epoch(t, f.time)?.1,
            _ => return None,
        };
        (s.body == self.body && s.time >= f.time).then_some(s)
    }
}

impl Track {
    /// Find the point on the current forecast, including the wrapped end of
    /// a cached closed orbit. Never interpolate across an impulse.
    fn at_epoch(&self, t: f64, now: f64) -> Option<(usize, Sample)> {
        let samples = &self.data.samples;
        let last = *samples.last()?;
        if t < now
            || t > last.time && (!self.data.closed || t > now + (last.time - samples[0].time))
        {
            return None;
        }
        let i = samples.partition_point(|s| s.time <= t).checked_sub(1)?;
        let patch = self.data.patches.partition_point(|p| p.samples.end <= i);
        let a = samples[i];
        let s = if a.time == t {
            a
        } else if let Some(s) = a.coast_at(t) {
            s
        } else {
            let b = *samples.get(i + 1)?;
            let u = (t - a.time) / (b.time - a.time);
            Sample {
                pos: a.pos + (b.pos - a.pos) * u,
                time: t,
                ..a
            }
        };
        Some((patch, s))
    }
}

impl Chart {
    pub(super) fn clear_partner_pins(&mut self) {
        self.pins.retain(|pair| pair.path != Path::Target);
        self.details.retain(|pin| pin.id.path != Path::Target);
        self.pressed_pin = self.pressed_pin.filter(|(_, id)| id.path != Path::Target);
    }

    fn point_under_cursor(&self, g: &Canvas, f: &Flight, map: &Projection) -> Option<Id> {
        if f.status != Status::Flying
            || f.grounded()
            || self.body_menu.is_some()
            || self.planner.active()
                && (g.over(node_controls::PANEL) || g.over(planner::FOCUS_BUTTON))
        {
            return None;
        }
        let (path, track) = match self.planner.preview_start() {
            Some(n) => (Path::Planned(n), &self.planner.track),
            None => (Path::Pilot, &self.coast),
        };
        let pick = track.pick(map, g, f, 0).filter(|p| p.distance_sq <= 121.)?;
        let (patch, sample) = track.at_epoch(pick.time, f.time)?;
        Some(Id {
            path,
            patch,
            body: sample.body,
            kind: Kind::Point(pick.time),
        })
    }

    // Show right-click feedback immediately, but let the same gesture
    // turn into a camera drag even if it began exactly on the orbit.
    pub(super) fn drag_from_pin(&mut self, g: &Canvas) {
        if !g.i.right_down || g.i.right_pressed {
            self.pressed_pin = None;
        } else if let Some((start, id)) = self.pressed_pin
            && distance_sq(start, (g.i.mx, g.i.my)) > 16.
        {
            toggle(&mut self.details, id);
            self.pressed_pin = None;
            self.camera.start_right_drag(start);
        }
    }

    pub(super) fn draw_details(
        &mut self,
        g: &mut Canvas,
        f: &Flight,
        area: Rect,
        map: &Projection,
        mut hover: Option<Id>,
        allow: bool,
    ) -> Option<(Sample, Path)> {
        let mut pins = std::mem::take(&mut self.details);
        pins.retain(|pin| pin.id.sample(self, f).is_some());
        let right = allow && g.i.right_pressed;
        if allow && hover.is_none() {
            // A pinned point remains pickable between forecast refreshes.
            hover = pins
                .iter()
                .find(|pin| {
                    (right && pin.bounds.is_some_and(|r| g.over(r)))
                        || (g.over(area)
                            && pin.id.sample(self, f).is_some_and(|s| {
                                pin.id
                                    .marker_points(map, s, |_, _| true)
                                    .into_iter()
                                    .flatten()
                                    .any(|p| distance_sq(p, (g.mx, g.my)) <= 100.)
                            }))
                })
                .map(|pin| pin.id);
        }
        if right {
            if hover.is_none() && g.over(area) {
                hover = self.point_under_cursor(g, f, map);
            }
            if let Some(id) = hover {
                toggle(&mut pins, id);
                if g.over(area) && g.i.right_down {
                    self.pressed_pin = Some(((g.i.mx, g.i.my), id));
                }
                self.body_menu = None;
            }
        }
        let mut snap = None;
        let screen = rect(0., 0., g.w, g.h);
        let ship = map.project(map.origin.position(f.sample()));
        let mut draw = |id: Id, pin: Option<&mut Pin>| -> Option<Rect> {
            let s = id.sample(self, f)?;
            let conic_only = id.kind == Kind::Apsis(1)
                && matches!(id.path, Path::Planned(_))
                && self.planner.track.data.patches[id.patch]
                    .apsides
                    .peri
                    .is_none();
            let hot = Some(id) == hover;
            let points = id.marker_points(map, s, |_, p| match id.kind {
                Kind::Crossing { .. } => area.has(p.0, p.1),
                _ => hot || screen.has(p.0, p.1),
            });
            let mut incoming = pin.as_ref().is_some_and(|p| p.incoming);
            let pinned = pin.is_some();
            if hot {
                if let Some(p) = points[1] {
                    let cursor = (g.mx, g.my);
                    incoming =
                        points[0].is_none_or(|q| distance_sq(cursor, p) < distance_sq(cursor, q));
                    if let Some(pin) = pin {
                        pin.incoming = incoming;
                    }
                }
                // No physical event to schedule a maneuver at after impact.
                if !conic_only {
                    snap = Some((s, id.path));
                }
            }
            let [first, other] = points;
            let p = if incoming {
                other.or(first)
            } else {
                first.or(other)
            }?;
            let row = match id.kind {
                Kind::Apsis(i) if hot && g.over(apsis_row(g.w, i)) => Some(apsis_row(g.w, i)),
                _ => None,
            };
            for point in points.into_iter().flatten() {
                let radius = if ship.is_some_and(|ship| distance_sq(ship, point) < 324.) {
                    21.
                } else if matches!(id.kind, Kind::Crossing { .. }) {
                    14.
                } else {
                    10.
                };
                g.ring(
                    point.0,
                    point.1,
                    radius,
                    1.45,
                    if hot { WHITE } else { MUTED },
                );
            }
            let r = place(&self.tags, area, p, row, matches!(id.kind, Kind::Point(_)));
            self.tags.reserve(r.inset(-4.));
            let eta = (!conic_only).then_some(s.time - f.time);
            id.card(g, r, s, eta, pinned, map.origin.body);
            Some(r)
        };
        for pin in &mut pins {
            pin.bounds = draw(pin.id, Some(pin));
        }
        if let Some(id) = hover
            && !pins.iter().any(|pin| pin.id == id)
        {
            draw(id, None);
        }
        if right && hover.is_some() {
            // This press belongs to the detail, not the camera or editor.
            (g.mx, g.my) = (-1000., -1000.);
        }
        self.details = pins;
        snap
    }
}

// Try the outer side first and keep simultaneous readouts clear of labels.
fn place(tags: &Tags, area: Rect, p: Point, row: Option<Rect>, small: bool) -> Rect {
    let (w, h) = if small { (157., 24.) } else { (182., 78.) };
    let gap = if tags.used.iter().any(|r| r.has(p.0, p.1)) {
        98.
    } else {
        57.
    };
    let sides = [p.0 - gap - w, p.0 + gap];
    let first = usize::from(p.0 >= area.cx());
    let mut fallback = None;
    for dy in [0., -1., 1., -2., 2., -3., 3.] {
        for side in [first, 1 - first] {
            let (x, y) = row.map_or((sides[side], p.1), |r| (area.right() - w - 5., r.cy()));
            let r = rect(
                x.clamp(area.x, (area.right() - w).max(area.x)),
                (y - h * 0.5 + dy * (h + 7.)).clamp(area.y, (area.bottom() - h).max(area.y)),
                w,
                h,
            );
            fallback.get_or_insert(r);
            if !r.inset(-12.).has(p.0, p.1)
                && !tags.used.iter().any(|t| {
                    t.x < r.right() && t.right() > r.x && t.y < r.bottom() && t.bottom() > r.y
                })
            {
                return r;
            }
        }
    }
    fallback.unwrap()
}

impl Id {
    fn card(
        self,
        g: &mut Canvas,
        r: Rect,
        event: Sample,
        eta: Option<f64>,
        muted: bool,
        origin: Body,
    ) {
        let tint = |color| {
            if muted {
                mix(color, 0x8c969ffa, 0.48)
            } else {
                color
            }
        };
        let seconds = eta.unwrap_or_default().max(0.).ceil() as u64;
        let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        let (title, primary) = match self.kind {
            Kind::Apsis(0) => ("APOAPSIS", self.body),
            Kind::Apsis(_) => ("PERIAPSIS", self.body),
            Kind::Impact => ("IMPACT", self.body),
            Kind::Crossing { from } if from.parent() == Some(self.body) => ("ESCAPE", from),
            Kind::Crossing { .. } => ("ENCOUNTER", self.body),
            Kind::Point(_) => {
                g.rounded(r, 5., DARK);
                g.center(
                    r.cx(),
                    r.y + 5.,
                    12.,
                    tint(PLAN),
                    MONO,
                    format_args!("+ NODE  T-{h:02}:{m:02}:{s:02}"),
                );
                return;
            }
        };
        let (left, right) = (r.x + 14., r.right() - 14.);
        panel(g, r);
        let body = world_name(primary);
        if muted {
            // Pin head and stem beside the title.
            let (x, y) = (left + 4., r.y + 12.);
            g.circle(x, y, 3.3, MUTED);
            g.line((x, y + 2.), (x, y + 7.), 1.4, MUTED);
        }
        g.txt(
            left + if muted { 14. } else { 0. },
            r.y + 7.,
            12.,
            tint(WHITE),
            BOLD,
            title,
        );
        g.right(right, r.y + 7., 11., tint(MUTED), MONO, body);
        well(g, rect(r.x + 7., r.y + 25., r.w - 14., 46.));
        let altitude = (event.pos - primary.position(event.time)).len() - primary.radius();
        let (value, unit, precision) = if altitude < 1000. {
            (altitude, "m", 1)
        } else {
            (altitude / 1000., "km", 3)
        };
        let color = if self.kind == Kind::Impact {
            RED
        } else {
            self.color(origin)
        };
        g.right(
            right,
            r.y + 27.,
            18.,
            tint(color),
            MONO,
            format_args!("{value:.precision$} {unit}"),
        );
        if eta.is_none() {
            g.right(right, r.y + 50., 13., tint(GOLD), MONO, "CONIC ONLY");
            return;
        }
        g.right(
            right,
            r.y + 50.,
            13.,
            tint(GOLD),
            MONO,
            format_args!("T- {h:02}:{m:02}:{s:02}"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, test_input};
    use astral_explorers::craft::Craft;

    fn draw(chart: &mut Chart, f: &Flight, p: Point, right: bool) -> Vec<(String, Color)> {
        let mut input = test_input();
        (input.mx, input.my) = p;
        input.right_pressed = right;
        input.right_down = right;
        let mut out = Frame::default();
        let mut g = Canvas::new(&mut out, &input);
        chart.draw(&mut g, f, false);
        g.f.texts[..g.text_count]
            .iter()
            .map(|t| (t.text.clone(), t.color))
            .collect()
    }

    fn flyby() -> (Flight, Chart) {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        f.pos = Vec3::Y * (astral_explorers::flight::EARTH_RADIUS + 180_000.);
        f.vel = Vec3::X * (Body::Earth.mu() / f.pos.len()).sqrt();
        let mut chart = Chart::default();
        chart.add_node(Maneuver {
            time: 900.,
            prograde: 3150.,
            ..Default::default()
        });
        (f, chart)
    }

    #[test]
    fn split_flyby_markers_share_one_event_on_both_sides_of_each_gap() {
        let (f, mut chart) = flyby();
        chart.focus_body(Body::Moon);
        chart.camera.set_view(0., 0., 0.01);
        let away = (0., 0.);
        let area = rect(210., 105., 925., 500.);
        for rotating in [false, true] {
            chart.set_rotating_frame(rotating);
            draw(&mut chart, &f, away, false);
            let mut frame = Reference::new(&f, chart.focus);
            if rotating {
                frame.origin = frame.origin.rotating();
            }
            let map = chart.camera.view(area, chart.focus, frame, &f, &[], false);
            let events: Vec<_> = chart.planner.track.encounters().take(2).collect();
            assert_eq!(events.len(), 2);
            for (event, title) in events.iter().zip(["ENCOUNTER", "ESCAPE"]) {
                let id = Id::crossing(Path::Planned(1), event);
                let track = &chart.planner.track;
                let start = track.data.patches[event.patch].samples.start;
                let a = map.project(track.points[start - 1]).unwrap();
                let b = map.project(track.points[start]).unwrap();
                let markers = id.marker_points(&map, event.sample, |_, _| true);
                if rotating {
                    assert_eq!(a, b);
                    assert_eq!(markers, [Some(b), None]);
                    continue;
                }
                assert_eq!(markers, [Some(b), Some(a)]);
                assert_eq!(
                    id.marker_points(&map, event.sample, |_, p| p != b),
                    [None, Some(a)]
                );
                for p in [a, b] {
                    let texts = draw(&mut chart, &f, p, false);
                    assert!(
                        texts.contains(&(title.into(), WHITE)),
                        "{title} at {p:?} ({a:?} and {b:?})"
                    );
                    assert!(texts.contains(&("64445.523 km".into(), PLAN)));
                }
                draw(&mut chart, &f, a, true);
                assert_eq!(chart.details.len(), 1);
                assert!(chart.details[0].incoming);
                let texts = draw(&mut chart, &f, b, false);
                assert_eq!(texts.iter().filter(|(s, _)| s == title).count(), 1);
                draw(&mut chart, &f, b, true);
                assert!(chart.details.is_empty());
            }
        }
    }

    #[test]
    fn flyby_markers_identify_the_crossed_moon_and_keep_planned_picks() {
        let (f, mut chart) = flyby();
        chart.focus_body(Body::Earth);
        chart.camera.set_view(0., 0., 0.035);
        let mut out = Frame::default();
        let mut input = test_input();
        let mut g = Canvas::new(&mut out, &input);
        chart.draw(&mut g, &f, false);
        let label = g.f.texts[..g.text_count]
            .iter()
            .find(|t| t.text == "Moon Pe" && t.color == CHILD)
            .unwrap();
        let cursor = (label.x + 8., label.y + 6.);
        let track = &chart.planner.track;
        let time = track.data.patches[2].apsides.peri.unwrap().time;
        let frame = Reference::new(&f, chart.focus);
        let map = chart.camera.view(
            rect(210., 105., 925., 500.),
            chart.focus,
            frame,
            &f,
            &[],
            false,
        );
        let mut crossings = track.encounters();
        let entry = crossings.next().unwrap();
        let exit = crossings.next().unwrap();
        drop(crossings);
        for (event, title, color) in [(entry, "ENCOUNTER", PLAN), (exit, "ESCAPE", CHILD)] {
            let point = map.project(frame.position(event.sample)).unwrap();
            let texts = draw(&mut chart, &f, point, false);
            assert!(
                texts.contains(&(title.into(), WHITE)),
                "{title} at {point:?}"
            );
            assert!(texts.contains(&("MOON".into(), MUTED)));
            assert!(texts.contains(&("64445.523 km".into(), color)));
        }
        (input.mx, input.my) = cursor;
        input.pressed = true;
        input.down = true;
        chart.draw(&mut Canvas::new(&mut out, &input), &f, false);
        assert_eq!(chart.selected_node().unwrap().1.time, time);
    }

    fn check_compact_apsis_rows(flight: &Flight) {
        use crate::ui_scale::UiScale;

        let mut chart = Chart::default();
        let mut frame = Frame::default();
        for scale in [UiScale::MIN, UiScale::MAX] {
            for (i, name) in ["APOAPSIS", "PERIAPSIS"].into_iter().enumerate() {
                let mut input = test_input();
                let r = apsis_row(input.width / scale.factor(), i);
                input.mx = r.cx() * scale.factor();
                input.my = r.cy() * scale.factor();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                chart.draw(&mut g, flight, false);
                assert!(
                    g.f.texts[..g.text_count]
                        .iter()
                        .any(|label| label.text == name)
                );
            }
        }
    }

    #[test]
    fn apsis_rows_reveal_events_and_pins_follow_the_forecast_until_released() {
        let mut f = Flight::try_new(&Craft::lunar()).unwrap();
        f.set_autopilot(true);
        f.launch();
        f.step(660.);
        check_compact_apsis_rows(&f);

        let mut chart = Chart::default();
        chart.focus_body(Body::Earth);
        chart.camera.set_view(0., 0., 0.6);
        let away = (0., 0.);
        let row = |i| {
            let r = apsis_row(test_input().width, i);
            (r.cx(), r.cy())
        };
        assert!(draw(&mut chart, &f, row(0), false).contains(&("APOAPSIS".into(), WHITE)));
        draw(&mut chart, &f, row(0), true);
        draw(&mut chart, &f, row(1), true);
        assert_eq!(chart.details.len(), 2);
        f.step(1.);
        let texts = draw(&mut chart, &f, away, false);
        for name in ["APOAPSIS", "PERIAPSIS"] {
            assert_eq!(
                texts
                    .iter()
                    .filter(|(s, c)| s == name && *c != WHITE)
                    .count(),
                1
            );
        }
        let a = chart.details[0].bounds.unwrap();
        let b = chart.details[1].bounds.unwrap();
        assert!(!a.has(b.cx(), b.cy()));
        draw(&mut chart, &f, (a.cx(), a.cy()), true);
        assert_eq!(chart.details.len(), 1);
        let p = chart.pins.iter().find(|pair| pair.primary).unwrap().points[1]
            .unwrap()
            .0;
        draw(&mut chart, &f, p, true);
        assert!(chart.details.is_empty());
        assert!(!chart.camera.dragging() && chart.body_menu.is_none());
        assert!(!chart.planner.active());
    }

    #[test]
    fn right_drag_can_start_on_a_trajectory_without_leaving_a_pin() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut chart = Chart::default();
        chart.focus_body(Body::Earth);
        chart.camera.set_view(0., 0., 0.6);
        draw(&mut chart, &f, (0., 0.), false);
        let frame = Reference::new(&f, chart.focus);
        let area = rect(210., 105., 925., 500.);
        let map = chart.camera.view(area, chart.focus, frame, &f, &[], false);
        let p = map
            .project(chart.coast.points[chart.coast.points.len() / 4])
            .unwrap();
        draw(&mut chart, &f, p, true);
        assert_eq!(chart.details.len(), 1);
        let mut input = test_input();
        input.mx = p.0 + 12.;
        input.my = p.1;
        input.right_down = true;
        chart.draw(&mut Canvas::new(&mut Frame::default(), &input), &f, false);
        assert!(chart.details.is_empty() && chart.camera.dragging());
        assert!(!chart.planner.active());
    }

    #[test]
    fn a_pinned_time_stays_on_the_curve_until_it_expires() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut chart = Chart::default();
        chart.focus_body(Body::Earth);
        chart.camera.set_view(0., 0., 0.6);
        let away = (0., 0.);
        draw(&mut chart, &f, away, false);
        let frame = Reference::new(&f, chart.focus);
        let area = rect(210., 105., 925., 500.);
        let map = chart.camera.view(area, chart.focus, frame, &f, &[], false);
        let p = map
            .project(chart.coast.points[chart.coast.points.len() / 4])
            .unwrap();
        draw(&mut chart, &f, p, true);
        assert!(!chart.camera.dragging() && chart.body_menu.is_none());
        let id = chart.details[0].id;
        let Kind::Point(t) = id.kind else {
            panic!("expected time pin")
        };
        let pos = id.sample(&chart, &f).unwrap().pos;
        assert!((pos.len() - f.pos.len()).abs() < 0.01);
        let texts = draw(&mut chart, &f, away, false);
        assert_eq!(
            texts
                .iter()
                .filter(|(s, _)| s.starts_with("+ NODE"))
                .count(),
            1
        );
        f.step(t + 1.);
        assert!(f.time > t);
        draw(&mut chart, &f, away, false);
        assert!(chart.details.is_empty());
    }
}
