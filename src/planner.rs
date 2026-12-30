//! Editor state lives with the map. The flight controller only receives a
//! time target and a direction cue, never the preview impulse itself.
use super::*;
use astral_explorers::flight::Maneuver;
use map_camera::Projection;
use node_controls::{Action, Controls};
use node_geometry::Marker;
#[path = "node_menu.rs"]
mod node_menu;
use node_menu::OrbitMenu;

pub(super) const FOCUS_BUTTON: Rect = rect(23., 482., 129., 32.);

/// The gauge and warp command must agree even when the rounded countdown
/// reads zero. Subtract half the duration from the absolute node epoch once.
#[derive(Clone, Copy)]
pub(crate) struct BurnTiming {
    pub duration: f64,
    pub start: f64,
}

/// Lock the inertial goal on the first powered step. Neither the editable
/// components nor the steering cue should shrink as thrust accumulates.
#[derive(Clone, Copy)]
struct BurnProgress {
    selection: (usize, Maneuver),
    baseline: Vec3,
    goal: Vec3,
}

#[derive(Default)]
pub(super) struct Planner {
    nodes: Vec<Maneuver>,
    selected: usize,
    first: usize,    // start of the forecast slice, including a late impulse
    upcoming: usize, // first node with an editable map hub
    burn: Option<BurnProgress>,
    remaining: Option<Vec3>,
    timing: Option<BurnTiming>,
    dirty: bool,
    pub target: Option<(f64, Vec3)>,
    pub track: Track,
    drag_path: Track,
    dragging: Option<Point>,
    controls: Controls,
    menu: Option<OrbitMenu>,
}

impl Planner {
    pub(super) fn save_plan(&self, out: &mut crate::view_bytes::Output) {
        out.count(self.nodes.len());
        out.count(self.selected);
        for node in &self.nodes {
            out.number(node.time);
            out.number(node.prograde);
            out.number(node.normal);
            out.number(node.radial);
        }
        out.optional(self.target, |out, (epoch, cue)| {
            out.number(epoch);
            out.vector(cue);
        });
    }
    pub(super) fn load_plan(input: &mut crate::view_bytes::Input<'_>) -> Option<Self> {
        let count = input.count(4096)?;
        let selected = input.count(count.saturating_sub(1))?;
        let mut nodes = Vec::with_capacity(count);
        let mut time = 0.;
        for _ in 0..count {
            time = input.number(time, 1e16)?;
            nodes.push(Maneuver {
                time,
                prograde: input.number(-1e7, 1e7)?,
                normal: input.number(-1e7, 1e7)?,
                radial: input.number(-1e7, 1e7)?,
            });
        }
        let target = input.optional(|v| {
            let time = nodes.get(selected)?.time;
            Some((v.number(time, time)?, v.vector(2e7)?))
        })?;
        Some(Self {
            nodes,
            selected,
            target,
            dirty: true,
            ..Self::default()
        })
    }
}

impl Chart {
    pub(crate) const MIN_BURN: f64 = 1e-6;

    pub(crate) fn burn_estimate(&self) -> (Option<Vec3>, Option<BurnTiming>) {
        (self.planner.remaining, self.planner.timing)
    }

    pub(crate) fn burn_start(&self) -> Option<f64> {
        self.planner.burn_start()
    }

    pub(crate) fn remove_selected_node(&mut self, f: &Flight) {
        let before = self.planner.selection();
        self.planner.remove_selected();
        self.keep_node_focus(before);
        self.planner.refresh(f, false);
    }
    /// Inserting or removing an earlier burn shifts the focused node's index.
    pub(super) fn keep_node_focus(&mut self, (count, selected): (usize, usize)) {
        let Focus::Node(i) = self.focus else { return };
        if self.planner.nodes.len() < count {
            if i == selected {
                self.follow_craft();
            } else if selected < i {
                self.focus = Focus::Node(i - 1);
            }
        } else if self.planner.nodes.len() > count && self.planner.selected <= i {
            self.focus = Focus::Node(i + 1);
        }
    }

    pub(crate) fn dismiss_node_controls(&mut self) {
        self.body_menu = None;
        self.pressed_pin = None;
        self.planner.reset_interaction();
    }
}

