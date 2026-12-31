//! Screen-space vessel symbols. Only the piloted ship gets a heading arrow.
use super::*;
use astral_explorers::{
    craft::Instance,
    flight::RelativeMotion,
    pilot::multiplayer::Ship,
    recording::{Session, Vessel},
};
use map_camera::Projection;
use std::sync::{Arc, Weak};

#[derive(Clone, Copy)]
pub(crate) enum Roster<'a> {
    Local {
        names: &'a [Vessel],
        world: Option<&'a Arc<Session>>,
    },
    Lan {
        pilot: usize,
        fragments: usize,
        ships: &'a [Ship],
    },
}

impl<'a> Roster<'a> {
    pub(crate) fn local(origin: Option<&'a Arc<Session>>) -> Self {
        Self::Local {
            names: origin.map_or(&[], |s| s.vessels()),
            world: origin.filter(|s| s.practice_craft().is_none()),
        }
    }

    fn can_compare(self, f: &Flight) -> bool {
        let Self::Local {
            world: Some(_),
            names,
        } = self
        else {
            return false;
        };
        names.len() > 1
            && names.len() == f.ships().count()
            && f.eva().is_none()
            && f.target_sample().is_none()
    }
}

// Slots are stable only for the duration of one solo flight. The immutable
// launch roster is replaced after a pilot change, deletion or restore. A
// weak reference distinguishes even two identical launches at the same time.
pub(super) struct Comparison {
    origin: Weak<Session>,
    slot: usize,
    topology: [u64; 2],
}

impl Comparison {
    pub fn ship<'a>(&self, f: &'a Flight) -> Option<&'a Flight> {
        f.ships().nth(self.slot)
    }

    pub fn name<'a>(&self, roster: Roster<'a>) -> Option<&'a str> {
        let Roster::Local {
            world: Some(origin),
            names,
        } = roster
        else {
            return None;
        };
        (self.origin.as_ptr() == Arc::as_ptr(origin)).then_some(())?;
        Some(&names.get(self.slot)?.name)
    }
}

impl Chart {
    /// Read the current mass centres, never a point on the forecast. The
    /// cockpit can stay open while ships lose power or cross a patch boundary.
    pub(crate) fn solo_target<'a>(
        &self,
        f: &Flight,
        roster: Roster<'a>,
    ) -> Option<(&'a str, RelativeMotion)> {
        let c = self.comparison.as_ref()?;
        let name = c.name(roster)?;
        if c.slot == 0 || !roster.can_compare(f) || !f.has_control() {
            return None;
        }
        let ship = c.ship(f)?;
        let own = f.sample();
        let other = ship.sample();
        if own.body != other.body
            || own.time != other.time
            || !own.time.is_finite()
            || !ship.has_control()
        {
            return None;
        }

        // Both samples use Earth-inertial axes. Subtract the common orbital
        // motion in f64 before projecting along and across the sight line.
        let offset = other.pos - own.pos;
        let range = offset.len();
        if !range.is_finite() || range < 1e-6 {
            return None;
        }
        let bearing = offset * range.recip();
        let velocity = own.vel - other.vel;
        let closing = velocity.dot(bearing);
        let drift = velocity.cross(bearing).len();
        (closing.is_finite() && drift.is_finite()).then_some((
            name,
            RelativeMotion {
                range,
                bearing,
                closing,
                drift,
            },
        ))
    }

    pub(super) fn map_target(&self, f: &Flight) -> Option<Sample> {
        self.comparison
            .as_ref()
            .and_then(|c| c.ship(f))
            .map(Flight::sample)
            .or_else(|| f.target_sample())
    }

    pub(super) fn check_comparison(&mut self, g: &Canvas, f: &Flight, roster: Roster<'_>) {
        let Some(c) = &mut self.comparison else {
            return;
        };
        let changed_roster = c.name(roster).is_none();
        if !changed_roster
            && roster.can_compare(f)
            && !g.clicked(map_pass::clear_button(g.w))
            && let Some(ship) = c.ship(f)
            && ship.has_control()
        {
            let topology = [f.topology_revision(), ship.topology_revision()];
            if c.topology != topology {
                self.dirty |= c.topology[0] != topology[0];
                c.topology = topology;
                self.invalidate_partner();
            }
            return;
        }
        self.dirty |= changed_roster;
        self.change_target();
        if self.focus == Focus::Target {
            self.follow_craft();
        }
    }

    pub(super) fn compare_input(
        &mut self,
        g: &mut Canvas,
        f: &Flight,
        roster: Roster<'_>,
        area: Rect,
        map: &Projection,
    ) {
        let Roster::Local {
            world: Some(origin),
            ..
        } = roster
        else {
            return;
        };
        let hovered = self.vessels.hit((g.mx, g.my)).and_then(|m| m.slot);
        if let Some(slot) = hovered
            && g.over(area)
            && self.body_menu.is_none()
            && !(self.planner.active()
                && (g.over(node_controls::PANEL)
                    || g.over(planner::FOCUS_BUTTON)
                    || self.planner.pressed_node(g, area, map).is_some()
                    || self.planner.reserve(&mut self.tags, map, area, g)))
            && let Some(ship) = f.ships().nth(slot)
            && ship.has_control()
            && self.comparison.as_ref().is_none_or(|c| c.slot != slot)
        {
            if g.i.pressed {
                self.invalidate_partner();
                self.comparison = Some(Comparison {
                    origin: Arc::downgrade(origin),
                    slot,
                    topology: [f.topology_revision(), ship.topology_revision()],
                });
            } else {
                self.vessels.hover.push_str("  /  Compare");
            }
        }
        if let Some(c) = &self.comparison {
            self.vessels
                .compared
                .push_str(&origin.vessels()[c.slot].name);
            if hovered == Some(c.slot) {
                self.vessels.hover.clear();
            }
            for m in &mut self.vessels.visible {
                m.target = m.slot == Some(c.slot);
            }
        }
    }
}

