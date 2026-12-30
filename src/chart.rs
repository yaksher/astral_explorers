//! Perspective chart. Samples, tangents and markers share the same display transform.
#[path = "apsis_ui.rs"]
mod apsis_ui;
#[path = "body_menu.rs"]
mod body_menu;
#[path = "forecast_worker.rs"]
mod forecast_worker;
#[path = "free_map.rs"]
mod free_map;
#[path = "map_camera.rs"]
mod map_camera;
#[path = "map_details.rs"]
mod map_details;
#[path = "map_frame.rs"]
mod map_frame;
#[path = "map_pass.rs"]
mod map_pass;
#[path = "map_track.rs"]
mod map_track;
#[path = "map_vessels.rs"]
mod map_vessels;
#[path = "map_worlds.rs"]
mod map_worlds;
#[path = "node_controls.rs"]
mod node_controls;
#[path = "node_geometry.rs"]
mod node_geometry;
#[path = "planner.rs"]
mod planner;
#[path = "chart_pose.rs"]
mod pose;
#[path = "station_map.rs"]
mod station_map;
use crate::{draw::*, mission::MapAction};
use astral_explorers::flight::{Body, Flight, Maneuver, Sample, Status, Vec3};
#[cfg(test)]
use astral_explorers::flight::{EARTH_RADIUS, MOON_ORBIT, MOON_RADIUS, MOON_SOI, moon_pos};
pub(crate) use free_map::FreeMap;
use map_camera::MapCamera;
use map_frame::Origin;
use map_track::{Path, Track};
pub(crate) use map_vessels::{Kind, Roster};
use planner::Planner;
pub(crate) use station_map::StationMap;

const MAP_VERTICAL_INSET: f32 = 350.;
const CROSSING_RADIUS: f32 = 11.5;
const TARGET: Color = 0xe2a4ffff;
const PLAN: Color = 0xffbf47ff;
const ORBIT: Color = 0x54efffff;
const PATCH: Color = 0xc6a0ffff;
const CHILD: Color = 0x70f6a7ff;
const TRAIL: Color = 0xa1bdd69c;
const DARK: Color = 0x071019ee;
type Point = (f32, f32);

fn world_name(body: Body) -> &'static str {
    use std::sync::OnceLock;
    static LABELS: OnceLock<[String; Body::ALL.len()]> = OnceLock::new();
    &LABELS.get_or_init(|| Body::ALL.map(|b| b.name().to_ascii_uppercase()))[body as usize]
}