impl Planner {
    /// An elapsed node can retain a steering cue, and a partial burn has
    /// an estimate of time left. Neither offers a new start deadline.
    fn burn_start(&self) -> Option<f64> {
        let (index, node) = self.selected()?;
        let start = self.timing?.start;
        (!self.dirty
            && self.reachable().contains(&index)
            && self.remaining.is_none()
            && node.magnitude() >= Chart::MIN_BURN
            && start.is_finite()
            && start < node.time)
            .then_some(start)
    }

    pub(crate) fn selected(&self) -> Option<(usize, Maneuver)> {
        Some((self.selected, *self.nodes.get(self.selected)?))
    }

    pub fn selection(&self) -> (usize, usize) {
        (self.nodes.len(), self.selected)
    }

    pub fn reachable(&self) -> std::ops::Range<usize> {
        self.upcoming..self.first + self.track.data.nodes.len()
    }

    pub fn focus(&self, index: usize) -> Option<Sample> {
        self.reachable()
            .contains(&index)
            .then(|| self.track.data.nodes[index - self.first].sample)
    }
    pub fn active(&self) -> bool {
        !self.nodes.is_empty()
    }
    fn residual(&self) -> Option<(usize, Vec3)> {
        // A late burn replaces the last expired slot in the slice. No other
        // past nodes (including elapsed time markers) enter the forecast.
        self.remaining
            .map(|dv| (self.selected.saturating_sub(self.first), dv))
    }
    pub fn preview_start(&self) -> Option<usize> {
        let residual = self.residual();
        self.nodes[self.first..]
            .iter()
            .enumerate()
            .position(|(i, n)| match residual {
                Some((at, dv)) if i == at => dv != Vec3::ZERO,
                _ => n.magnitude() > 0.,
            })
            .map(|i| i + 1)
            .filter(|&i| i <= self.track.data.nodes.len())
    }
    pub fn refresh(&mut self, f: &Flight, refresh: bool) {
        let selected = self.selected();
        let active = self
            .burn
            .filter(|b| Some(b.selection) == selected && b.baseline != f.thrust_delta_v);
        let remaining = active.map(|b| b.goal - (f.thrust_delta_v - b.baseline));
        self.upcoming = self.nodes.partition_point(|n| n.time < f.time);
        // Keep the current burn in the forecast through its scheduled time.
        // Afterward the residual starts now, even on a cached unpowered coast.
        let late = remaining.is_some() && self.selected < self.upcoming;
        let first = self.upcoming - usize::from(late);
        let moved = late
            && self
                .track
                .data
                .nodes
                .first()
                .is_none_or(|n| n.sample.time != f.time);
        if first != self.first || refresh || self.dirty || remaining != self.remaining || moved {
            self.first = first;
            self.remaining = remaining;
            if first < self.nodes.len() {
                let residual = self.residual();
                f.forecast_plan_into(&mut self.track.data, &self.nodes[first..], residual);
                self.track.invalidate_projection();
            } else {
                self.track.clear();
            }
            if self.menu.is_some() {
                self.menu = self.orbit_menu(f);
            }
            self.dirty = false;
        }
        // Keep the last steering cue when the scheduled epoch passes.
        if self.selected >= self.upcoming {
            self.target = self
                .track
                .data
                .nodes
                .get(self.selected - first)
                .map(|state| {
                    let node = self.nodes[self.selected];
                    (node.time, state.delta_v(node))
                });
        }
        self.timing = selected.and_then(|(_, node)| {
            let duration = f.burn_time(remaining.map_or_else(|| node.magnitude(), |v| v.len()))?;
            duration.is_finite().then_some(BurnTiming {
                duration,
                start: node.time - 0.5 * duration,
            })
        });
        if active.is_none() {
            // Ignore unrelated thrust more than a minute before burn start.
            self.burn = selected.and_then(|selection| {
                let node = selection.1;
                let lead = self.timing.map_or(node.time, |t| t.start) - f.time;
                if node.magnitude() < Chart::MIN_BURN || lead > 60. {
                    return None;
                }
                Some(BurnProgress {
                    selection,
                    goal: self.target?.1,
                    baseline: f.thrust_delta_v,
                })
            });
        }
    }
    pub fn insert(&mut self, node: Maneuver) {
        let at = self.nodes.partition_point(|n| n.time < node.time);
        self.nodes.insert(at, node);
        self.selected = at;
        self.changed();
    }
    fn remove_selected(&mut self) {
        self.nodes.remove(self.selected);
        self.selected = self.selected.min(self.nodes.len().saturating_sub(1));
        self.changed();
    }
    fn changed(&mut self) {
        self.dirty = true;
        self.target = None;
        self.reset_interaction();
    }
    fn reset_interaction(&mut self) {
        self.controls.reset_drag();
        self.dragging = None;
        self.menu = None;
    }
    fn edit(&mut self, mut node: Maneuver, now: f64) {
        for component in [&mut node.prograde, &mut node.normal, &mut node.radial] {
            *component = component.clamp(-10_000., 10_000.);
        }
        if self.selected < self.upcoming && self.nodes[self.selected].time != node.time {
            self.nodes[self.selected..self.upcoming].rotate_left(1);
            self.selected = self.upcoming - 1;
        }
        let prev = self
            .selected
            .checked_sub(1)
            .map_or(now, |i| self.nodes[i].time.max(now));
        let next = self
            .nodes
            .get(self.selected + 1)
            .map_or(f64::INFINITY, |n| n.time);
        if self.nodes[self.selected].time != node.time {
            node.time = node.time.clamp(prev, next.max(prev));
        }
        self.target = None;
        self.nodes[self.selected] = node;
        self.dirty = true;
    }