enum Label<'a> {
    Practice,
    Solo(usize, Option<&'a Vessel>),
    Peer(&'a Ship),
}

impl std::fmt::Display for Label<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Practice => Ok(()), // Already labelled TARGET.
            Self::Solo(_, Some(v)) => f.write_str(&v.name),
            Self::Solo(i, None) => write!(f, "Ship {}", i + 1),
            Self::Peer(v) => write!(f, "P{} / Ship {}", v.owner + 1, v.id + 1),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
    Rocket,
    Plane,
    Probe,
    Debris,
}

impl Kind {
    pub(crate) fn of(parts: &[Instance]) -> Self {
        let mut probe = false;
        let mut crew = false;
        for part in parts {
            let spec = part.part.spec();
            // The stock booster also has lifting surfaces. Use the smallest
            // stock main wing as the cutoff for a glider without jet engines.
            if spec.airbreathing
                || spec.runway_wheel
                || part.wing.is_some_and(|w| {
                    w.control != astral_explorers::craft::WingControl::Movable && w.area() >= 4.
                })
            {
                return Self::Plane;
            }
            probe |= spec.probe;
            crew |= spec.crew > 0;
        }
        if probe && !crew {
            Self::Probe
        } else {
            Self::Rocket
        }
    }

    pub(crate) fn draw(self, g: &mut Canvas, (x, y): Point, ink: Color, grounded: bool) {
        // A dark backing keeps the silhouette legible over terrain and orbits.
        g.circle(x, y, 12., DARK);
        let y = if grounded { y - 1.5 } else { y };
        match self {
            Self::Debris => {
                for (dx, dy, size) in [(-4., -2., 4.), (4., -5., 2.5), (2., 4., 3.)] {
                    let (u, v) = (x + dx, y + dy);
                    g.quad(
                        [(u - size, v), (u, v - size), (u + size, v), (u, v + size)],
                        [ink; 4],
                    );
                }
            }
            Self::Rocket => {
                g.triangle((x, y - 10.), (x - 3.3, y - 4.), (x + 3.3, y - 4.), ink);
                g.fill(rect(x - 3.3, y - 4., 6.6, 9.5), ink);
                for side in [-1., 1.] {
                    g.triangle(
                        (x, y - 2.),
                        (x + side * 7., y + 4.),
                        (x + side * 7., y + 8.),
                        ink,
                    );
                }
                g.circle(x, y - 2., 1.7, DARK);
                g.fill(rect(x - 2., y + 6.5, 4., 2.), ink);
            }
            Self::Plane => {
                g.line((x, y - 8.), (x, y + 8.), 3., ink);
                g.triangle((x, y - 10.), (x - 1.5, y - 7.), (x + 1.5, y - 7.), ink);
                for side in [-1., 1.] {
                    let tip = x + side * 9.5;
                    g.quad(
                        [(x, y - 5.), (tip, y + 1.), (tip, y + 3.5), (x, y + 1.)],
                        [ink; 4],
                    );
                }
                g.triangle((x, y + 4.), (x - 5., y + 8.), (x + 5., y + 8.), ink);
            }
            Self::Probe => {
                g.line((x, y - 7.), (x, y + 6.), 1.6, ink);
                g.circle(x, y - 7., 1.6, ink);
                g.fill(rect(x - 3., y - 4., 6., 8.), ink);
                g.line((x - 6., y), (x + 6., y), 1.6, ink);
                for dx in [-10., 5.] {
                    g.fill(rect(x + dx, y - 3., 5., 6.), ink);
                }
            }
        }
        if grounded {
            g.line((x - 7., y + 10.), (x + 7., y + 10.), 4., DARK);
            g.line((x - 7., y + 10.), (x + 7., y + 10.), 1.6, ink);
        }
    }
}