// Preserve time shading on both sides of the limb, including faint trails.
fn orbit_color(color: Color, hidden: bool) -> Color {
    if hidden {
        alpha(color, (color as u8) / 5)
    } else {
        color
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Focus {
    #[default]
    Craft,
    Path,
    Body(Body),
    System,
    Node(usize),
    Target,
}

pub struct Chart {
    pub(crate) camera: MapCamera,
    pub(crate) last_pose: Option<(crate::free_cam::Pose, f64)>,
    planner: Planner,
    pins: Vec<apsis_ui::Pair>,
    details: Vec<map_details::Pin>,
    pressed_pin: Option<(Point, map_details::Id)>,
    tags: Tags,
    vessels: map_vessels::Markers,
    focus: Focus,
    rotate_parent: bool,
    body_menu: Option<body_menu::BodyMenu>,
    // A common epoch between recorded states allows exact interpolation
    // even after the history has been thinned or the clock was warped.
    flown: Vec<(Sample, Option<f64>)>,
    spacing: f64,
    coast: Track,
    worker: forecast_worker::Worker,
    comparison: Option<map_vessels::Comparison>,
    partner: Track,
    passes: map_pass::Passes,
    partner_source: Option<(usize, astral_explorers::flight::Gear, Option<f64>, bool)>,
    dirty: bool,
    terrain: astral_explorers::terrain::Terrain,
    forecast_source: Option<(usize, astral_explorers::flight::Gear, Option<f64>)>,
}

impl Default for Chart {
    fn default() -> Self {
        Self {
            camera: MapCamera::default(),
            last_pose: None,
            planner: Planner::default(),
            pins: Vec::new(),
            details: Vec::new(),
            pressed_pin: None,
            tags: Tags::default(),
            vessels: Default::default(),
            focus: Focus::Craft,
            rotate_parent: false,
            body_menu: None,
            flown: Vec::with_capacity(1024),
            spacing: 10.,
            coast: Track::default(),
            worker: Default::default(),
            comparison: None,
            partner: Track::default(),
            passes: Default::default(),
            partner_source: None,
            dirty: true,
            terrain: Default::default(),
            forecast_source: None,
        }
    }
}

impl Chart {
    pub fn change_target(&mut self) {
        self.comparison = None;
        self.invalidate_partner();
    }

    fn invalidate_partner(&mut self) {
        self.clear_partner_pins();
        self.partner.clear();
        self.partner_source = None;
        self.passes = Default::default();
    }

    pub fn record(&mut self, f: &Flight) {
        // A burn or atmospheric drag invalidates even a hidden map's forecast.
        self.dirty |= f.throttle > 0. || f.status != Status::Flying || f.in_atmosphere();
        let now = f.sample();
        if let Some((last, _)) = self.flown.last()
            && last.body == now.body
        {
            let delta = now.pos - last.pos;
            if delta.dot(delta) < self.spacing * self.spacing {
                return;
            }
        }
        if self.flown.len() == 1024 {
            for i in 1..512 {
                self.flown[i] = self.flown[2 * i];
            }
            self.flown.truncate(512);
            self.spacing *= 2.;
        }
        self.flown.push((now, f.coast_epoch()));
    }

    pub fn coast(&self) -> &astral_explorers::flight::Forecast {
        &self.coast.data
    }
    pub fn selected_node(&self) -> Option<(usize, Maneuver)> {
        self.planner.selected()
    }
    pub fn target(&self) -> Option<(f64, Vec3)> {
        self.planner.target
    }
    pub(crate) fn add_node(&mut self, node: Maneuver) {
        let before = self.planner.selection();
        self.planner.insert(node);
        self.keep_node_focus(before);
    }
    fn select_focus(&mut self, focus: Focus) {
        self.pressed_pin = None;
        self.focus = focus;
        self.body_menu = None;
        self.camera.release_focus();
    }
    pub(crate) fn follow_craft(&mut self) {
        if self.focus != Focus::Craft {
            self.select_focus(Focus::Craft);
        }
        self.body_menu = None;
    }
    pub(crate) fn set_rotating_frame(&mut self, rotating: bool) {
        self.rotate_parent = rotating;
    }
    pub(crate) fn focus_node(&mut self) {
        if let Some((index, _)) = self.planner.selected() {
            self.select_focus(Focus::Node(index));
        }
    }
    pub(crate) fn refresh(&mut self, f: &Flight) {
        self.refresh_during(f, false, || ());
    }

    pub(crate) fn refresh_during<R>(
        &mut self,
        f: &Flight,
        pilot: bool,
        prepare: impl FnOnce() -> R,
    ) -> R {
        // A cut can move the surviving center of mass during a coast.
        // Deploying gear changes impact time even on an unchanged orbit.
        let source = (f.stages().len(), f.gear(), f.coast_epoch());
        if !self.terrain.same_snapshot(f.terrain()) {
            self.terrain = f.terrain().clone();
            self.partner_source = None;
            self.dirty = true;
        }
        let refresh = self.coast.gear_changed(f.gears())
            || self.forecast_source != Some(source)
            || self.dirty
            || self.coast.expired(f.sample(), f.coast_epoch().is_some());
        if !refresh {
            self.planner.refresh(f, false);
            return prepare();
        }
        // A long path into an atmosphere costs many drag evaluations.
        // The previous path only guides scheduling. Both predictions are
        // rebuilt from the current snapshot before any result is displayed.
        let overlap = (pilot || self.planner.active())
            && f.body.atmosphere() > 0.
            && self.coast.data.impact.is_some()
            && self.coast.data.samples.len() >= 32;
        let other_work = || {
            self.planner.refresh(f, true);
            prepare()
        };
        let result = if overlap {
            self.worker.forecast(f, &mut self.coast, other_work)
        } else {
            self.coast.forecast(f, &[]);
            other_work()
        };
        self.forecast_source = Some(source);
        self.dirty = false;
        result
    }
    #[cfg(test)]
    fn draw(&mut self, g: &mut Canvas, f: &Flight, warping: bool) -> MapAction {
        self.draw_fleet(g, f, warping, Roster::local(None))
    }

    pub fn draw_fleet(
        &mut self,
        g: &mut Canvas,
        f: &Flight,
        warping: bool,
        roster: Roster<'_>,
    ) -> MapAction {
        let area = rect(210., 105., g.w - 415., g.h - MAP_VERTICAL_INSET);
        self.check_comparison(g, f, roster);
        self.refresh(f);
        self.focus_keys(g, f);
        self.drag_from_pin(g);
        self.camera.orbit(g.i);
        let first_burn = self.planner.preview_start();
        let node = match self.focus {
            Focus::Node(i) => self.planner.focus(i),
            _ => self.planner.focus(self.planner.selection().1),
        };
        // The focused object's primary supplies the map origin and orbital plane.
        let reference = match self.focus {
            Focus::Node(_) => node.map(|s| Focus::Body(s.body)),
            Focus::Target => self.map_target(f).map(|t| Focus::Body(t.body)),
            focus => Some(focus),
        }
        .unwrap_or_else(|| {
            self.follow_craft();
            Focus::Craft
        });
        let mut frame = Reference::new(f, reference);
        if self.rotate_parent {
            frame.origin = frame.origin.rotating();
        }
        frame.node = node;
        self.coast.layout(frame);
        frame.target = self.map_target(f);
        self.planner.track.layout(frame);
        frame.entry = self
            .planner
            .track
            .encounters()
            .chain(self.coast.encounters())
            .find_map(|e| (e.sample.body == e.child).then_some((e.center, e.child.soi())));
        let closed = self.coast.data.closed && frame.origin.stationary(f.body);
        let fit = if first_burn.is_some() {
            &self.planner.track
        } else {
            &self.coast
        };
        let start = fit.data.samples.partition_point(|s| s.time <= f.time);
        let mut map = self.camera.project(
            area,
            self.focus,
            frame,
            f,
            (&fit.points[start..], closed && first_burn.is_none()),
            g.i.dt,
        );
        self.last_pose = Some((map.pose(), f64::from(g.h) / map.scale));
        let cursor = (g.mx, g.my);
        self.vessels.layout(g, &map, f, roster, Some(&self.planner));
        self.compare_input(g, f, roster, area, &map);
        frame.target = self.map_target(f);
        self.refresh_partner(g, f, frame);
        // A remote comparison may be resolved even when the pilot's
        // parking orbit is smaller than the body marker.
        if self.comparison.is_some()
            && !map.overview()
            && let Some(t) = frame.target
            && t.body.radius() * map.scale >= 8.
        {
            map.show_paths = true;
        }
        let picked = self.double_click(g, area, &map, frame, f);
        let focus_body = self.body_input(g, area, &map, frame);
        let projected = self.projected_orbit();
        let (apsis_hover, coast_pick) = self.plot(g, f, area, frame, &map, projected);
        let flow = planner::Interaction {
            area,
            map: &map,
            frame,
            f,
            base: &self.coast,
            coast_pick,
            warping,
            over_vessel: self.vessels.hit(cursor).is_some()
                || map
                    .project(frame.position(f.sample()))
                    .is_some_and(|p| distance_sq(p, cursor) <= 144.),
            apsis_hover,
        };
        let before = self.planner.selection();
        let planned = self.planner.track.revision;
        let action = self.planner.interact(g, flow, &mut self.camera);
        if self.comparison.is_some() && planned != self.planner.track.revision {
            // The maneuver controls can change the plan after path drawing.
            // Never pair the new numbers on the controls with the old pass.
            self.passes
                .update(f.time, &self.coast, &self.partner, &self.planner);
        }
        self.keep_node_focus(before);
        if let Focus::Body(body) = self.focus
            && !self.planner.active()
        {
            self.world_info(g, body);
        } else if !self.planner.active()
            && !map.overview()
            && (!map.show_paths || f.status == Status::Flying && !f.grounded())
        {
            let hint = rect(14., 107., 213., 30.);
            g.rounded(hint, 5., DARK);
            g.center(
                hint.cx(),
                hint.y + 7.,
                12.,
                MUTED,
                NORMAL,
                if g.pointer.touch() && map.show_paths {
                    "Tap a path to add a maneuver"
                } else if g.pointer.touch() {
                    "Pinch to zoom"
                } else if map.show_paths {
                    "Click a path to add a maneuver"
                } else {
                    "Right-click a world to focus"
                },
            );
        }
        if frame.node.is_some() && self.planner.active() {
            let active = matches!(self.focus, Focus::Node(_));
            if key(
                g,
                planner::FOCUS_BUTTON,
                if active {
                    "RETURN TO SELF   N"
                } else {
                    "FOCUS NODE   N"
                },
                active,
            ) || g.hit(b'N')
            {
                if active {
                    self.select_focus(Focus::Craft);
                } else {
                    self.focus_node();
                }
            }
        }
        (g.mx, g.my) = cursor;
        if let Some(focus) = picked {
            self.track(focus, f);
        } else if let Some(body) = focus_body {
            self.focus_body(body);
        }
        self.panel(g, f, &map, projected);
        if frame.target.is_some() {
            if map.show_paths {
                self.passes.markers(
                    g,
                    &map,
                    &self.coast,
                    &self.partner,
                    &self.planner.track,
                    true,
                );
            }
            let name = self.comparison.as_ref().and_then(|c| c.name(roster));
            self.passes.panel(g, f.time, name);
        }
        if let Some(menu) = self.body_menu {
            menu.draw(g);
        }
        action
    }

    fn refresh_partner(&mut self, g: &Canvas, f: &Flight, frame: Reference) {
        if let Some(t) = self
            .comparison
            .as_ref()
            .and_then(|c| c.ship(f))
            .or_else(|| f.live_target())
        {
            let source = (
                t.display_group().instances.len(),
                t.gear(),
                t.coast_epoch(),
                t.grounded(),
            );
            if self.partner.gear_changed(t.gears())
                || self.partner_source != Some(source)
                || self
                    .partner
                    .expired(t.sample(), t.coast_epoch().is_some() || t.grounded())
            {
                self.partner.forecast(t, &[]);
                self.partner_source = Some(source);
            }
            self.partner.layout(frame);
        } else if let Some(t) = f.target() {
            let source = (t.instances().len(), t.gear(), t.coast_epoch(), t.parked());
            if self.partner.gear_changed(t.gears())
                || self.partner_source != Some(source)
                || self
                    .partner
                    .expired(t.sample(), t.coast_epoch().is_some() || t.parked())
            {
                self.partner.forecast_target(t, f.terrain());
                self.partner_source = Some(source);
            }
            self.partner.layout(frame);
        }
        if frame.target.is_some() {
            self.passes
                .update(f.time, &self.coast, &self.partner, &self.planner);
            self.passes.input(g);
        } else if !self.partner.data.samples.is_empty() {
            self.invalidate_partner();
        }
    }

    fn plot(
        &mut self,
        g: &mut Canvas,
        f: &Flight,
        area: Rect,
        frame: Reference,
        map: &map_camera::Projection,
        projected: Option<body_menu::ProjectedOrbit>,
    ) -> (Option<(Sample, Path)>, Option<map_track::PreparedPick>) {
        map.submit(g, frame, f);
        if map.overview() {
            if map.draw_overview(g, frame.center(Body::Sun)) {
                self.focus_system();
            }
            return (None, None);
        }
        let first_burn = self.planner.preview_start();
        let here = frame.position(f.sample());
        let ship = map.project(here);
        let worlds = map_worlds::Worlds::new(map, frame);
        let disks = worlds.disks();
        let viewport = rect(0., 0., g.w, g.h);
        worlds.orbits(g, map, frame.origin.time);
        if !map.show_paths {
            self.tags.used.clear();
            if let Some(menu) = self.body_menu {
                self.tags.reserve(menu.bounds.inset(-4.));
            }
            self.vessels.draw(g, area, &mut self.tags);
            worlds.markers(g, map, area, &mut self.tags, None, f.body);
            return (None, None);
        }
        // The same body can be in different positions on the coast and planned paths.
        let encounters = || {
            self.coast.encounters().chain(
                self.planner
                    .track
                    .encounters()
                    .filter(|e| first_burn.is_some_and(|burn| e.burns >= burn)),
            )
        };
        let mut last = [None; Body::ALL.len()];
        for event in encounters() {
            let child = event.child;
            let previous = &mut last[child as usize];
            if previous.is_none_or(|p| (event.center - p).len() * map.scale > 1.)
                && (event.center - frame.center(child)).len() * map.scale > 1.
            {
                map.body_outline(g, event.center, child);
                *previous = Some(event.center);
            }
        }
        let view = map_track::View {
            map,
            disks,
            ship: f.sample(),
            readout: projected.map_or((Path::Pilot, 0), |p| (p.path, p.patch)),
        };
        let mut last = map.sample(view.ship);
        let mut anchor = map.origin.anchor(view.ship.body);
        let mut epoch = f.coast_epoch();
        for &(s, previous_epoch) in self.flown.iter().rev() {
            let previous = map.sample(s);
            if previous.t >= last.t
                || (previous.p.z >= map.near
                    && last.p.z >= map.near
                    && distance_sq(map.screen(previous.p), map.screen(last.p)) < 2.)
            {
                continue;
            }
            // The two sides of a parent-frame change may be far apart.
            // Never draw a fictitious chord across the gap in the trail.
            let previous_anchor = map.origin.anchor(s.body);
            if anchor != previous_anchor {
                anchor = previous_anchor;
                last = previous;
                epoch = previous_epoch;
                continue;
            }
            let coasting = epoch.is_some() && epoch == previous_epoch;
            map.trace(
                viewport,
                [previous, last],
                |t| {
                    if coasting {
                        s.coast_at(t).map(|s| map.sample(s))
                    } else {
                        None
                    }
                },
                |a, b| {
                    map.orbit_segment(g, disks, a.p, b.p, |g, u, v, hidden| {
                        g.line(u, v, 0.95, orbit_color(TRAIL, hidden));
                    });
                },
            );
            last = previous;
            epoch = previous_epoch;
        }
        self.pins.clear();
        // A plain hover can share the coast's exact subdivisions. With
        // right clicks, active planned paths, or masked cursors the normal
        // picker still runs at its original point in the input flow.
        let cursor = (g.mx, g.my);
        let prepare = first_burn.is_none()
            && !self.planner.active()
            && !self.camera.dragging()
            && self.body_menu.is_none()
            && !g.i.right_pressed
            && !g.i.right_down
            && g.over(area)
            && f.status == Status::Flying
            && !f.grounded()
            && self.vessels.hit(cursor).is_none()
            && ship.is_none_or(|p| distance_sq(p, cursor) > 144.);
        let coast_pick = self.coast.plot(
            g,
            &view,
            &mut self.pins,
            Path::Pilot,
            prepare.then_some(cursor),
        );
        if let Some(target) = frame.target {
            let target_view = map_track::View {
                ship: target,
                ..view
            };
            self.partner
                .plot(g, &target_view, &mut self.pins, Path::Target, None);
        }
        if let Some(burn) = first_burn {
            self.planner
                .track
                .plot(g, &view, &mut self.pins, Path::Planned(burn), None);
        }
        let tags = &mut self.tags;
        tags.used.clear();
        if frame.target.is_some() {
            self.passes.markers(
                g,
                map,
                &self.coast,
                &self.partner,
                &self.planner.track,
                false,
            );
        }
        if let Some(menu) = self.body_menu
            && !g.i.right_pressed
        {
            tags.reserve(menu.bounds.inset(-4.));
        }
        let over_node = if self.planner.active() {
            tags.reserve(node_controls::PANEL.inset(-2.));
            self.planner.reserve(tags, map, area, g)
        } else {
            false
        };
        if let Some(p) = ship {
            tags.reserve(rect(p.0 - 16., p.1 - 16., 32., 32.));
        }
        self.vessels.draw(g, area, tags);
        if let Some(p) = ship {
            let i = self
                .coast
                .data
                .samples
                .partition_point(|s| s.time <= f.time);
            let heading = self
                .coast
                .points
                .get(i)
                .filter(|_| self.coast.data.samples[i].body == f.body)
                .and_then(|&s| map.project(s))
                .or_else(|| map.project(here + f.direction() * (25. / map.scale)))
                .unwrap_or(p);
            spacecraft(g, p, heading);
        }
        let crossings = || {
            encounters().flat_map(|event| {
                let path = if event.burns > 0 {
                    Path::Planned(first_burn.unwrap())
                } else {
                    Path::Pilot
                };
                let id = map_details::Id::crossing(path, &event);
                let entering = event.sample.body == event.child;
                id.marker_points(map, event.sample, |v, p| {
                    area.has(p.0, p.1)
                        && map.radius(v, event.child.soi()) > 10.
                        && ship.is_none_or(|q| distance_sq(p, q) > 26. * 26.)
                })
                .into_iter()
                .flatten()
                .map(move |p| (p, id, entering))
            })
        };
        for ((x, y), _, _) in crossings() {
            tags.reserve(rect(x - 13., y - 13., 26., 26.));
        }
        let mut hover = apsis_ui::markers(g, area, tags, &self.pins, ship, !over_node);
        for (track, path) in [
            (&self.coast, Some(Path::Pilot)),
            (&self.planner.track, first_burn.map(Path::Planned)),
        ] {
            let (Some(impact), Some(path)) = (track.data.impact, path) else {
                continue;
            };
            let center = frame.origin.center_at(impact.body, impact.time);
            if (center - frame.center(impact.body)).len() * map.scale > 1. {
                map.body_outline(g, center, impact.body);
            }
            if let Some(p) = map.project(frame.position(impact))
                && ship.is_none_or(|q| distance_sq(p, q) > 1024.)
            {
                let (x, y) = p;
                g.circle(x, y, 8., DARK);
                for d in [-4., 4.] {
                    g.line((x - 4., y - d), (x + 4., y + d), 2.45, RED);
                }
                let label = tags.callout(g, area, p, "IMPACT", RED);
                if !over_node
                    && (label.is_some_and(|r| g.over(r))
                        || distance_sq(p, (g.mx, g.my)) <= 13. * 13.)
                {
                    hover = Some(map_details::Id::impact(
                        path,
                        impact.body,
                        track.data.patches.len() - 1,
                    ));
                }
            }
        }
        for (p, id, entering) in crossings() {
            if !over_node && distance_sq(p, (g.mx, g.my)) <= 14. * 14. {
                hover = Some(id);
            }
            crossing_marker(g, p, entering, id.color(map.origin.body));
        }
        worlds.markers(g, map, area, tags, ship, f.body);
        (
            self.draw_details(g, f, area, map, hover, !over_node),
            coast_pick,
        )
    }
}

trait Radius {
    fn local(self) -> Vec3;
    fn local_radius(self) -> f64;
}
impl Radius for Sample {
    fn local(self) -> Vec3 {
        self.pos - self.body.position(self.time)
    }
    fn local_radius(self) -> f64 {
        self.local().len()
    }
}

#[derive(Clone, Copy)]
struct Reference {
    origin: Origin,
    entry: Option<(Vec3, f64)>,
    node: Option<Sample>,
    target: Option<Sample>,
}
impl Reference {
    fn new(f: &Flight, focus: Focus) -> Self {
        let body = match focus {
            Focus::Body(body) => body,
            Focus::System => Body::Sun,
            _ => f.body,
        };
        Self {
            origin: Origin::new(body, f.time),
            node: None,
            target: f.target_sample(),
            entry: None,
        }
    }
    fn center(self, body: Body) -> Vec3 {
        body.relative_position(self.origin.body, self.origin.time)
    }
    fn position(self, s: Sample) -> Vec3 {
        self.origin.position(s)
    }
}

fn distance_sq(a: Point, b: Point) -> f32 {
    (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)
}

/// The arrow crosses a gap in the ring, pointing inward on encounter.
fn crossing_marker(g: &mut Canvas, (x, y): Point, entering: bool, color: Color) {
    use std::f32::consts::{FRAC_PI_4, TAU};
    g.circle(x, y, CROSSING_RADIUS, DARK);
    g.arc(
        (x, y),
        8.5,
        -FRAC_PI_4 + 0.48,
        TAU - FRAC_PI_4 - 0.48,
        2.4,
        color,
    );
    let (tail, tip, base) = if entering {
        (9., -2., 3.)
    } else {
        (-1., 10., 5.)
    };
    let point = |d: f32, side: f32| (x + d + side, y - d + side);
    g.line(point(tail, 0.), point(base, 0.), 4.5, DARK);
    g.line(point(tail, 0.), point(base, 0.), 2.6, color);
    g.triangle(point(tip, 0.), point(base, -3.), point(base, 3.), color);
}

fn spacecraft(g: &mut Canvas, (x, y): Point, heading: Point) {
    let (s, c) = (heading.1 - y).atan2(heading.0 - x).sin_cos();
    let vertex = |a: f32, b: f32| (x + c * a - s * b, y + s * a + c * b);
    g.circle(x, y, 14., DARK);
    g.ring(x, y, 14., 1.5, GOLD);
    for side in [-1., 1.] {
        g.triangle(
            vertex(11., 0.),
            vertex(-8., 7. * side),
            vertex(-4., 0.),
            GOLD,
        );
    }
}

#[derive(Default)]
struct Tags {
    used: Vec<Rect>,
}
impl Tags {
    fn reserve(&mut self, r: Rect) {
        self.used.push(r);
    }
    fn callout(
        &mut self,
        g: &mut Canvas,
        area: Rect,
        (x, y): Point,
        label: &str,
        color: Color,
    ) -> Option<Rect> {
        let w = 16. + 8. * label.len() as f32;
        let area = area.inset(-8.);
        for (dx, dy) in [
            (15., -35.),
            (15., 13.),
            (-15. - w, -35.),
            (-15. - w, 13.),
            (-w * 0.5, -54.),
            (-w * 0.5, 32.),
            (86., -11.),
            (-86. - w, -11.),
            (65., -87.),
            (-65. - w, -87.),
            (65., 65.),
            (-65. - w, 65.),
            (-w * 0.5, -108.),
            (-w * 0.5, 86.),
            // A capture burn can sit exactly on Pe. Leave room outside
            // the swept area of all six maneuver handles for its label.
            (110., -102.),
            (-110. - w, -102.),
            (110., 80.),
            (-110. - w, 80.),
            (145., -11.),
            (-145. - w, -11.),
            // At real lunar distances both apsides can project onto the
            // same maneuver handles. Leave a second row outside the gizmo.
            (145., -41.),
            (145., 19.),
            (-145. - w, -41.),
            (-145. - w, 19.),
            (45., -138.),
            (-45. - w, -138.),
            (45., 116.),
            (-45. - w, 116.),
        ] {
            let r = rect(x + dx, y + dy, w, 22.);
            if !area.has(r.x, r.y)
                || !area.has(r.right(), r.bottom())
                || self.used.iter().any(|old| {
                    r.x < old.right()
                        && r.right() > old.x
                        && r.y < old.bottom()
                        && r.bottom() > old.y
                })
            {
                continue;
            }
            self.reserve(r.inset(-3.));
            let anchor = (x.clamp(r.x + 4., r.right() - 4.), y.clamp(r.y, r.bottom()));
            let d = (anchor.0 - x).hypot(anchor.1 - y).max(1.);
            let start = (x + 6. * (anchor.0 - x) / d, y + 6. * (anchor.1 - y) / d);
            g.line(start, anchor, 2., DARK);
            g.line(start, anchor, 0.9, alpha(color, 185));
            g.rounded(r, 4., DARK);
            g.center(r.cx(), r.y + 3., 13., color, MONO, label);
            return Some(r);
        }
        None
    }
}

fn map_panel(width: f32) -> Rect {
    rect(width - 205., 100., 191., 384.)
}

fn apsis_row(width: f32, i: usize) -> Rect {
    let panel = map_panel(width);
    rect(panel.x + 11., panel.y + 77. + i as f32 * 30., 169., 30.)
}

impl Chart {
    fn panel(
        &mut self,
        g: &mut Canvas,
        f: &Flight,
        map: &map_camera::Projection,
        projected: Option<body_menu::ProjectedOrbit>,
    ) {
        self.world_selector(g, f.body);
        let r = map_panel(g.w);
        let (x, y) = (r.x + 11., r.y);
        g.rounded(r, 5., 0x171d22e8);
        let scale = map.scale;
        let orbit_color = projected.map_or_else(
            || Path::Pilot.color(0, f.body, map.origin.body),
            |p| p.path.color(p.patch, p.sample.body, map.origin.body),
        );
        let (label, ink) = if let Some(p) = projected {
            g.txt(
                x + 5.,
                y + 10.,
                12.,
                WHITE,
                BOLD,
                format_args!("{} PASS", world_name(p.sample.body)),
            );
            (
                if matches!(p.path, Path::Planned(_)) {
                    "PLAN"
                } else {
                    "COAST"
                },
                orbit_color,
            )
        } else {
            g.txt(x + 5., y + 10., 12., WHITE, BOLD, "ORBITAL MAP");
            (world_name(f.body), MUTED)
        };
        g.right(x + 164., y + 10., 12., ink, MONO, label);
        for (focus, label, button) in [
            (Focus::Craft, "SELF", rect(x, y + 35., 58., 31.)),
            (Focus::Path, "TRAJECTORY", rect(x + 62., y + 35., 107., 31.)),
        ] {
            if key(g, button, label, self.focus == focus) {
                self.select_focus(focus);
            }
        }
        let elements = projected.map_or_else(|| f.orbit(), |p| p.sample.orbit());
        well(g, rect(x, y + 74., 169., 126.));
        for (i, (label, altitude)) in [("Ap", elements.apoapsis), ("Pe", Some(elements.periapsis))]
            .into_iter()
            .enumerate()
        {
            let row = apsis_row(g.w, i);
            if g.over(row) {
                g.fill(row, 0x6fd6ff19);
            }
            let color = if altitude.is_some_and(|h| h < 0.) {
                RED
            } else {
                orbit_color
            };
            let top = row.y + 6.;
            g.txt(x + 10., top, 13., color, BOLD, label);
            if let Some(h) = altitude {
                let (value, unit) = distance_units(h.abs());
                let sign = if h < 0. { "-" } else { "" };
                g.right(
                    x + 159.,
                    top,
                    14.,
                    color,
                    MONO,
                    format_args!("{sign}{value:.2} {unit}"),
                );
            } else {
                g.right(x + 159., top, 14., color, MONO, "Unbound");
            }
        }
        g.txt(x + 10., y + 144., 11., MUTED, BOLD, "INC");
        g.right(
            x + 159.,
            y + 142.,
            14.,
            WHITE,
            MONO,
            format_args!("{:.2} deg", elements.inclination),
        );
        let (caption, seconds, color) = if let Some(p) = projected {
            if let Some(t) = p.impact {
                ("IMPACT", Some((t - f.time).ceil()), RED)
            } else {
                ("ENTRY", Some((p.entry - f.time).ceil()), orbit_color)
            }
        } else if let Some(s) = self.coast.data.impact
            && !f.grounded()
        {
            ("IMPACT", Some((s.time - f.time).ceil()), RED)
        } else {
            ("PERIOD", elements.period, WHITE)
        };
        g.txt(x + 10., y + 174., 11., MUTED, BOLD, caption);
        if let Some(seconds) = seconds {
            let t = seconds.round() as u64;
            g.right(
                x + 159.,
                y + 172.,
                14.,
                color,
                MONO,
                format_args!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
            );
        } else {
            g.right(x + 159., y + 172., 14., MUTED, MONO, "--");
        }
        for (i, (color, name)) in [
            (ORBIT, "Coast prediction"),
            (CHILD, "Child orbit"),
            (PATCH, "Next patch"),
            (PLAN, "After maneuver"),
            (TRAIL, "Flown"),
        ]
        .into_iter()
        .enumerate()
        {
            let line_y = y + 210. + 16. * i as f32;
            if color == PLAN {
                for offset in [5., 14., 23.] {
                    g.line((x + offset, line_y), (x + offset + 6., line_y), 1.6, color);
                }
            } else {
                g.line(
                    (x + 5., line_y),
                    (x + 30., line_y),
                    if color == TRAIL { 0.95 } else { 1.55 },
                    color,
                );
            }
            g.txt(x + 40., line_y - 7., 12., MUTED, NORMAL, name);
        }
        if key(g, rect(x, y + 285., 33., 30.), "-", false) {
            self.camera.magnify(1. / 1.8);
        }
        if key(g, rect(x + 136., y + 285., 33., 30.), "+", false) {
            self.camera.magnify(1.8);
        }
        if key(g, rect(x + 37., y + 285., 95., 30.), "RESET", false) {
            self.follow_craft();
            self.camera = MapCamera::default();
        }
        let mode = if self.rotate_parent {
            "ROTATING FRAME"
        } else {
            "PARENT ORBITS"
        };
        if key(g, rect(x, y + 319., 169., 29.), mode, self.rotate_parent) {
            self.rotate_parent = !self.rotate_parent;
        }
        ruler(g, scale, (r.cx(), r.bottom() - 12.));
    }
}

// The perspective ruler measures distance in the plane of the pivot.
fn ruler(g: &mut Canvas, scale: f64, (center, y): Point) {
    let length = scale_length(scale);
    let width = (length * scale) as f32;
    for edge in [center - width * 0.5, center + width * 0.5] {
        g.line((edge, y - 5.), (edge, y + 4.), 1.6, WHITE);
    }
    g.line(
        (center - width * 0.5, y),
        (center + width * 0.5, y),
        1.6,
        WHITE,
    );
    let (value, unit) = distance_units(length);
    g.center(
        center,
        y - 21.,
        13.,
        WHITE,
        MONO,
        format_args!("{value:.0} {unit}"),
    );
}

/// Major divisions of the map ruler and the distant range rings.
fn scale_length(scale: f64) -> f64 {
    let target = 135. / scale;
    let unit = 10_f64.powf(target.log10().floor());
    unit * if target >= 5. * unit {
        5.
    } else if target >= 2. * unit {
        2.
    } else {
        1.
    }
}

pub(crate) fn distance_units(metres: f64) -> (f64, &'static str) {
    if metres >= 1e12 {
        (metres / 1e12, "Tm")
    } else if metres >= 1e9 {
        (metres / 1e9, "Gm")
    } else if metres >= 1e6 {
        (metres / 1e6, "Mm")
    } else if metres >= 1e3 {
        (metres / 1e3, "km")
    } else {
        (metres, "m")
    }
}