    pub(super) fn marker<'a>(&self, i: usize, map: &'a Projection) -> Option<Marker<'a>> {
        if !map.show_paths || i < self.upcoming {
            return None;
        }
        let index = i.checked_sub(self.first)?;
        let state = self.track.data.nodes.get(index)?;
        Marker::new(
            map,
            map.origin.position(state.sample),
            state,
            i == self.selected,
        )
    }

    /// Reserve the open controls before placing labels. Suppress apsis
    /// tooltips under a node even on the frame that opens its menu.
    pub fn reserve(&self, tags: &mut Tags, map: &Projection, area: Rect, g: &Canvas) -> bool {
        let clicked = self
            .pressed_node(g, area, map)
            .filter(|_| g.i.right_pressed);
        let Some(marker) = self.marker(clicked.unwrap_or(self.selected), map) else {
            return false;
        };
        let (x, y) = marker.hub.p;
        if !area.inset(-15.).has(x, y) {
            return false;
        }
        if self.menu.is_some() || clicked.is_some() {
            let r = OrbitMenu::bounds((x, y), area).inset(-10.);
            tags.reserve(r);
            if g.over(r) {
                return true;
            }
        } else if marker.reserve(tags, g) {
            return true;
        }
        marker.hub.contains((g.mx, g.my), 3.)
    }

    pub(super) fn pressed_node(&self, g: &Canvas, area: Rect, map: &Projection) -> Option<usize> {
        if !(g.i.pressed || g.i.right_pressed)
            || g.over(node_controls::PANEL)
            || g.over(FOCUS_BUTTON)
        {
            return None;
        }
        // The selected hub is foremost, even when another node is colocated.
        std::iter::once(self.selected)
            .chain(self.first..self.nodes.len())
            .find(|&i| {
                self.marker(i, map).is_some_and(|marker| {
                    let (x, y) = marker.hub.p;
                    area.inset(-15.).has(x, y) && marker.hub.contains((g.mx, g.my), 3.)
                })
            })
    }

    fn draw_nodes(
        &mut self,
        g: &mut Canvas,
        area: Rect,
        map: &Projection,
        now: f64,
    ) -> (bool, Action) {
        for i in (self.first..self.nodes.len())
            .filter(|&i| i != self.selected)
            .chain(std::iter::once(self.selected))
        {
            let Some(marker) = self.marker(i, map) else {
                continue;
            };
            let p = marker.hub.p;
            if !area.inset(-15.).has(p.0, p.1) {
                continue;
            }
            if i == self.selected {
                if let Some(menu) = self.menu {
                    let result = menu.draw(g, area, p, self.nodes[i], now);
                    node_controls::draw_hub(g, &marker, i + 1, false);
                    return result;
                }
                return (
                    false,
                    self.controls.handles(g, &marker, i + 1, self.nodes[i]),
                );
            }
            node_controls::draw_hub(g, &marker, i + 1, false);
        }
        (false, Action::None)
    }

    pub fn interact(
        &mut self,
        g: &mut Canvas,
        view: Interaction<'_>,
        camera: &mut MapCamera,
    ) -> MapAction {
        let Interaction {
            area,
            map,
            frame,
            base,
            coast_pick,
            f,
            warping,
            over_vessel,
            apsis_hover,
        } = view;
        let cursor = (g.mx, g.my);
        let mut result = MapAction::None;
        let mut captured = false;
        if self.active() {
            let pressed = self.pressed_node(g, area, map);
            if g.i.right_pressed {
                if let Some(i) = pressed {
                    let open = self.menu.is_none() || self.selected != i;
                    self.selected = i;
                    self.reset_interaction();
                    self.refresh(f, false);
                    if open {
                        self.menu = self.orbit_menu(f);
                    }
                    captured = true;
                    result = MapAction::Cancel;
                } else {
                    self.menu = None;
                }
            }
            let (on_menu, handles) = self.draw_nodes(g, area, map, f.time);
            let reached = self.reachable().contains(&self.selected);
            let panel = self.controls.panel(
                g,
                (&self.nodes, self.selected),
                f.time,
                warping,
                reached,
                self.burn_start()
                    .filter(|_| f.status == Status::Flying && !f.grounded()),
            );
            captured |= self.controls.captured(g) || g.over(FOCUS_BUTTON) || on_menu;
            if self.menu.is_some() && !on_menu && (g.i.pressed || !matches!(panel, Action::None)) {
                self.menu = None;
                // Dismiss without accidentally adding a node on the path below.
                captured |= pressed.is_none();
            }
            let action = if g.hit(8) || g.hit(127) {
                Action::Remove
            } else if matches!(handles, Action::None) {
                panel
            } else {
                handles
            };
            if !matches!(action, Action::None) {
                captured = true;
                result = MapAction::Cancel;
            }
            match action {
                Action::None | Action::Cancel => {}
                Action::Warp(time) => result = MapAction::Warp(time),
                Action::Remove => self.remove_selected(),
                Action::Select(i) => {
                    self.selected = i;
                    self.changed();
                }
                Action::Edit(node) => self.edit(node, f.time),
            }
            if !captured
                && let Some(i) = pressed
                && g.i.pressed
            {
                self.selected = i;
                self.changed();
                self.dragging = Some(cursor);
                let before = &self.nodes[self.upcoming..i];
                self.drag_path.forecast(f, before);
                result = MapAction::Cancel;
            }
            if let Some(start) = self.dragging {
                captured = true;
                if distance_sq(start, cursor) > 4. && self.selected >= self.upcoming {
                    self.drag_path.layout(frame);
                    if let Some(pick) =
                        self.drag_path
                            .pick(map, g, f, self.selected - self.upcoming)
                    {
                        let mut node = self.nodes[self.selected];
                        node.time = pick.time;
                        self.edit(node, f.time);
                    }
                }
                if !g.i.down {
                    self.dragging = None;
                }
            }
        }
        if !captured
            && map.show_paths
            && self.menu.is_none()
            && !camera.dragging()
            // Vessel hover labels and double-clicks take priority over
            // maneuver previews and clicks on the path beneath them.
            && !over_vessel
            && g.over(area)
            && apsis_hover.is_none_or(|(_, path)| path != Path::Target)
            && f.status == Status::Flying
            && !f.grounded()
        {
            let burn = self.preview_start();
            // Clicking an apsis label or marker selects the physical event
            // epoch, even if another branch is closer to the cursor.
            let snap = apsis_hover.filter(|(event, path)| {
                event.time > f.time
                    && (matches!(path, Path::Planned(_))
                        || burn
                            .is_none_or(|n| event.time <= self.track.data.nodes[n - 1].sample.time))
            });
            let candidate = if let Some((event, _)) = snap {
                Some(map_track::Pick {
                    point: cursor,
                    time: event.time,
                    distance_sq: 0.,
                })
            } else if burn.is_some() {
                self.track.pick(map, g, f, 0)
            } else {
                coast_pick
                    .and_then(|pick| pick.at((g.mx, g.my)))
                    .unwrap_or_else(|| base.pick(map, g, f, 0))
            };
            if let Some(pick) = candidate.filter(|p| p.distance_sq <= 11. * 11.) {
                let (x, y) = pick.point;
                let time = pick.time;
                if apsis_hover.is_none() && !g.i.right_down {
                    g.ring(x, y, 5.5, 1.7, PLAN);
                    let r = rect(
                        (x + 12.).min(area.right() - 157.),
                        (y - 36.).max(area.y),
                        157.,
                        24.,
                    );
                    g.rounded(r, 5., DARK);
                    let t = (time - f.time).round() as u64;
                    g.center(
                        r.cx(),
                        r.y + 5.,
                        11.,
                        PLAN,
                        MONO,
                        format_args!("+ NODE  T-{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
                    );
                }
                if g.i.pressed {
                    self.insert(Maneuver {
                        time,
                        ..Default::default()
                    });
                    captured = true;
                    result = MapAction::Cancel;
                }
            }
        }
        // Publish the updated burn to the steering cue in the same frame.
        // Otherwise selecting another node briefly looks like deleting it.
        if self.dirty {
            self.refresh(f, false);
        }
        camera.navigate(g, area, captured);
        result
    }
}