pub(super) struct Marker {
    anchor: Point,
    point: Point,
    kind: Kind,
    grounded: bool,
    pub target: bool,
    slot: Option<usize>,
}

impl Marker {
    fn ink(&self) -> Color {
        if self.target { TARGET } else { WHITE }
    }
}

// Spread subpixel formations around the pilot, keeping a leader to the
// true projection. A stable order prevents jitter as the camera moves.
pub(super) fn place(
    placed: impl Iterator<Item = Point> + Clone,
    anchor: Point,
    pilot: Option<Point>,
    body: Option<Point>,
    viewport: Rect,
) -> Point {
    let fits = |p: Point| {
        pilot.is_none_or(|q| distance_sq(p, q) >= 32. * 32.)
            && body.is_none_or(|q| distance_sq(p, q) >= 22. * 22.)
            && placed.clone().all(|q| distance_sq(p, q) >= 27. * 27.)
    };
    if fits(anchor) {
        return anchor;
    }
    for ring in 1..=4 {
        let r = 34. * ring as f32;
        for (dx, dy) in [
            (1., -0.55),
            (-1., -0.55),
            (1., 0.55),
            (-1., 0.55),
            (0., -1.),
            (0., 1.),
        ] {
            let p = (anchor.0 + r * dx, anchor.1 + r * dy);
            if viewport.inset(13.).has(p.0, p.1) && fits(p) {
                return p;
            }
        }
    }
    anchor
}

#[derive(Default)]
pub(super) struct Markers {
    visible: Vec<Marker>,
    hover: String,
    compared: String,
}

impl Markers {
    pub fn hit(&self, cursor: Point) -> Option<&Marker> {
        self.visible
            .iter()
            .find(|m| distance_sq(m.point, cursor) <= 144.)
    }

    pub fn layout(
        &mut self,
        g: &Canvas,
        map: &Projection,
        f: &Flight,
        roster: Roster<'_>,
        planner: Option<&Planner>,
    ) {
        self.visible.clear();
        self.hover.clear();
        self.compared.clear();
        if map.overview() {
            return;
        }
        let viewport = rect(0., 0., g.w, g.h);
        let pilot = map.project(map.origin.position(f.sample()));
        let can_compare = roster.can_compare(f);
        // The selected maneuver and its six grips draw in front of ships.
        // Keep their hit areas free when spreading a close formation.
        let handles = planner
            .filter(|p| can_compare && p.active())
            .and_then(|p| p.marker(p.selection().1, map))
            .map(|node| {
                std::array::from_fn::<_, 7, _>(|i| {
                    if i == 6 {
                        node.hub.p
                    } else {
                        node.cap(i / 2, if i % 2 == 0 { -1. } else { 1. }, 0.).p
                    }
                })
            });
        let mut add = |sample: Sample, parts: &[Instance], grounded, target, label: Label| {
            let Some(anchor) = map.project(map.origin.position(sample)) else {
                return;
            };
            if !viewport.has(anchor.0, anchor.1) {
                return;
            }
            let body = (map.scale_at(sample.body) * sample.body.radius() < 12.)
                .then(|| map.project(map.origin.center_at(sample.body, sample.time)))
                .flatten();
            let point = place(
                self.visible
                    .iter()
                    .map(|m| m.point)
                    .chain(handles.iter().flatten().copied()),
                anchor,
                pilot,
                body,
                viewport,
            );
            self.visible.push(Marker {
                anchor,
                point,
                kind: Kind::of(parts),
                grounded,
                target,
                slot: match &label {
                    Label::Solo(i, Some(_)) if can_compare => Some(*i),
                    _ => None,
                },
            });
            if self.hover.is_empty() && distance_sq(point, (g.mx, g.my)) <= 144. {
                use std::fmt::Write;
                let _ = write!(self.hover, "{label}");
            }
        };
        match roster {
            Roster::Local { names, .. } => {
                if let Some(t) = f.target() {
                    add(t.sample(), t.instances(), t.parked(), true, Label::Practice);
                }
                let suit = f.suit().unwrap_or(f);
                for (i, ship) in f
                    .ships()
                    .skip(1)
                    .filter(|s| !std::ptr::eq(*s, suit))
                    .enumerate()
                {
                    add(
                        ship.sample(),
                        &ship.display_group().instances,
                        ship.grounded(),
                        f.live_target().is_some_and(|t| std::ptr::eq(t, ship)),
                        Label::Solo(i + 1, names.get(i + 1)),
                    );
                }
            }
            Roster::Lan {
                pilot,
                fragments,
                ships,
            } => {
                // present_ship appends the other hulls, in roster order,
                // after the real fragments. Its target is one of those hulls.
                let peers = ships.iter().filter(|s| !(s.active && s.owner == pilot));
                for (ship, hull) in peers.zip(f.debris().iter().skip(fragments)) {
                    let target = f.target().is_some_and(|t| std::ptr::eq(t, hull));
                    add(
                        hull.sample(),
                        hull.instances(),
                        ship.grounded,
                        target,
                        Label::Peer(ship),
                    );
                }
            }
        }
    }

    pub fn draw(&self, g: &mut Canvas, area: Rect, tags: &mut Tags) {
        for m in &self.visible {
            let (x, y) = m.point;
            tags.reserve(rect(x - 14., y - 14., 28., 28.));
            if m.point != m.anchor {
                g.line(m.anchor, m.point, 3., DARK);
                g.line(m.anchor, m.point, 1., m.ink());
                g.circle(m.anchor.0, m.anchor.1, 2., m.ink());
            }
        }
        for m in &self.visible {
            m.kind.draw(g, m.point, m.ink(), m.grounded);
            if m.target {
                let name = if m.slot.is_some() {
                    self.compared.as_str()
                } else {
                    "TARGET"
                };
                target_marker(g, tags, area, m.point, name);
            }
        }
        if !self.hover.is_empty()
            && let Some(m) = self.hit((g.mx, g.my))
        {
            tags.callout(
                g,
                rect(0., 0., g.w, g.h).inset(12.),
                m.point,
                &self.hover,
                m.ink(),
            );
        }
    }
}

fn target_marker(g: &mut Canvas, tags: &mut Tags, area: Rect, (x, y): Point, name: &str) {
    for a in [-1., 1.] {
        for b in [-1., 1.] {
            let q = (x + a * 13., y + b * 13.);
            for (ink, width) in [(DARK, 4.), (TARGET, 1.9)] {
                g.line(q, (q.0 - 6. * a, q.1), width, ink);
                g.line(q, (q.0, q.1 - 6. * b), width, ink);
            }
        }
    }
    tags.reserve(rect(x - 15., y - 15., 30., 30.));
    tags.callout(g, area, (x, y), name, TARGET);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{DOUBLE_CLICK, Frame, test_input};
    use astral_explorers::{
        craft::Craft,
        flight::Site,
        pilot::{
            Command, Run,
            multiplayer::{Input, Order, Session},
        },
    };

    fn vale() -> Chart {
        let mut chart = Chart::default();
        chart.focus_body(Body::Earth);
        chart.camera.set_view(0., 0., 0.75);
        chart
    }

    #[test]
    fn station_is_a_single_focusable_live_orbit_target() {
        let mut f = Flight::try_new(&Craft::station_visitor()).unwrap();
        f.rendezvous_test(
            &Craft::solar_station(),
            astral_explorers::flight::Approach::Station,
        )
        .unwrap();
        let mut input = test_input();
        let mut frame = Frame::default();
        let mut chart = vale();
        chart.draw(&mut Canvas::new(&mut frame, &input), &f, false);
        let icons = &chart.vessels.visible;
        assert_eq!(icons.len(), 1);
        assert!(icons[0].target);
        (input.mx, input.my) = icons[0].point;
        input.pressed = true;
        input.hits[DOUBLE_CLICK] = 1;
        chart.draw(&mut Canvas::new(&mut frame, &input), &f, false);
        assert!(chart.focus == Focus::Target);
        for _ in 0..1300 {
            f.step(1. / 60.);
        }
        assert!(f.docked());
        chart.draw(&mut Canvas::new(&mut frame, &test_input()), &f, false);
        assert!(chart.focus == Focus::Target);
        assert_eq!(chart.vessels.visible.len(), 1);
        assert_eq!(
            chart.partner.data.samples[0],
            f.live_target().unwrap().sample()
        );
    }

    #[test]
    fn formation_keeps_real_anchors_and_follows_pilot_changes() {
        let rocket = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let probe = Craft::decode("KSP7 0 PaBaDa").unwrap();
        let plane = Craft::decode(include_str!("../examples/survey-plane.craft")).unwrap();
        let mut f = Flight::formation(&rocket, Site::Orbit).unwrap();
        f.add_ship(&probe, Site::Orbit).unwrap();
        f.add_ship(&plane, Site::Orbit).unwrap();
        f.add_ship(&rocket, Site::Apron).unwrap();
        let mut chart = vale();
        let mut input = test_input();
        let mut frame = Frame::default();
        chart.draw(&mut Canvas::new(&mut frame, &input), &f, false);
        let icons = &chart.vessels.visible;
        assert_eq!(icons.len(), 3);
        assert_eq!(icons[0].kind, Kind::Probe);
        assert_eq!(icons[1].kind, Kind::Plane);
        assert!(icons[2].grounded && !icons[0].grounded);
        assert!(distance_sq(icons[0].anchor, icons[1].anchor) < 1.);
        assert!(distance_sq(icons[0].point, icons[1].point) > 24. * 24.);
        assert!(distance_sq(icons[0].point, icons[0].anchor) > 32. * 32.);
        (input.mx, input.my) = icons[0].point;
        let names = ["Pioneer", "Scout", "Kestrel", "Pad Alpha"].map(|s| Vessel {
            name: s.into(),
            ..Vessel::default()
        });
        let mut g = Canvas::new(&mut frame, &input);
        chart.draw_fleet(
            &mut g,
            &f,
            false,
            Roster::Local {
                names: &names,
                world: None,
            },
        );
        assert!(g.f.texts[..g.text_count].iter().any(|t| t.text == "Scout"));
        f.focus_ship(1).unwrap();
        chart.draw(&mut Canvas::new(&mut frame, &input), &f, false);
        assert_eq!(chart.vessels.visible.len(), 3);
        assert_eq!(chart.vessels.visible[0].kind, Kind::Rocket);
        assert!(chart.vessels.visible.iter().all(|m| m.kind != Kind::Probe));
    }

    #[test]
    fn lan_icons_keep_one_pickable_target_and_skip_released_stages() {
        let plane = Craft::decode(include_str!("../examples/survey-plane.craft")).unwrap();
        let mut s = Session::new(&plane, Site::Orbit).unwrap();
        s.join(&Craft::default(), Site::Apron).unwrap();
        s.join(&Craft::decode("KSP7 0 PaBaDa").unwrap(), Site::Orbit)
            .unwrap();
        for sequence in 1..=2 {
            assert!(s.submit(
                1,
                Order {
                    seen: s.brief(1).unwrap().seen,
                    sequence,
                    input: Input::Flight(Command::Stage)
                }
            ));
            s.advance();
        }
        let mut run = Run::new(Flight::formation(&plane, Site::Orbit).unwrap());
        let ships: Vec<_> = s.ships().collect();
        for pilot in 0..3 {
            let brief = s.publish(pilot, &mut run).unwrap();
            assert!(brief.fragments > 0);
            let roster = || Roster::Lan {
                pilot,
                fragments: brief.fragments,
                ships: &ships,
            };
            let mut chart = vale();
            let mut input = test_input();
            let mut frame = Frame::default();
            chart.draw_fleet(
                &mut Canvas::new(&mut frame, &input),
                &run.sim,
                false,
                roster(),
            );
            let icons = &chart.vessels.visible;
            assert_eq!(icons.len(), 2);
            assert_eq!(icons.iter().filter(|m| m.target).count(), 1);
            let target = icons.iter().find(|m| m.target).unwrap();
            let other = brief.target.unwrap();
            assert_eq!(target.kind, [Kind::Plane, Kind::Rocket, Kind::Probe][other]);
            let target_point = target.point;
            let peer = ships
                .iter()
                .find(|s| s.owner != pilot && s.owner != other)
                .unwrap();
            (input.mx, input.my) = icons.iter().find(|m| !m.target).unwrap().point;
            input.pressed = true;
            let mut g = Canvas::new(&mut frame, &input);
            chart.draw_fleet(&mut g, &run.sim, false, roster());
            assert!(chart.comparison.is_none());
            assert!(chart.vessels.hit(target_point).unwrap().target);
            let name = format!("P{} / Ship {}", peer.owner + 1, peer.id + 1);
            assert!(g.f.texts[..g.text_count].iter().any(|t| t.text == name));
            (input.mx, input.my) = target_point;
            input.pressed = true;
            input.hits[DOUBLE_CLICK] = 1;
            chart.draw_fleet(
                &mut Canvas::new(&mut frame, &input),
                &run.sim,
                false,
                roster(),
            );
            assert!(chart.focus == Focus::Target);
            assert_eq!(chart.planner.selection().0, 0);
        }
    }
}

#[cfg(test)]
#[path = "map_comparison_tests.rs"]
mod comparison_tests;