pub(super) struct Interaction<'a> {
    pub area: Rect,
    pub map: &'a Projection,
    pub frame: Reference,
    pub f: &'a Flight,
    pub base: &'a Track,
    pub coast_pick: Option<map_track::PreparedPick>,
    pub warping: bool,
    pub over_vessel: bool,
    pub apsis_hover: Option<(Sample, Path)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};
    use astral_explorers::craft::Craft;

    fn impulse(planner: &Planner, index: usize) -> Vec3 {
        let path = &planner.track.data;
        let patch = path.patches.iter().find(|p| p.burns == index + 1).unwrap();
        path.samples[patch.samples.start].vel - path.nodes[index].sample.vel
    }

    #[test]
    fn planned_impulse_tracks_the_gauge_before_and_after_node_time() {
        let mut craft = Craft::default();
        craft.set_config(9, Default::default()).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        let mut chart = Chart::default();
        let burn = Maneuver {
            time: 2.,
            prograde: 75.,
            normal: 3.,
            radial: -1.,
        };
        let later = Maneuver {
            time: 125.,
            prograde: 10.,
            ..Default::default()
        };
        chart.add_node(later);
        chart.add_node(burn);
        chart.refresh(&f);
        let goal = chart.target().unwrap().1;
        let baseline = f.thrust_delta_v;
        f.set_throttle(0.5);
        for time in [0.5, 2., 2.5, 3., 4.] {
            if time > 2.5 {
                f.set_throttle(0.);
            }
            let previous = f.thrust_delta_v;
            f.step_to(time);
            if time > 2.5 {
                assert_eq!(f.thrust_delta_v, previous);
            }
            let state = (f.sample(), f.mass(), f.thrust_delta_v);
            chart.refresh(&f);
            let p = &chart.planner;
            let residual = goal - (f.thrust_delta_v - baseline);
            assert!(residual.len() < burn.magnitude());
            assert!(
                (impulse(p, 0) - residual).len() < 1e-8,
                "at {time}s: predicted {:?}, remaining {residual:?}",
                impulse(p, 0)
            );
            assert_eq!(p.track.data.nodes[0].sample.time, time.max(burn.time));
            assert_eq!(p.focus(0).is_some(), time <= burn.time);
            assert_eq!(p.focus(1).unwrap().time, later.time);
            assert!((impulse(p, 1) - p.track.data.nodes[1].delta_v(later)).len() < 1e-8);
            assert_eq!(p.nodes, [burn, later]);
            assert_eq!(state, (f.sample(), f.mass(), f.thrust_delta_v));
        }
    }

    #[test]
    fn planned_impulse_skips_expired_markers_and_vanishes_at_zero() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut p = Planner::default();
        let later = Maneuver {
            time: 30.,
            prograde: 10.,
            ..Default::default()
        };
        p.insert(later);
        p.insert(Maneuver {
            time: 3.,
            ..Default::default()
        });
        p.insert(Maneuver {
            time: 2.,
            prograde: 50.,
            ..Default::default()
        });
        p.refresh(&f, true);
        let goal = p.target.unwrap().1;
        f.step_to(4.);
        f.thrust_delta_v = goal * 0.5;
        p.refresh(&f, true);
        assert_eq!(p.reachable(), 2..3);
        assert_eq!(p.preview_start(), Some(1));
        assert!((impulse(&p, 0) - goal * 0.5).len() < 1e-8);
        assert_eq!(p.focus(2).unwrap().time, later.time);
        f.thrust_delta_v = goal;
        p.refresh(&f, false);
        assert_eq!(p.preview_start(), Some(2));
        assert_eq!(impulse(&p, 0), Vec3::ZERO);
        assert!((impulse(&p, 1) - p.track.data.nodes[1].delta_v(later)).len() < 1e-8);
    }

    #[test]
    fn planned_impulse_accounts_for_overshoot_and_resets_on_edit() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut p = Planner::default();
        let mut node = Maneuver {
            time: 300.,
            prograde: 20.,
            ..Default::default()
        };
        p.insert(node);
        p.refresh(&f, true);
        // Earlier unrelated thrust does not advance the gauge.
        f.thrust_delta_v = Vec3::Y * 30.;
        p.refresh(&f, false);
        assert!(p.remaining.is_none());
        assert!((impulse(&p, 0) - p.target.unwrap().1).len() < 1e-8);

        node.time = 5.;
        p.edit(node, f.time);
        p.refresh(&f, false);
        let goal = p.target.unwrap().1;
        let baseline = f.thrust_delta_v;
        let overshoot = goal * 0.25 + Vec3::Z * 4.;
        f.thrust_delta_v = baseline + goal + overshoot;
        p.refresh(&f, false);
        assert!((impulse(&p, 0) + overshoot).len() < 1e-8);
        assert_eq!(p.target.unwrap().1, goal);

        node.normal = 7.;
        p.edit(node, f.time);
        p.refresh(&f, false);
        assert!(p.remaining.is_none());
        assert!((impulse(&p, 0) - p.track.data.nodes[0].delta_v(node)).len() < 1e-8);
    }

    fn draw(chart: &mut Chart, f: &Flight, input: Input) -> Maneuver {
        let mut output = Frame::default();
        chart.draw(&mut Canvas::new(&mut output, &input), f, false);
        assert!(!chart.camera.dragging());
        assert_eq!(chart.planner.nodes.len(), 1);
        chart.planner.nodes[0]
    }

    fn held_change(sign: f32, distance: f32, fps: usize) -> f64 {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut chart = Chart::default();
        chart.focus_body(Body::Earth);
        chart.camera.set_view(21., 37., 1.);
        chart.add_node(Maneuver {
            time: 370.,
            prograde: 30.,
            ..Default::default()
        });
        let initial = draw(&mut chart, &f, test_input());
        let frame = Reference::new(&f, chart.focus);
        let area = rect(210., 105., 925., 500.);
        let map = chart.camera.view(area, chart.focus, frame, &f, &[], true);
        let marker = chart.planner.marker(0, &map).unwrap();
        let start = marker.cap(0, sign, 0.).p;
        let (dx, dy) = (start.0 - marker.hub.p.0, start.1 - marker.hub.p.1);
        let input = |pull: f32| Input {
            mx: start.0 + dx * pull / dx.hypot(dy),
            my: start.1 + dy * pull / dx.hypot(dy),
            dt: 1. / fps as f32,
            down: true,
            ..test_input()
        };
        let press = Input {
            pressed: true,
            ..input(0.)
        };
        assert_eq!(draw(&mut chart, &f, press), initial);
        let mut last = initial;
        for _ in 0..fps {
            let next = draw(&mut chart, &f, input(distance));
            assert!((next.prograde - last.prograde) * f64::from(sign) > 0.);
            assert_eq!(
                Maneuver {
                    prograde: initial.prograde,
                    ..next
                },
                initial
            );
            last = next;
        }
        assert_eq!(draw(&mut chart, &f, input(0.)), last);
        let reversed = draw(&mut chart, &f, input(-distance));
        assert!((reversed.prograde - last.prograde) * f64::from(sign) < 0.);
        let release = Input {
            down: false,
            released: true,
            ..input(160.)
        };
        assert_eq!(draw(&mut chart, &f, release), reversed);
        assert_eq!(draw(&mut chart, &f, test_input()), reversed);
        last.prograde - initial.prograde
    }

    #[test]
    fn holding_a_handle_integrates_its_signed_pull_in_real_time() {
        let change = held_change(1., 40., 30);
        assert!((held_change(1., 40., 120) - change).abs() < 1e-6);
        assert!((held_change(-1., 40., 30) + change).abs() < 0.002);
        assert!(held_change(1., 12., 30) < change / 4.);
    }

    #[test]
    fn numeric_scrubbing_remains_stepped_and_absolute() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut chart = Chart::default();
        chart.add_node(Maneuver {
            time: 370.,
            ..Default::default()
        });
        let mut input = Input {
            mx: 110.,
            my: 272.,
            down: true,
            pressed: true,
            ..test_input()
        };
        draw(&mut chart, &f, input.clone());
        input.pressed = false;
        input.mx += 16.;
        for _ in 0..3 {
            assert_eq!(draw(&mut chart, &f, input.clone()).prograde, 2.);
        }
    }
}
