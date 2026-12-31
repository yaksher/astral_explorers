use crate::{draw::*, model, spatial};
mod airfoil;
mod balance;
mod catalogue;
pub(crate) use catalogue::Scroll;
mod config;
mod debug;
mod designs;
mod engine;
mod files;
pub(crate) use designs::Field as TextField;
use designs::Title;
mod floating;
mod gizmo;
mod legs;
mod link_scope;
mod loads;
mod orbits;
use gizmo::Tool;
#[cfg(test)]
mod performance;
mod placement;
mod rendezvous;
mod ruler;
mod stages;
mod strut;
mod supports;
mod touch;
#[cfg(test)]
mod ui_performance;
mod weld;
mod wind;
#[cfg(test)]
mod workshop_tests;
use astral_explorers::craft::{self, Craft, Part, PlacementError, Profile, Report, Source};
use astral_explorers::flight::{Body, G0};
use placement::{Candidate, Tools};
use spatial::BayView;
use std::collections::VecDeque;

const LEFT: f32 = 278.;
const RIGHT: f32 = 248.;
const TOP: f32 = 64.;
const FOOT: f32 = 44.;
const DIAL_HEIGHT: f32 = 97.;
// Reserved mesh ID shared with vehicleVertex. Attached and parked IDs
// together occupy only 0..128, leaving this outside the pickable range.
// A blocked preview is outside both the attached and detached ID ranges.
const BLOCKED: usize = u32::MAX as usize;
const STEEL: Color = 0xa6b3beff;
const AMBER: Color = 0xffb440ff;
const MINT: Color = 0x9df4adff;
const BLACK: Color = 0x0c1116ff;

fn contact_marker(
    g: &mut Canvas,
    camera: &spatial::Camera,
    bay: Rect,
    r: Rect,
    point: astral_explorers::flight::Vec3,
) {
    let (x, y) = camera.project(point.x as f32, -point.y as f32, point.z as f32);
    if camera.view_point(point).z < 0.1 || !bay.inset(18.).has(x, y) || r.has(x, y) {
        return;
    }
    let side = if x + 180. < bay.right() { 1. } else { -1. };
    let end = (x + side * 48., (y - 40.).max(bay.y + 22.));
    let tag = rect(
        if side > 0. { end.0 } else { end.0 - 125. },
        end.1 - 13.,
        125.,
        26.,
    );
    if (tag.right() <= r.x || tag.x >= r.right() || tag.bottom() <= r.y || tag.y >= r.bottom())
        && tag.x >= bay.x
        && tag.right() <= bay.right()
    {
        let p = (x + side * 9., y - 7.);
        g.line(p, end, 3.5, BLACK);
        g.line(p, end, 1.5, GOLD);
        g.rounded(tag, 4., 0x111921f5);
        g.center(tag.cx(), tag.cy() - 7., 12., GOLD, BOLD, "First contact");
    }
    g.ring(x, y, 11., 4., BLACK);
    g.ring(x, y, 11., 2., GOLD);
    g.circle(x, y, 3., GOLD);
}

// Keep the top and bottom rails consistent in assembly and weld preview.
fn rails(g: &mut Canvas) {
    g.gradient(rect(0., 0., g.w, TOP), 0x363c42ff, 0x252a30ff);
    g.fill(rect(0., TOP - 1., g.w, 1.), BLACK);
    let y = g.h - FOOT;
    g.gradient(rect(0., y, g.w, FOOT), 0x272d33ff, 0x1d2227ff);
    g.fill(rect(0., y, g.w, 1.), 0x525b61ff);
}

fn toolbar_color(g: &mut Canvas, r: Rect, enabled: bool) -> Color {
    if !enabled {
        return DIM;
    }
    if g.over(r) {
        bevel(g, r, 3., 0x555e66ff, 0x424b52ff);
        AMBER
    } else {
        WHITE
    }
}

fn find_shortcut(g: &Canvas) -> bool {
    g.hit(b'F')
        && (g.i.keys[crate::platform::CONTROL] != 0 || g.i.hits[crate::platform::CONTROL] != 0)
}

fn control(g: &Canvas) -> bool {
    if g.i.pressed {
        g.i.press_control
    } else {
        g.i.keys[crate::platform::CONTROL] != 0
    }
}

// A pickup is a draft. Only a valid drop may change the design or history.
struct Grip {
    source: Source,
    lifted: Box<Candidate>,
    surface_mesh: std::cell::OnceCell<Box<spatial::Model>>,
    vehicle_grab: Option<astral_explorers::flight::Vec3>,
    turns: u8,
    tilt: [i16; 3],
}
impl Grip {
    fn new(source: Source, craft: Craft, index: usize, view: BayView) -> Self {
        Self {
            source,
            surface_mesh: Default::default(),
            lifted: Box::new(Candidate {
                held: Default::default(),
                report: craft.check(),
                craft,
                index,
                view,
            }),
            vehicle_grab: None,
            turns: 0,
            tilt: [0; 3],
        }
    }
}

pub enum Destination {
    Center,
    Flight(Departure),
}

pub enum Departure {
    // Force the walk for a boarding capture, independent of the VAB setting.
    Boarding,
    Pad,
    Runway,
    Splash,
    Meteors,
    Asteroids,
    Orbit(Body),
    Rendezvous,
}

pub struct Editor {
    pub connected: bool,
    pub craft: Craft,
    title: Title,
    library: files::Library,
    dialog: Option<designs::Dialog>,
    pub(crate) manual_boarding: bool,
    pub report: Report,
    revision: u64,
    welding: Option<weld::Preview>,
    struts: Option<strut::Preview>,
    stand_tool: bool,
    wind: Option<Box<wind::Preview>>,
    legs: Option<Box<legs::Preview>>,
    rendezvous: rendezvous::Setup,
    orbit_selection: Option<usize>,
    debug_menu: bool,
    selected: Option<usize>,
    grip: Option<Grip>,
    touch_part: Option<usize>,
    part_window: Option<config::Window>,
    // Original geometry and physical links for a single slider gesture.
    config_origin: Option<Craft>,
    engine: Option<Box<engine::Designer>>,
    airfoil: Option<Box<airfoil::Designer>>,
    baseline: Option<Box<airfoil::Baseline>>,
    right_click: Option<(usize, f32, f32)>,
    orbit: spatial::Orbit,
    view: BayView,
    parked_scene: floating::ParkedScene,
    ruler: ruler::Ruler,
    tools: Tools,
    balance: balance::Balance,
    loads: Option<loads::Preview>,
    handle: Option<gizmo::Drag>,
    handle_cache: gizmo::HandleCache,
    copy: usize,
    category: catalogue::Category,
    part_query: String,
    catalogue_scroll: catalogue::Scroll,
    catalogue_filter: catalogue::FilterCache,
    catalogue_chrome: catalogue::Chrome,
    catalogue_captions: catalogue::Captions,
    estimates: stages::Estimates,
    stage_scroll: usize,
    stage_icons: stages::Icons,
    stage_drag: Option<stages::Drag>,
    undo: VecDeque<(Craft, BayView, Title)>,
    redo: Vec<(Craft, BayView, Title)>,
    notice: Option<(&'static str, f32)>,
}
impl Default for Editor {
    fn default() -> Self {
        Self::with_design(Craft::default(), "Kestrel", false)
    }
}
impl Editor {
    pub fn lunar() -> Self {
        Self::with_design(Craft::lunar(), "Saturn V", false)
    }

    pub(crate) fn with_design(craft: Craft, title: &str, horizontal: bool) -> Self {
        let report = craft.check();
        let mut estimates = stages::Estimates::default();
        estimates.sea_level = horizontal;
        let mut tools = Tools::default();
        if horizontal {
            tools.grab_ring(2, true);
        }
        Self {
            view: BayView::assembly(report.size).frame_all(&report, &craft),
            parked_scene: floating::ParkedScene::default(),
            ruler: ruler::Ruler::default(),
            craft,
            report,
            connected: false,
            revision: 0,
            title: Title::new(title),
            library: files::Library::default(),
            dialog: None,
            manual_boarding: false,
            welding: None,
            struts: None,
            stand_tool: false,
            wind: None,
            legs: None,
            rendezvous: rendezvous::Setup::default(),
            orbit_selection: None,
            debug_menu: false,
            selected: None,
            grip: None,
            touch_part: None,
            part_window: None,
            config_origin: None,
            engine: None,
            airfoil: None,
            baseline: None,
            right_click: None,
            orbit: spatial::Orbit::assembly(horizontal),
            tools,
            balance: balance::Balance::default(),
            loads: None,
            handle: None,
            handle_cache: gizmo::HandleCache::default(),
            copy: 0,
            category: catalogue::Category::All,
            part_query: String::new(),
            catalogue_scroll: catalogue::Scroll::default(),
            catalogue_filter: catalogue::FilterCache::default(),
            catalogue_chrome: catalogue::Chrome::default(),
            catalogue_captions: catalogue::Captions::default(),
            estimates,
            stage_scroll: 0,
            stage_icons: stages::Icons::default(),
            stage_drag: None,
            undo: VecDeque::new(),
            redo: Vec::new(),
            notice: None,
        }
    }
}
impl Editor {
    fn survey() -> Craft {
        Craft::decode(include_str!("../examples/ducted-jet.craft")).expect("Dove Jet demo")
    }
    pub(crate) fn plane_bench() -> Self {
        Self::with_design(Self::survey(), "Dove Jet", true)
    }

    pub(crate) fn is_hangar(&self) -> bool {
        self.orbit.horizontal
    }

    pub(crate) fn preview_open(&self) -> bool {
        self.rendezvous.open() || self.orbit_selection.is_some()
    }

    pub(crate) fn preview_craft(&self, g: &mut Canvas, time: f32) {
        let bay = rect(0., 0., g.w, g.h);
        g.scene(0, bay, time);
        let area = rect(430., 0., g.w - 430., g.h);
        let parts = self.report.instances();
        let struts = spatial::design_struts(&self.craft, &self.report, parts);
        self.view.draw(g, area, &self.orbit, parts, struts, false);
        g.fill(bay, 0x050f1c30);
    }

    pub fn design_name(&self) -> &str {
        &self.title.text
    }

    pub fn notify(&mut self, what: &'static str) {
        self.notice = Some((what, 3.));
    }
    fn invalidate_preview(&mut self) {
        self.revision = self
            .revision
            .checked_add(1)
            .expect("editor revision exhausted");
        self.welding = None;
        self.struts = None;
        self.stand_tool = false;
        self.wind = None;
        self.engine = None;
        self.airfoil = None;
        self.baseline = None;
        self.legs = None;
        self.orbit_selection = None;
        self.loads = None;
    }
    fn changed(&mut self, report: Report, selected: Option<usize>) {
        self.invalidate_preview();
        self.report = report;
        if self.selected != selected {
            self.copy = 0;
        }
        self.selected = selected;
        self.part_window = None;
        self.config_origin = None;
        self.right_click = None;
        self.handle = None;
        self.touch_part = None;
        self.grip = None;
        self.stage_scroll = 0;
        self.stage_drag = None;
        self.notice = None;
    }
    fn remember(&mut self, previous: Craft) {
        if self.undo.len() == 64 {
            self.undo.pop_front();
        }
        self.undo
            .push_back((previous, self.view, self.title.clone()));
        self.redo.clear();
    }
    fn commit(&mut self, craft: Craft, report: Report, selected: Option<usize>) {
        self.commit_at(craft, report, selected, self.view);
    }
    fn commit_at(&mut self, craft: Craft, report: Report, selected: Option<usize>, view: BayView) {
        let previous = std::mem::replace(&mut self.craft, craft);
        let (welds, struts) = self.craft.design_links();
        let (old_welds, old_struts) = previous.design_links();
        self.remember(previous);
        self.view = view.fit(&report, self.is_hangar());
        self.changed(report, selected);
        match (welds < old_welds, struts < old_struts) {
            (true, true) => self.notify("Welds and struts removed"),
            (true, false) => self.notify("Welds removed"),
            (false, true) => self.notify("Struts removed"),
            _ => {}
        }
    }
    pub(crate) fn replace(&mut self, c: Craft) {
        self.orbit = spatial::Orbit::assembly(self.is_hangar());
        self.category = catalogue::Category::All;
        self.part_query.clear();
        self.catalogue_scroll = catalogue::Scroll::default();
        let report = c.check();
        let view = BayView::assembly(report.size).frame_all(&report, &c);
        self.commit_at(c, report, None, view);
        self.title = Title::new("Untitled");
    }

    pub(crate) fn load_jets(&mut self) {
        self.replace(Craft::rcs_trainer());
        self.title = Title::new("Mercury RCS");
    }
    fn history(&mut self, back: bool) {
        let old = if back {
            self.undo.pop_back()
        } else {
            self.redo.pop()
        };
        if let Some((old, view, title)) = old {
            let other = (
                std::mem::replace(&mut self.craft, old),
                std::mem::replace(&mut self.view, view),
                std::mem::replace(&mut self.title, title),
            );
            if back {
                self.redo.push(other)
            } else {
                self.undo.push_back(other)
            }
            self.changed(self.craft.check(), None);
        }
    }
    fn apply(&mut self, edit: Result<(Craft, usize), &'static str>) {
        match edit {
            Ok((craft, index)) => {
                let report = craft.check();
                self.commit(craft, report, Some(index));
            }
            Err(problem) => self.notify(problem),
        }
    }
    fn nudge(&mut self, index: usize, up: bool, ctrl: bool) {
        match self.craft.nudge(index, up, ctrl) {
            Ok((craft, dest)) => {
                let report = craft.check();
                self.commit(craft, report, Some(dest));
            }
            Err(reason) => self.notify(reason),
        }
    }
    fn remove(&mut self, i: usize) {
        self.remove_selection(i, false);
    }
    fn remove_selection(&mut self, i: usize, single: bool) {
        match self.craft.remove_selection(i, single) {
            Ok(craft) => {
                let report = craft.check();
                let view = self.after_pickup(i, &craft);
                self.commit_at(craft, report, None, view);
            }
            Err(problem) => self.notify(problem),
        }
    }
    fn rotate(&mut self, i: usize, left: bool) {
        let mut c = self.craft.clone();
        let turn = if left { -15 } else { 15 };
        self.apply(c.tilt(i, [0, turn, 0]).map(|()| (c, i)));
    }
    fn after_pickup(&self, index: usize, remaining: &Craft) -> BayView {
        let mut view = self.view;
        let removed = self.craft.stack_len().saturating_sub(remaining.stack_len());
        if !remaining.is_empty() && removed > 0 && index + 1 == removed {
            // Keep the surviving nose fixed, including multi-part lifts.
            view.tip.y -= f64::from(self.report.instances()[removed].depth);
        }
        view
    }
    fn pick_up(&mut self, index: usize, copying: bool, single: bool) {
        let draft = if copying {
            self.craft.duplicated(index, [0; 3])
        } else {
            self.craft.park_selection(index, [0; 3], 0, single)
        };
        match draft {
            Ok((craft, id)) => {
                if self.craft.is_mount(index) {
                    self.tools
                        .grab_ring(self.craft.copies(index), self.craft.mirror_group(index));
                }
                // A copy, like a catalog part, has no original to delete.
                // The lifted draft carries its settings and descendants.
                let source = if copying {
                    Source::New(self.craft.part(index).unwrap())
                } else {
                    Source::Existing(index)
                };
                let view = if copying {
                    self.view
                } else {
                    self.after_pickup(index, &craft)
                };
                self.grip = Some(Grip::new(source, craft, id, view));
            }
            Err(reason) => self.notify(reason),
        }
    }

    fn discard_held(&mut self) {
        if let Some(grip) = self.grip.take()
            && let Source::Existing(index) = grip.source
        {
            // Moving the whole vehicle never creates a floating group.
            if grip.vehicle_grab.is_some() {
                self.remove(index);
                return;
            }
            // Discard exactly what the pickup took, even if Control changed.
            let lift = grip.lifted;
            match lift.craft.discard_floating(lift.index) {
                Ok(craft) => {
                    let report = craft.check();
                    self.commit_at(craft, report, None, lift.view);
                }
                Err(message) => self.notify(message),
            }
        }
    }

    #[cfg(test)]
    fn lifted(&self) -> Option<&Candidate> {
        self.grip.as_ref().map(|grip| grip.lifted.as_ref())
    }

    fn reset_view(&mut self) {
        self.orbit = spatial::Orbit::assembly(self.is_hangar());
        self.view = self.view.frame_all(&self.report, &self.craft);
        if let Some(grip) = &mut self.grip {
            grip.lifted.view = grip
                .lifted
                .view
                .frame_all(&grip.lifted.report, &grip.lifted.craft);
        }
    }

    fn keys(&mut self, g: &Canvas) {
        if g.hit(b'Z') {
            self.history(true)
        }
        if g.hit(b'Y') {
            self.history(false)
        }
        if g.hit(27) {
            self.right_click = None;
            self.stage_drag = None;
            self.handle = None;
            if self.grip.take().is_none() {
                self.selected = None;
            }
            self.tools.tool = Tool::Place;
            return;
        }
        if self.stage_drag.is_some() || self.handle.is_some() {
            return;
        }
        if g.hit(b'C') {
            self.reset_view();
        }
        if control(g)
            && g.hit(b'D')
            && let Some(i) = self.selected
        {
            self.duplicate(g, i);
            return;
        }
        if let Some(grip) = &mut self.grip {
            if g.hit(8) || g.hit(127) {
                self.discard_held();
            } else if grip.vehicle_grab.is_none() {
                grip.rotate_input(g);
            }
            return;
        }
        if self.tools.tool == Tool::Rotate
            && let Some(index) = self.selected
            && let Some((axis, sign)) = gizmo::keyboard(g)
        {
            self.step(g, index, axis, sign);
            return;
        }
        if let Some(sel) = self.selected {
            if g.hit(8) || g.hit(127) {
                self.remove_selection(sel, g.i.hits[crate::platform::CONTROL_DELETE] != 0)
            } else if g.hit(b'Q') != g.hit(b'E') {
                self.rotate(sel, g.hit(b'Q'));
            } else {
                let up = g.i.hits[crate::platform::UP] != 0;
                if up || g.i.hits[crate::platform::DOWN] != 0 {
                    self.nudge(sel, up, control(g));
                }
            }
        }
    }
    fn pressure_button(h: f32, sea_level: bool) -> Rect {
        let x = LEFT + 11. + 325.;
        rect(
            x + if sea_level { 42. } else { 0. },
            h - FOOT + 5.,
            40.,
            34.,
        )
    }
    fn telemetry(&mut self, g: &mut Canvas, preview: Option<&Candidate>) {
        let preview = preview.or_else(|| self.grip.as_ref().map(|grip| grip.lifted.as_ref()));
        let y = g.h - FOOT;
        let x = LEFT + 11.;
        let (report, count, label) = if let Some(edit) = preview {
            (&edit.report, edit.craft.count(), "PREVIEW")
        } else {
            (&self.report, self.craft.count(), "VEHICLE")
        };
        lamp(g, x, y + 13., if preview.is_some() { AMBER } else { MINT });
        g.txt(x + 10., y + 6., 11., WHITE, BOLD, label);
        g.txt(
            x + 10.,
            y + 21.,
            12.,
            STEEL,
            MONO,
            format_args!("{count} {}", if count == 1 { "part" } else { "parts" }),
        );
        let sea_level = self.estimates.sea_level;
        let report = self.estimates.report(report);
        for (dx, width, tag, value, prec, unit) in [
            (78., 136., "MASS", report.mass / 1000., 2, "t"),
            (218., 103., "TWR", report.twr(), 2, ""),
        ] {
            let r = rect(x + dx, y + 5., width, 34.);
            well(g, r);
            g.txt(r.x + 7., y + 15., 11., STEEL, BOLD, tag);
            g.right(
                r.right() - 8.,
                y + 12.,
                15.,
                MINT,
                MONO,
                format_args!("{value:.prec$} {unit}"),
            );
        }
        for (sea, label) in [(false, "VAC"), (true, "SEA")] {
            key(g, Self::pressure_button(g.h, sea), label, sea == sea_level);
        }
        let r = rect(
            Self::pressure_button(g.h, true).right() + 2.,
            y + 5.,
            88.,
            34.,
        );
        well(g, r);
        g.right(r.right() - 6., r.y + 1., 11., STEEL, BOLD, "DELTA-V");
        g.right(
            r.right() - 6.,
            r.y + 14.,
            14.,
            MINT,
            MONO,
            format_args!("{:.0} m/s", report.dv),
        );
    }
    fn in_bay(&mut self, g: &mut Canvas, bay: Rect, show_ruler: bool) -> Option<Candidate> {
        let work = rect(LEFT, bay.y, bay.w - LEFT - RIGHT, bay.h);
        let over_tools = g.over(Tools::bounds())
            || (self.balance.loads && self.part_window.is_none() && g.over(loads::bounds(g.h)));
        // Keep the camera used to establish the drag until the release.
        if self.handle.is_none() {
            self.orbit.update_bay(
                g,
                if over_tools { Rect::default() } else { work },
                self.grip.is_none() && self.stage_drag.is_none(),
            );
        }
        if self.handle.is_some()
            && let Some(edit) = self.drag_handle(g, bay)
        {
            return Some(edit);
        }
        let inside = g.over(work) && !over_tools && self.stage_drag.is_none();
        if let Some(grab) = self.grip.as_ref().and_then(|grip| grip.vehicle_grab) {
            self.move_vehicle(g, bay, work, inside, grab);
            return None;
        }
        if let Some(grip) = &self.grip {
            let craft = &grip.lifted.craft;
            let report = &grip.lifted.report;
            let view = grip.lifted.view;
            let mut ghost = Vec::new();
            let beside_picker = g.over(rect(0., TOP, LEFT, g.h - TOP));
            if inside || beside_picker {
                let camera = view.camera(bay, &self.orbit);
                let candidate = if beside_picker {
                    let point = grip.beside_picker(&camera, work, g.my);
                    grip.free_preview(&camera, point)
                        .map(|edit| (edit, "Park"))
                        .map_err(PlacementError::Invalid)
                } else {
                    self.placement_target(g, work, &camera, grip)
                };
                match candidate {
                    Ok((edit, kind)) => {
                        let parked = edit.craft.is_floating(edit.index);
                        let camera =
                            edit.view
                                .draw_assembly(g, bay, &self.orbit, &edit.craft, &edit.report);
                        self.balance
                            .markers(g, &camera, self.estimates.report(&edit.report));
                        if parked {
                            spatial::highlight(g, None, Some(edit.index));
                        } else {
                            spatial::preview(g, edit.index);
                            placement::outline(g, &camera, &edit.held, work);
                        }
                        placement::held_nodes(g, &camera, &edit);
                        weld::tanks(g, &camera, &edit.report, work, Some(edit.index));
                        if !parked {
                            edit.placement_readout(g, work, kind);
                        }
                        if parked && inside {
                            let y = work.y + 87.;
                            g.rounded(rect(work.cx() - 150., y - 13., 300., 26.), 6., 0x131b24ee);
                            g.center(
                                work.cx(),
                                y - 8.,
                                13.,
                                WHITE,
                                BOLD,
                                if g.pointer.touch() {
                                    "Release to park in the bay"
                                } else {
                                    "Click to park in the bay"
                                },
                            );
                        }
                        if inside && g.pointer.place(g.i) {
                            let mut craft = edit.craft;
                            let added = if parked {
                                0
                            } else if craft.copies(edit.index)
                                > grip.lifted.craft.copies(grip.lifted.index)
                            {
                                craft.weld_expanded_placement(&edit.held)
                            } else {
                                craft.weld_placement(&edit.held)
                            };
                            let report = if added == 0 {
                                edit.report
                            } else {
                                craft.check()
                            };
                            self.commit_at(craft, report, Some(edit.index), edit.view);
                            if added > 0 {
                                self.notify("Contact welded   ·   V to edit");
                            }
                            return None;
                        }
                        return Some(edit);
                    }
                    Err(error) => {
                        let (reason, color) = match error {
                            PlacementError::Overlap(parts) => {
                                ghost = parts;
                                ("Parts overlap", RED)
                            }
                            PlacementError::Invalid(message) => {
                                if let Ok(free) = grip.free_preview(&camera, (g.mx, g.my)) {
                                    ghost = free.view.parked(&free.craft);
                                    ghost.retain(|v| v.index == free.index);
                                }
                                (message, AMBER)
                            }
                        };
                        placement::ghost_nodes(g, &camera, &ghost);
                        let y = work.y + 87.;
                        g.rounded(rect(work.cx() - 163., y - 13., 326., 26.), 6., 0x1b1715ec);
                        g.center(work.cx(), y - 8., 13., color, BOLD, reason);
                    }
                }
            }
            // Keep the lifted group off its old socket, including over the
            // catalog. Draw any blocked copies last for translucent blending.
            let mut visible = view.parked(craft);
            visible.retain(|v| v.index != grip.lifted.index);
            visible.extend_from_slice(report.instances());
            for v in &mut ghost {
                v.index = BLOCKED;
            }
            let blocked = !ghost.is_empty();
            visible.extend(ghost);
            let struts = spatial::design_struts(craft, report, &visible);
            let camera = view.draw(g, bay, &self.orbit, &visible, struts, false);
            if blocked {
                spatial::preview(g, BLOCKED);
            }
            self.balance
                .markers(g, &camera, self.estimates.report(report));
            return None;
        }
        let size = self.report.size;
        let height = size.height();
        let camera = if let Some(index) = self.part_window.and_then(|w| w.cutaway(&self.craft)) {
            // Hide only the selected fairing's shell in this private view.
            // The report and its physical geometry remain unchanged.
            let (visible, struts) =
                self.parked_scene
                    .prepare(self.view, &self.craft, &self.report, Some(index));
            self.view
                .draw(g, bay, &self.orbit, visible, struts.iter().copied(), false)
        } else {
            self.parked_scene
                .draw(self.view, g, bay, &self.orbit, &self.craft, &self.report)
        };
        self.balance
            .markers(g, &camera, self.estimates.report(&self.report));
        weld::tanks(g, &camera, &self.report, work, self.selected);
        self.part_click(g, &camera, inside);
        let hover = if inside && !g.i.right_down && (!g.i.down || g.i.pressed) {
            camera.pick(g)
        } else {
            None
        };
        let transforming = self.tools.tool != Tool::Place;
        let grabbed = transforming
            && self
                .selected
                .and_then(|i| self.focus_part(&self.craft, &self.report, i))
                .is_some_and(|part| self.handles(g, &camera, part, inside, 0));
        if g.i.pressed && inside && !grabbed {
            self.selected = hover;
            self.copy = hover.map_or(0, |index| self.closest_copy(g, &camera, index));
            if !transforming
                && !g.pointer.touch()
                && let Some(index) = hover
            {
                let copying = g.i.hits[crate::platform::OPTION_CLICK] != 0;
                if index == self.craft.root() && !copying && !control(g) {
                    self.pick_up_vehicle(g, &camera);
                } else {
                    self.pick_up(index, copying, control(g));
                }
            }
        }
        spatial::highlight(g, self.selected, hover);

        if self.craft.is_empty() && self.craft.floating_count() == 0 {
            let x = bay.cx();
            g.rounded(rect(x - 154., bay.cy() - 42., 308., 84.), 9., 0x101a24ec);
            g.center(x, bay.cy() - 28., 18., WHITE, BOLD, "Start a new vehicle");
            g.center(
                x,
                bay.cy() + 4.,
                14.,
                MUTED,
                NORMAL,
                if g.pointer.touch() {
                    "Tap a stack part or drag it here"
                } else {
                    "Click a stack part to place it here"
                },
            );
        } else if self.balance.loads
            && show_ruler
            && self.part_window.is_none()
            && self.grip.is_none()
        {
            self.loads
                .get_or_insert_with(|| loads::Preview::new(&self.craft))
                .draw(g, &camera, &self.report, work);
        } else if height > 0. && show_ruler && self.part_window.is_none() {
            let horizontal = self.is_hangar();
            self.ruler.draw(g, &camera, work, size, horizontal);
        }
        None
    }
    fn selection(&mut self, g: &mut Canvas) {
        let Some(j) = self.selected else { return };
        let p = self.craft.part(j).unwrap();
        let config = self.craft.config(j).unwrap();
        let copies = self.craft.copies(j);
        let amounts = self
            .report
            .loaded_amounts(j)
            .unwrap_or_else(|| config.amounts(p));
        let split = copies > 1 && self.craft.ring_number(j).is_some();
        let r = rect(g.w - RIGHT + 4., TOP + 14., RIGHT - 16., 194.);
        panel(g, r);
        lamp(g, r.x + 17., r.y + 20., AMBER);
        g.txt(
            r.x + 31.,
            r.y + 10.,
            15.,
            WHITE,
            BOLD,
            config::fitted_title(p, config, r.w - 41., 15., BOLD),
        );
        let x = r.x + 10.;
        let y = r.y + 38.;
        well(g, rect(x, y, r.w - 20., 30.));
        g.txt(
            x + 9.,
            y + 7.,
            12.,
            STEEL,
            MONO,
            format_args!(
                "{}  {copies}x",
                if self.craft.is_floating(j) {
                    "PARKED"
                } else {
                    "WET"
                }
            ),
        );
        g.right(
            r.right() - 20.,
            y + 6.,
            13.,
            MINT,
            MONO,
            format_args!(
                "{:.0} kg",
                (config.dry(p) + amounts.iter().sum::<f64>()) * f64::from(copies)
            ),
        );
        if key(
            g,
            rect(x, y + 110., if split { 92. } else { r.w - 20. }, 33.),
            if config::editable(p) {
                "Configure"
            } else {
                "Details"
            },
            self.part_window.is_some(),
        ) {
            self.open_part(g, j);
        }
        if split
            && key(
                g,
                rect(x + 95., y + 110., r.w - 115., 33.),
                if copies >= 4 {
                    "Split into pairs"
                } else {
                    "Unlink symmetry"
                },
                false,
            )
        {
            self.apply(self.craft.split_ring(j));
        }
        let rot = self.craft.pose(j).unwrap().rotation[1];
        g.center(
            r.cx(),
            y + 45.,
            13.,
            WHITE,
            MONO,
            format_args!("{} deg", rot),
        );
        let turn_left = key(g, rect(x, y + 36., 51., 31.), "<  Q", false);
        let turn_right = key(g, rect(r.right() - 61., y + 36., 51., 31.), "E  >", false);
        if turn_left || turn_right {
            self.rotate(j, turn_left);
        }
        for (i, (dx, w, label)) in [
            (0., 37., "Up"),
            (39., 51., "Down"),
            (92., 49., "Copy"),
            (143., 69., "Remove"),
        ]
        .into_iter()
        .enumerate()
        {
            if key(g, rect(x + dx, y + 74., w, 32.), label, false) {
                match i {
                    0 | 1 => self.nudge(j, i == 0, control(g)),
                    2 => self.duplicate(g, j),
                    3 => self.remove_selection(j, control(g)),
                    _ => {}
                }
            }
        }
    }
    fn toolbar(&mut self, g: &mut Canvas) -> Option<Destination> {
        g.gradient(rect(0., 0., LEFT, TOP - 1.), 0x303940ff, 0x1b2228ff);
        g.fill(rect(LEFT - 2., 0., 2., TOP), BLACK);
        g.triangle((24., 46.), (43., 13.), (40., 36.), AMBER);
        g.triangle((43., 13.), (59., 46.), (45., 37.), AMBER);
        g.line((28., 40.), (54., 23.), 2., AMBER);
        g.txt(
            68.,
            6.,
            16.,
            WHITE,
            BOLD,
            if self.is_hangar() {
                "PLANE HANGAR"
            } else {
                "VEHICLE ASSEMBLY"
            },
        );
        let back = rect(65., 28., 158., 30.);
        let center = key(g, back, "Space Center", false);
        let (x, y) = (back.x + 14., back.cy());
        g.line((x + 3., y - 5.), (x - 2., y), 2., STEEL);
        g.line((x - 2., y), (x + 3., y + 5.), 2., STEEL);
        let launch = rect(g.w - 173., 3., 159., 34.);
        let debug = rect(launch.x - 97., 11., 84., 40.);
        let files = LEFT + 10.;
        let idle = !self.part_window.is_some_and(config::Window::dragging)
            && self.grip.is_none()
            && self.handle.is_none()
            && self.stage_drag.is_none();
        for (i, (action, label)) in [
            (FileAction::New, "New"),
            (FileAction::Load, "Load"),
            (FileAction::Save, "Save"),
            (FileAction::SaveAs, "Save As"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = rect(files + i as f32 * 56., 7., 52., 48.);
            key(g, r, "", false);
            let c = if g.over(r) { GOLD } else { WHITE };
            toolbar_icon(g, action, r.cx(), r.y + 15., c);
            g.center(r.cx(), r.y + 29., 12., c, BOLD, label);
            if idle && g.clicked(r) {
                match action {
                    FileAction::New => self.replace(Craft::empty()),
                    FileAction::Load => self.browse(),
                    FileAction::Save => self.persist(),
                    FileAction::SaveAs => self.edit_title(true),
                }
            }
        }
        // Keep the name centered above the craft, with room for undo and redo.
        let width = (g.w - 2. * (files + 224. + 54.)).min(360.);
        let plate = rect((g.w - width) * 0.5, 10., width, 42.);
        well(g, plate);
        let hot = idle && g.over(plate);
        let name = &self.title.text;
        let width = plate.w - 44.;
        let measure = crate::platform::measure;
        let size = (19. * width / measure(name, 19., BOLD)).clamp(13., 19.);
        let ink = if hot { GOLD } else { WHITE };
        let y = plate.cy() - 0.65 * size;
        if measure(name, size, BOLD) <= width + 0.01 {
            g.center(plate.cx(), y, size, ink, BOLD, name);
        } else {
            // Preserve version numbers at the end of long filenames.
            let (mut head, tail) = name.split_at(name.len().saturating_sub(4));
            let room = width - measure("...", size, BOLD) - measure(tail, size, BOLD);
            while !head.is_empty() && measure(head, size, BOLD) > room {
                head = &head[..head.len() - 1];
            }
            g.center(
                plate.cx(),
                y,
                size,
                ink,
                BOLD,
                format_args!("{head}...{tail}"),
            );
        }
        let x = plate.right() - 16.;
        let y = plate.cy();
        let ink = if hot { GOLD } else { STEEL };
        g.line((x - 4., y + 4.), (x + 4., y - 4.), 3.5, ink);
        g.line((x + 5.5, y - 5.5), (x + 7., y - 7.), 3.5, ink);
        g.triangle((x - 7., y + 7.), (x - 6., y + 3.), (x - 3., y + 6.), ink);
        if hot && g.i.pressed {
            self.edit_title(false);
        }
        for j in 0..2 {
            let x = if j == 0 {
                plate.x - 49.
            } else {
                plate.right() + 5.
            };
            let r = rect(x, 11., 44., 40.);
            let enabled = if j == 0 {
                !self.undo.is_empty()
            } else {
                !self.redo.is_empty()
            };
            let c = toolbar_color(g, r, enabled);
            let d = if j == 0 { 1. } else { -1. };
            let x = r.cx();
            let y = r.cy();
            g.line((x - 9. * d, y - 4.), (x + 3. * d, y - 4.), 2.6, c);
            g.triangle(
                (x - 11. * d, y - 4.),
                (x - 4. * d, y - 10.),
                (x - 4. * d, y + 2.),
                c,
            );
            let (a, b) = if j == 0 { (-1.57, 1.57) } else { (1.57, 4.71) };
            g.arc((x + 3. * d, y + 2.), 6., a, b, 2.6, c);
            g.line((x + 3. * d, y + 8.), (x - 5. * d, y + 8.), 2.6, c);
            if g.clicked(r) && enabled {
                self.history(j == 0);
            }
        }
        let enabled = idle && !self.craft.is_empty();
        let open_debug = key(g, debug, "Debug", self.balance.loads);
        if let Some((text, t)) = self.notice {
            let width = debug.x - plate.right() - 66.;
            let size = 14. * (width / crate::platform::measure(text, 14., BOLD)).min(1.);
            g.center(
                debug.x - 8. - width * 0.5,
                31. - size * 0.65,
                size,
                AMBER,
                BOLD,
                text,
            );
            self.notice = (t > g.i.dt).then_some((text, t - g.i.dt));
        }
        let can_depart = enabled && !(self.is_hangar() && self.connected);
        let (a, b, label) = if !can_depart {
            (0x3c454cff, 0x30373eff, STEEL)
        } else if g.over(launch) {
            (0x6fe795ff, 0x49c878ff, BLACK)
        } else {
            (0x499b60ff, 0x33764aff, WHITE)
        };
        bevel(g, launch, 5., BLACK, BLACK);
        bevel(g, launch.inset(1.), 4., a, b);
        let x = launch.x + 29.;
        let y = launch.cy();
        if self.is_hangar() {
            g.line((x - 13., y + 8.), (x + 9., y + 8.), 2., label);
            g.line((x - 10., y + 2.), (x + 9., y - 4.), 3., label);
            g.triangle((x + 10., y - 5.), (x - 2., y - 1.), (x - 9., y - 8.), label);
            g.triangle(
                (x - 6., y + 1.),
                (x - 13., y + 1.),
                (x - 15., y - 4.),
                label,
            );
            g.txt(x + 19., y - 12., 18., label, BOLD, "RUNWAY");
        } else {
            // Silhouette of a rocket lifting off the pad.
            g.triangle((x, y - 14.), (x - 5., y - 6.), (x + 5., y - 6.), label);
            g.fill(rect(x - 5., y - 6., 10., 13.), label);
            for d in [-1., 1.] {
                g.triangle(
                    (x + d * 4., y),
                    (x + d * 10., y + 11.),
                    (x + d * 4., y + 7.),
                    label,
                );
            }
            g.circle(x, y - 3., 2.3, b);
            g.triangle((x - 3., y + 9.), (x + 3., y + 9.), (x, y + 14.), label);
            g.txt(x + 19., y - 12., 18., label, BOLD, "LAUNCH");
        }
        let row = rect(launch.x, 39., launch.w, 22.);
        if self.is_hangar() {
            g.center(
                row.cx(),
                row.cy() - 8.,
                12.,
                STEEL,
                BOLD,
                if self.connected {
                    "Solo runway only"
                } else {
                    "Eastbound   /   Idle start"
                },
            );
        } else if self.connected {
            g.center(
                row.cx(),
                row.cy() - 8.,
                12.,
                MINT,
                BOLD,
                "Launch in session",
            );
        } else {
            self.boarding_option(g, row, idle);
        }
        if idle && center {
            Some(Destination::Center)
        } else if idle && open_debug {
            self.open_debug();
            None
        } else if can_depart && (g.clicked(launch) || g.hit(13)) {
            Some(Destination::Flight(if self.is_hangar() {
                Departure::Runway
            } else {
                Departure::Pad
            }))
        } else {
            None
        }
    }

    fn boarding_option(&mut self, g: &mut Canvas, row: Rect, idle: bool) {
        if idle && g.clicked(row) {
            self.manual_boarding = !self.manual_boarding;
        }
        let color = toolbar_color(g, row, idle);
        let box_rect = rect(row.x + 10., row.cy() - 6., 12., 12.);
        g.fill(box_rect, color);
        g.fill(box_rect.inset(1.), BLACK);
        if self.manual_boarding {
            let tick = (box_rect.x + 5., row.cy() + 3.);
            g.line((box_rect.x + 2., row.cy()), tick, 2., MINT);
            g.line(tick, (box_rect.x + 10., row.cy() - 3.), 2., MINT);
        }
        g.txt(
            row.x + 30.,
            row.cy() - 8.,
            12.,
            color,
            BOLD,
            "Manual boarding",
        );
    }

    fn controls(&mut self, g: &mut Canvas) {
        let y = g.h - FOOT;
        // Four pixels of clearance on each side of the footer readout.
        let left = LEFT + 512.;
        let right = g.w - 431.;
        let (first, second) = self.tools.hint(g).unwrap_or(if g.pointer.touch() {
            if self.grip.is_some() {
                ("Drag to position", "Release to drop")
            } else {
                ("Tap part to edit", "Drag to move")
            }
        } else if self
            .grip
            .as_ref()
            .is_some_and(|grip| grip.vehicle_grab.is_some())
        {
            ("Click  Move craft", "Esc  Cancel")
        } else if self.grip.is_some() {
            ("QWEASD  Rotate", "Ctrl  Insert   /   Opt/Alt  Face")
        } else {
            ("RMB  Inspect / orbit", "Opt+Click  Copy")
        });
        let center = (left + right) * 0.5;
        if let Some(sea) = [false, true]
            .into_iter()
            .find(|&sea| g.over(Self::pressure_button(g.h, sea)))
        {
            let label = if sea {
                "Sea level   1 atm"
            } else {
                "Vacuum   0 atm"
            };
            g.center(center, y + 7., 12., GOLD, BOLD, label);
            g.center(center, y + 22., 11., WHITE, NORMAL, "Delta-v, TWR, thrust");
        } else if self.grip.is_none() && self.tools.hint(g).is_none() && right - left > 118. {
            let mut seats = 0u32;
            let mut charge = 0.;
            let mut probes = 0;
            for v in self.report.instances() {
                let s = v.part.spec();
                seats += u32::from(s.crew);
                charge += s.charge * v.part.equipment_scale(v.tank);
                probes += usize::from(s.probe);
            }
            g.center(
                center,
                y + 7.,
                12.,
                MINT,
                MONO,
                format_args!("{charge:.0} EC"),
            );
            g.center(
                center,
                y + 22.,
                11.,
                WHITE,
                NORMAL,
                format_args!("SEATS {seats}    PROBES {probes}"),
            );
        } else if right - left > 280. {
            g.center(
                center,
                y + 14.,
                12.,
                STEEL,
                NORMAL,
                format_args!("{first}      {second}"),
            );
        } else {
            g.center(center, y + 7., 11., WHITE, NORMAL, first);
            g.center(center, y + 22., 11., STEEL, NORMAL, second);
        }
        crate::ui_scale::selector(g, rect(g.w - 427., y + 7., 147., 30.), true);
        let x = g.w - 208.;
        g.txt(x - 49., y + 15., 12., STEEL, MONO, "VIEW");
        for (j, label) in ["-", "+"].into_iter().enumerate() {
            if key(g, rect(x + j as f32 * 100., y + 7., 32., 30.), label, false) {
                self.orbit.zoom =
                    (self.orbit.zoom + if j == 0 { -0.1 } else { 0.1 }).clamp(0.4, 3.);
            }
        }
        well(g, rect(x + 34., y + 7., 64., 30.));
        g.center(
            x + 66.,
            y + 13.,
            14.,
            MINT,
            MONO,
            format_args!("{:.0}%", self.orbit.zoom * 100.),
        );
        if key(g, rect(x + 136., y + 7., 60., 30.), "Reset", false) {
            self.reset_view();
        }
    }
    pub(crate) fn show_loads(&mut self) {
        self.balance.loads = true;
    }

    /// A second scene contact may turn a provisional pickup into a camera
    /// gesture. A control, tool or catalogue drag keeps its own capture.
    pub(crate) fn touch_camera_enabled(&self) -> bool {
        self.dialog.is_none()
            && (self.grip.is_none() || self.touch_part.is_some())
            && self.handle.is_none()
            && self.stage_drag.is_none()
            && !self.part_window.is_some_and(config::Window::dragging)
            && !self.stand_tool
            && self.struts.is_none()
            && self.welding.is_none()
            && self.engine.is_none()
            && self.airfoil.is_none()
            && self.wind.is_none()
            && self.legs.is_none()
            && !self.rendezvous.open()
            && self.orbit_selection.is_none()
            && !self.debug_menu
    }

    pub(crate) fn touch_scene_contains(&self, w: f32, h: f32, x: f32, y: f32) -> bool {
        self.touch_camera_enabled()
            && rect(LEFT, TOP, w - LEFT - RIGHT, h - TOP - FOOT).has(x, y)
            && !Tools::bounds().has(x, y)
            && !self
                .part_window
                .is_some_and(|window| window.covers(&self.craft, w, h, x, y))
            && !(self.balance.loads && self.part_window.is_none() && loads::bounds(h).has(x, y))
            && !self.touch_on_handle(rect(0., TOP, w, h - TOP - FOOT), (x, y))
    }

    pub(crate) fn touch_camera(&mut self, delta: crate::touch_gesture::Delta) {
        self.orbit.touch_camera(delta, (0.4, 3.));
    }

    #[cfg(test)]
    pub(crate) fn touch_camera_values(&self) -> (f64, f64, f32) {
        (self.orbit.yaw, self.orbit.elevation, self.orbit.zoom)
    }

    pub fn draw(&mut self, g: &mut Canvas, time: f32) -> Option<Destination> {
        if self.dialog.is_some() {
            self.draw_dialog(g, time, None);
            return None;
        }
        let ready = self.grip.is_none() && self.handle.is_none() && self.stage_drag.is_none();
        if self.stand_tool {
            self.draw_stands(g, time);
            return None;
        }
        if self.struts.is_some() {
            self.draw_struts(g, time, true);
            return None;
        }
        if self.welding.is_some() {
            self.draw_welds(g, time, true);
            return None;
        }
        if self.airfoil.is_some() {
            self.draw_airfoil(g, time);
            return None;
        }
        if self.engine.is_some() {
            self.draw_engine(g, time);
            return None;
        }
        if self.wind.is_some() {
            self.draw_wind(g, time, true);
            return None;
        }
        if self.legs.is_some() {
            self.draw_legs(g, time, true);
            return None;
        }
        if self.rendezvous.open() {
            return self.draw_rendezvous(g, time);
        }
        if let Some(selected) = self.orbit_selection {
            let action = self.draw_orbits(g, time, selected);
            if action.is_some() {
                self.debug_menu = false;
            }
            return action;
        }
        if self.debug_menu {
            return self.draw_debug(g, time);
        }
        if g.hit(27)
            && ready
            && self.part_window.is_none()
            && self.selected.is_none()
            && self.right_click.is_none()
            && self.tools.tool == Tool::Place
        {
            return Some(Destination::Center);
        }
        if find_shortcut(g)
            && ready
            && !g.i.down
            && !g.i.pressed
            && !self.part_window.is_some_and(config::Window::dragging)
        {
            self.find_parts();
            self.draw_dialog(g, time, None);
            return None;
        }
        if ready
            && self.part_window.is_none()
            && (g.hit(b'H') || g.clicked(balance::Balance::leg_button(g.h)))
        {
            match self.open_legs() {
                Ok(()) => {
                    self.draw_legs(g, time, false);
                    return None;
                }
                Err(reason) => self.notify(reason),
            }
        }
        if ready
            && self.part_window.is_none()
            && (g.hit(b'N') || g.clicked(balance::Balance::wind_button(g.h)))
        {
            match self.open_wind() {
                Ok(()) => {
                    self.draw_wind(g, time, false);
                    return None;
                }
                Err(error) => self.notify(error),
            }
        }
        if ready
            && !self.part_window.is_some_and(config::Window::dragging)
            && (g.hit(b'L') || g.clicked(Tools::strut_button()))
        {
            self.open_struts();
            self.draw_struts(g, time, false);
            return None;
        }
        if ready
            && !self.part_window.is_some_and(config::Window::dragging)
            && (g.hit(b'V') || g.clicked(Tools::weld_button()))
        {
            self.open_welds();
            self.draw_welds(g, time, false);
            return None;
        }
        let allow_keys = !self.part_window.is_some_and(|w| w.dragging() || g.hit(27));
        // A floating control owns the pointer until release, even when a
        // slider is dragged across another panel or off the vehicle.
        g.retain_editor_shapes();
        let mouse = (g.mx, g.my);
        if self.configure(g) {
            (g.mx, g.my) = (-1., -1.);
        }
        let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
        g.scene(0, bay, time);
        self.tools.input(g, ready);
        if allow_keys {
            self.keys(g);
        }
        let hover = self.catalogue(g, craft::parts(), time);
        // Read the footer before drawing either the stage rack or the
        // vehicle totals so the click applies to both in the same frame.
        for sea in [false, true] {
            if g.clicked(Self::pressure_button(g.h, sea)) {
                self.estimates.sea_level = sea;
            }
        }
        // A catalogue press and drop may arrive in the same display frame.
        // Hit-test the tile at Down, then preview/drop at the last position.
        let before_drop = (g.mx, g.my);
        if self.grip.is_some() {
            (g.mx, g.my) = g.pointer.drop_position(g);
        }
        // Text is composited after all plates, so hide the ruler behind the
        // open specification panel, including its floating height label.
        let preview = self.in_bay(g, bay, hover.is_none());
        (g.mx, g.my) = before_drop;
        if let crate::controls::PointerSource::Touch(Some(p)) = g.pointer
            && p.released
        {
            // A rejected drop abandons only the uncommitted draft.
            self.grip = None;
        }
        self.balance.switches(g);
        let had_selection = self.selected.is_some() && preview.is_none() && self.grip.is_none();
        self.stages(g, preview.as_ref());
        // A tall stage rack can occupy the inspector's space until selection.
        // The press that opened it must not also actuate a newly exposed key.
        if self.tools.tool != Tool::Place
            && let Some(i) = self.selected
            && (had_selection || self.handle.is_some())
        {
            let craft = preview.as_ref().map_or(&self.craft, |edit| &edit.craft);
            let view = preview.as_ref().map_or(self.view, |edit| edit.view);
            let report = preview.as_ref().map_or(&self.report, |edit| &edit.report);
            if let Some(part) = self.focus_part(craft, report, i) {
                self.inspector(g, part, view);
            }
        } else if had_selection {
            self.selection(g);
        }
        rails(g);
        self.controls(g);
        self.telemetry(g, preview.as_ref());
        self.tools.draw(g, &self.craft);
        let destination = self.toolbar(g);
        if let Some((part, y)) = hover
            && self.part_window.is_none()
        {
            info(
                g,
                part,
                y.max(Tools::bounds().bottom() + 6.),
                self.estimates.pressure_atm(),
            );
        }
        if let Some(grip) = &self.grip
            && grip.vehicle_grab.is_none()
            && g.over(bay)
            && preview.is_none()
            && g.f.scene[11] != BLOCKED as f32
        {
            let p = match grip.source {
                Source::New(p) => p,
                Source::Existing(i) => self.craft.part(i).unwrap(),
            };
            model::icon(g, p, g.mx + 30., g.my + 20., 48.);
        }
        (g.mx, g.my) = mouse;
        self.draw_part_window(g);
        destination
    }
}
// One EC stores 1 kJ, so EC/s is numerically equivalent to kW.
fn equipment_power(kw: f64) -> (f64, &'static str) {
    if kw < 1. {
        (kw * 1000., "W")
    } else {
        (kw, "kW")
    }
}

struct ThrustReading(f64);

impl std::fmt::Display for ThrustReading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let n = self.0;
        if n == 0. || n >= 1000. {
            write!(f, "{:.0} kN", n / 1000.)
        } else if n < 1. {
            write!(f, "{:.0} mN", n * 1000.)
        } else {
            write!(f, "{n:.1} N")
        }
    }
}

/// Names and descriptions can be wider than the fixed metadata line.
/// Preserve the full text and ordinary typography whenever it fits;
/// otherwise use its measured scaled width to fit the existing panel.
pub(crate) fn fitted_label(
    g: &mut Canvas,
    (x, y): (f32, f32),
    right: f32,
    size: f32,
    color: Color,
    font: u32,
    text: &str,
) {
    let available = (right - x).max(0.) * g.scale;
    let width = crate::platform::measure(text, size * g.scale, font);
    let size = if width > available {
        size * (available / width) * 0.9999
    } else {
        size
    };
    g.txt(x, y, size, color, font, text);
}

fn info(g: &mut Canvas, p: Part, y: f32, atm: f64) {
    let spec = p.spec();
    let adapter_top = match spec.profile {
        Profile::Adapter { top_width } if config::editable(p) => Some(top_width),
        _ => None,
    };
    let prop = spec.prop_installation();
    let driven_wheel = spec.hub_nm > 0. && spec.hub_speed > 0.;
    let gear = spec.undercarriage.filter(|_| !driven_wheel);
    let (probe_draw, probe_unit) = equipment_power(spec.drain);
    let (solar, solar_unit) = equipment_power(spec.solar);
    let (generator, generator_unit) = equipment_power(spec.generator);
    let (alternator, alternator_unit) = equipment_power(spec.alternator);
    let (wheel_draw, wheel_unit) = equipment_power(spec.wheel_drain);
    let ejection = spec.ejection_energy;
    let (ejection, ejection_unit) = if ejection >= 1e6 {
        (ejection * 1e-6, "MJ")
    } else if ejection >= 1e3 {
        (ejection * 1e-3, "kJ")
    } else {
        (ejection, "J")
    };
    let (torque, torque_unit) = if spec.torque >= 1000. {
        (spec.torque / 1000., "kN m")
    } else {
        (spec.torque, "N m")
    };
    let equipment = [
        (
            "Mount depth",
            if driven_wheel {
                f64::from(spec.mount_depth)
            } else {
                0.
            },
            "m",
        ),
        (
            "Radial reach",
            gear.map_or(0., |_| f64::from(spec.mount_depth)),
            "m",
        ),
        ("Drive torque", spec.hub_nm, "N m"),
        (
            "Rim speed",
            if driven_wheel {
                (spec.hub_speed * 100_000.).round() / 100.
            } else {
                0.
            },
            "mm/s",
        ),
        (
            "O/F by mass",
            if spec.thrust > 0. {
                spec.oxidizer_ratio.unwrap_or_default()
            } else {
                0.
            },
            "/ 1",
        ),
        ("Ejection", ejection, ejection_unit),
        ("Heat pulse", spec.beam_energy * 1e-6, "MJ"),
        ("Burst", spec.burst_energy * 1e-6, "MJ"),
        ("Canopy", spec.chute_area, "m2"),
        ("Full opening", spec.deploy_altitude, "m"),
        ("Min. pressure", spec.min_pressure, "atm"),
        ("Seats", spec.crew as f64, ""),
        ("Storage", spec.capacity, "EC"),
        ("Probe draw", probe_draw, probe_unit),
        ("Solar (1 AU)", solar, solar_unit),
        ("Generator", generator, generator_unit),
        ("Alternator", alternator, alternator_unit),
        ("Wheel", torque, torque_unit),
        ("Full draw", wheel_draw, wheel_unit),
    ];
    let duct = spec.intake_kg_s > 0.;
    let extra = equipment.iter().filter(|v| v.1 > 0.).count() + usize::from(duct);
    let high_speed = crate::air_power::high_speed(spec);
    let limits = spec.air_envelope();
    let extra = extra + if limits.is_some() { 2 } else { 0 };
    let stats = if high_speed && !duct || prop.is_some() {
        9
    } else if spec.thrust > 0. {
        6
    } else {
        3
    };
    let h = 75. + (stats + extra) as f32 * 27.;
    let height = h + if config::editable(p) { 28. } else { 0. };
    let y = y.min(g.h - FOOT - height - 6.);
    let name = config::title(p, astral_explorers::craft::Config::for_part(p));
    let measured = crate::platform::measure(name, 16., BOLD);
    let prop_kind_width = prop.map(|_| crate::platform::measure(&spec.kind, 12., MONO));
    let width = (measured.max(prop_kind_width.unwrap_or(0.)) + 28.)
        .max(if limits.is_some() { 288. } else { 0. })
        .min(g.w - LEFT - RIGHT - 16.)
        .max(244.);
    let r = rect(LEFT + 8., y, width, height);
    panel(g, r);
    let x = r.x + 14.;
    let size = 16. * ((r.w - 28.) / measured).min(1.);
    g.txt(x, y + 10., size, WHITE, BOLD, name);
    let kind = if p.retractable_wheel() {
        &spec.kind
    } else if duct && !high_speed {
        "Turbine intake"
    } else if let Some(gear) = gear {
        if gear.twin {
            "Twin-tyre landing gear"
        } else {
            "Single-tyre landing gear"
        }
    } else if spec.runway_wheel && !driven_wheel {
        "Passive runway wheel"
    } else if adapter_top.is_some() {
        "Auto-fits inline sockets"
    } else {
        &spec.kind
    };
    fitted_label(g, (x, y + 33.), r.right() - 14., 12., AMBER, MONO, kind);
    well(g, rect(r.x + 7., y + 56., r.w - 14., r.h - 63.));
    let mut line = |j: usize, name: &str, value: std::fmt::Arguments| {
        let yy = y + 68. + j as f32 * 27.;
        g.txt(x + 4., yy, 13., STEEL, BOLD, name);
        g.right(r.right() - 16., yy, 13., MINT, MONO, value);
    };
    if spec.dry < 10. {
        line(0, "Dry mass", format_args!("{} kg", spec.dry));
    } else {
        line(0, "Dry mass", format_args!("{:.0} kg", spec.dry));
    }
    if let Some(prop) = prop {
        line(1, "Prop diameter", format_args!("{:.4} m", prop.diameter_m));
        line(2, "Shaft power", format_args!("{:.0} kW", prop.shaft_kw));
    } else if high_speed {
        line(1, "Length", format_args!("{:.2} m", spec.height));
        line(2, "Width", format_args!("{:.2} m", spec.width));
    } else if p == Part::WrenCabin {
        line(1, "Length", format_args!("{:.2} m", spec.height));
        line(2, "Diameter", format_args!("{:.2} m", spec.width));
    } else if let Some(gear) = gear {
        line(1, "Outer diameter", format_args!("{} m", 2. * gear.radius));
        line(2, "Tread per tyre", format_args!("{} m", gear.tread));
    } else if spec.runway_wheel {
        line(1, "Outer diameter", format_args!("{} m", spec.height));
        line(2, "Tread width", format_args!("{} m", spec.width));
    } else if spec.wing_area > 0. {
        line(1, "Panel area", format_args!("{:.2} m^2", spec.wing_area));
        line(2, "Span", format_args!("{:.2} m", spec.mount_depth));
    } else if let Some(top) = adapter_top {
        line(1, "Top diameter", format_args!("{top} m"));
        line(2, "Bottom diameter", format_args!("{} m", spec.width));
    } else if p.separator() || p.rail() {
        line(1, "Axial height", format_args!("{} m", spec.height));
        line(
            2,
            if p.rail() { "Width" } else { "Diameter" },
            format_args!("{} m", spec.width),
        );
    } else {
        if spec.ion_kw > 0. {
            line(1, "Xenon", format_args!("{} kg", spec.fuel));
        } else {
            line(1, "Fuel", format_args!("{:.0} kg", spec.fuel));
        }
        line(2, "Diameter", format_args!("{:.2} m", spec.width));
    }
    if let Some(prop) = prop {
        line(
            3,
            "Static thrust (sea)",
            format_args!("{:.1} kN", spec.thrust_at_pressure(1.) / 1000.),
        );
        line(
            4,
            "Isp (1 atm)",
            format_args!("{:.0} s", spec.isp_at_pressure(1.)),
        );
        line(
            5,
            "Full fuel flow",
            format_args!("{:.3} kg/s", spec.thrust / (spec.isp * G0)),
        );
        line(
            6,
            if prop.tractor {
                "Nose tractor"
            } else {
                "Aft pusher"
            },
            format_args!("{:.2} m mount", prop.mount),
        );
        line(
            7,
            "Governor",
            format_args!("{} blades / {:.0} rpm", prop.blades, prop.rpm),
        );
        line(8, "Requires", format_args!("Air + liquid fuel"));
    } else if high_speed && !duct {
        line(
            3,
            "Design thrust",
            format_args!("{} kN", spec.thrust / 1000.),
        );
        line(4, "Isp (design)", format_args!("{:.0} s", spec.isp));
        line(5, "Air demand", format_args!("{} kg/s", spec.air_draw_kg_s));
        line(
            6,
            "Intake type",
            format_args!("{}", spec.air_class().unwrap().label()),
        );
        line(7, "Fuel", format_args!("Liquid fuel"));
        line(
            8,
            "Start",
            format_args!("Boost above M{}", limits.unwrap().min_mach),
        );
    } else if spec.thrust > 0. {
        let thrust_atm = if spec.ion_kw > 0. {
            0.
        } else if spec.airbreathing {
            1.
        } else {
            atm
        };
        let label = if thrust_atm == 0. {
            "Thrust (vac)"
        } else {
            "Thrust (1 atm)"
        };
        let thrust = spec.thrust_at_pressure(thrust_atm);
        if spec.ion_kw > 0. {
            line(3, label, format_args!("{}", ThrustReading(thrust)));
        } else if thrust >= 1000. {
            line(3, label, format_args!("{:.0} kN", thrust / 1000.));
        } else if thrust > 0. && thrust < 0.05 {
            line(3, label, format_args!("<0.1 N"));
        } else {
            line(3, label, format_args!("{thrust:.1} N"));
        }
        if spec.ion_kw > 0. {
            line(4, "Isp (vacuum)", format_args!("{:.0} s", spec.isp));
            line(5, "Power input", format_args!("{} kW", spec.ion_kw));
        } else {
            line(
                4,
                "Isp (1 atm)",
                format_args!("{:.0} s", spec.isp_at_pressure(1.)),
            );
            if spec.air_draw_kg_s > 0. {
                line(5, "Air demand", format_args!("{} kg/s", spec.air_draw_kg_s));
            } else if spec.airbreathing {
                line(5, "Intake", format_args!("Integral"));
            } else {
                line(5, "Isp (vacuum)", format_args!("{:.0} s", spec.isp));
            }
        }
    }
    if duct {
        line(
            stats,
            "Duct capacity",
            format_args!("{} kg/s", spec.intake_kg_s),
        );
    }
    let mut next = stats + usize::from(duct);
    if let Some(e) = limits {
        line(
            next,
            "Mach range",
            format_args!("{} - {}", e.min_mach, e.max_mach),
        );
        line(
            next + 1,
            "Pressure",
            format_args!("{} - {} atm", e.min_atm, e.max_atm),
        );
        next += 2;
    }
    for (i, (name, amount, unit)) in equipment.into_iter().filter(|v| v.1 > 0.).enumerate() {
        let value = format!("{amount:.3}");
        let value = value.trim_end_matches('0').trim_end_matches('.');
        line(i + next, name, format_args!("{value} {unit}"));
    }
    if config::editable(p) {
        g.center(
            r.cx(),
            r.bottom() - 32.,
            12.,
            AMBER,
            BOLD,
            match p.spec().profile {
                _ if g.pointer.touch() => "Tap a placed part to configure",
                Profile::Booster if p.spec().booster_titles.is_none() => {
                    "Right-click a part to configure"
                }
                Profile::Booster if p.spec().solid => "Right-click to switch to liquid",
                Profile::Booster => "Right-click to switch to solid",
                Profile::Jet => "Rotate to aim the exhaust",
                Profile::Engine { .. } if craft::EngineDesign::supports(p) => {
                    "Right-click to design engine"
                }
                Profile::Module { .. } if spec.wing_area > 0. => "Right-click to design airfoil",
                Profile::Module { .. } if p == Part::Turret => "Aim with Swivel and Pitch, B fires",
                Profile::Module { .. } if p == Part::Cannon => {
                    "Aim forward, B fires once per mount"
                }
                Profile::Module { .. } if spec.burst_energy > 0. => "Stage for a 1 second delay",
                Profile::Rail if spec.ejection_energy > 0. => "Aim the red face outwards",
                Profile::Separator if p == Part::StackSeparator => "Right-click to size and charge",
                Profile::Separator | Profile::Rail => "Right-click to set crossfeed",
                _ => "Right-click a part to configure",
            },
        );
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileAction {
    New,
    Load,
    Save,
    SaveAs,
}

fn toolbar_icon(g: &mut Canvas, action: FileAction, x: f32, y: f32, c: Color) {
    let mut line = |a, b, d, e| g.line((x + a, y + b), (x + d, y + e), 1.7, c);
    match action {
        FileAction::New => {
            line(-7., -8., 3., -8.);
            line(3., -8., 7., -4.);
            line(7., -4., 7., 8.);
            line(7., 8., -7., 8.);
            line(-7., 8., -7., -8.);
            line(0., -3., 0., 4.);
            line(-4., 0.5, 4., 0.5);
        }
        FileAction::Save | FileAction::SaveAs => {
            line(-8., -8., 5., -8.);
            line(5., -8., 8., -5.);
            line(8., -5., 8., 8.);
            line(8., 8., -8., 8.);
            line(-8., 8., -8., -8.);
            g.fill(rect(x - 4., y - 7., 7., 5.), c);
            g.fill(rect(x - 5., y + 2., 10., 6.), c);
            if action == FileAction::SaveAs {
                g.circle(x + 8., y + 6., 6., BLACK);
                g.line((x + 4., y + 6.), (x + 12., y + 6.), 1.8, MINT);
                g.line((x + 8., y + 2.), (x + 8., y + 10.), 1.8, MINT);
            }
        }
        FileAction::Load => {
            line(-8., -8., -2., -8.);
            line(-2., -8., 0., -5.);
            line(0., -5., 7., -5.);
            line(7., -5., 7., -1.);
            line(-8., -8., -8., 7.);
            g.quad(
                [
                    (x - 5., y - 2.),
                    (x + 10., y - 2.),
                    (x + 7., y + 7.),
                    (x - 8., y + 7.),
                ],
                [c; 4],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{self, Frame, Input, test_input};
    use astral_explorers::craft::stock::{Booster, Core, Engine, Radial, Split, Tank};

    pub(super) fn direct_mount_rocket() -> Craft {
        // Two boosters on the T-145 wall, ready to retrofit with rails.
        Craft::decode("KSP7 0 AaBaCaDaEaIaFaHa 6,90,115,2,0,0,Ga").unwrap()
    }

    fn draw(e: &mut Editor, input: Input) -> Frame {
        let mut frame = Frame::default();
        e.draw(&mut Canvas::new(&mut frame, &input), 0.);
        frame
    }
    fn keypress(e: &mut Editor, key: u8, ctrl: bool) {
        let mut input = test_input();
        input.hits[key as usize] = 1;
        input.keys[platform::CONTROL] = u8::from(ctrl);
        draw(e, input);
    }
    fn camera(e: &Editor) -> spatial::Camera {
        let i = test_input();
        e.view
            .camera(rect(0., TOP, i.width, i.height - TOP - FOOT), &e.orbit)
    }
    fn core_wall(e: &Editor, degrees: f32, offset: f32) -> (f32, f32) {
        let (s, c) = degrees.to_radians().sin_cos();
        let radius = Core.spec().width * 0.5;
        let depth = Core.spec().height * 0.5 + offset;
        camera(e).project(radius * s, depth, radius * c)
    }
    #[test]
    fn bay_opens_and_resets_facing_north() {
        let mut e = Editor::default();
        let aligned = |e: &Editor| {
            let cam = camera(e);
            let (center, _) = cam.socket(10.);
            let (east, y) = cam.project(3., 10., 0.);
            let (west, other_y) = cam.project(-3., 10., 0.);
            assert!(east > center && west < center);
            assert_eq!(y, other_y);
            assert_eq!(cam.project(0., 10., -3.).0, center);
            assert_eq!(cam.project(0., 10., 3.).0, center);
        };
        aligned(&e);
        e.orbit.yaw = 1.2;
        keypress(&mut e, b'C', false);
        aligned(&e);
    }
    #[test]
    fn mirror_switch_and_dial_do_not_change_the_design_or_undos() {
        let mut e = Editor::default();
        let before = e.craft.encode();
        keypress(&mut e, b'X', false);
        keypress(&mut e, 9, false);
        assert!(e.tools.mirror);
        keypress(&mut e, b'X', false);
        keypress(&mut e, 9, false);
        assert!(!e.tools.mirror);
        let frame = draw(&mut e, test_input());
        assert!(frame.texts.iter().any(|t| t.text == "3x"));
        assert_eq!(before, e.craft.encode());
        assert!(e.undo.is_empty());
    }
    #[test]
    fn hangar_projection_pointer_mirror_and_undo_share_the_display_frame() {
        let mut e = Editor::plane_bench();
        start_with(&mut e, Core);
        let c = camera(&e);
        assert!(c.socket(0.).0 < c.socket(5.).0, "nose to the left");
        assert!(
            c.project(0., 3., 1.).1 < c.project(0., 3., 0.).1,
            "dorsal up"
        );
        let at = core_wall(&e, -60., 0.63);
        let before = e.craft.clone();
        let count = e.undo.len();
        grab(&mut e, Radial);
        let preview = place(&mut e, at, false, false);
        assert_eq!(preview.scene[11], 1.);
        assert_eq!(e.undo.len(), count);
        place(&mut e, at, false, true);
        assert_eq!(e.craft.degrees(1), 300);
        assert!(e.craft.mirror_group(1));
        let parts = e.report.instances();
        assert!((parts[1].x + parts[2].x).abs() < 1e-5 && parts[1].z == parts[2].z);
        assert_eq!(e.undo.len(), count + 1);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, before);
        e.orbit.yaw = 0.9;
        keypress(&mut e, b'C', false);
        assert!(camera(&e).socket(0.).0 < camera(&e).socket(5.).0);
    }
    #[test]
    fn survey_prefab_wings_have_equal_dorsal_incidence_and_a_paired_main_gear() {
        use astral_explorers::craft::stock::{CaravanGear, SkyhawkWing};
        let e = Editor::plane_bench();
        let v = e.report.instances();
        let wings: Vec<_> = v
            .iter()
            .filter(|v| v.wing.is_some_and(|w| w.preset == SkyhawkWing))
            .collect();
        assert_eq!(wings.len(), 2);
        assert_eq!(wings[0].index, wings[1].index);
        for w in wings {
            let chord = w.direction([0., 1., 0.]);
            let (s, c) = 4f32.to_radians().sin_cos();
            assert!(
                chord[0].abs() < 1e-6 && (chord[1] - c).abs() < 1e-6 && (chord[2] - s).abs() < 1e-6
            );
        }
        let wheels: Vec<_> = v.iter().filter(|v| v.part == CaravanGear).collect();
        assert_eq!(wheels.len(), 3);
        assert_ne!(wheels[0].index, wheels[1].index);
        assert_eq!(wheels[1].index, wheels[2].index);
        assert!((wheels[1].center()[0] + wheels[2].center()[0]).abs() < 1e-5);
        assert_eq!(Craft::decode(&e.craft.encode()).unwrap(), e.craft);
    }

    #[test]
    fn separate_panels_snap_from_either_wren_wing() {
        use astral_explorers::craft::{Wing, WingControl};
        use astral_explorers::flight::PanelClearance;
        let stock = Craft::decode(include_str!("../examples/wren-trainer.craft")).unwrap();
        let mut cfg = stock.config(4).unwrap();
        cfg.wing.as_mut().unwrap().control = WingControl::Fixed;
        let fixed = stock.reconfigured(4, cfg).unwrap();
        let saved = include_str!("../benchmarks/spaceplane/panels/wren-panels.craft");
        for slot in [4, 5] {
            let mut e = Editor::with_design(fixed.clone(), "Wren", true);
            e.orbit.yaw = 0.;
            e.orbit.elevation = 1.42;
            let wing = e.report.instances()[slot];
            // Aim through the aft skin 73% of the way outboard.
            let [x, y, z] = wing.point([0., -1.4, 0.23 * wing.wing.unwrap().span() as f32]);
            let at = camera(&e).project(x, -y, z);
            click_stock_tile(&mut e, Part::Aileron, &mut Frame::default());
            place(&mut e, at, false, true);
            let panel = e.selected.unwrap();
            assert_eq!(e.craft.copies(panel), 2);
            assert!(e.craft.mirror_group(panel));
            assert_eq!(
                e.craft.config(panel).unwrap().wing,
                Wing::for_preset(Part::Aileron)
            );
            assert_eq!(
                PanelClearance::check(e.report.instances(), panel),
                Some(PanelClearance::default())
            );
            assert_eq!(e.craft.encode().trim(), saved.trim());
            assert_eq!(Craft::decode(saved).unwrap(), e.craft);
            keypress(&mut e, b'Z', false);
            assert_eq!(e.craft, fixed);
            keypress(&mut e, b'Y', false);
            assert_eq!(e.craft.encode().trim(), saved.trim());
        }
    }

    // The placement fixtures include bench-only geometry. Click that
    // fixture in an isolated list, then use the live bay for placement.
    fn click_tile(e: &mut Editor, part: Part) {
        let mut frame = Frame::default();
        let b = catalogue::tile(test_input().height, 0);
        let press = Input {
            pressed: true,
            released: true,
            mx: b.cx(),
            my: b.cy(),
            ..test_input()
        };
        e.catalogue(&mut Canvas::new(&mut frame, &press), &[part], 0.);
    }

    fn grab(e: &mut Editor, part: Part) {
        click_tile(e, part);
        assert_eq!(e.grip.as_ref().map(|g| g.source), Some(Source::New(part)));
    }

    pub(super) fn preview_frame(e: &mut Editor, f: &mut Frame, input: &Input, time: f32) {
        f.vertices.clear();
        f.texts.clear();
        f.thumbnails.begin();
        assert!(e.draw(&mut Canvas::new(f, input), time).is_none());
        f.thumbnails.finish();
    }

    fn click_stock_tile(e: &mut Editor, part: Part, frame: &mut Frame) {
        let index = craft::parts().iter().position(|&p| p == part).unwrap();
        let tile = e.catalogue_scroll.reveal(test_input().height, index);
        let input = Input {
            pressed: true,
            released: true,
            mx: tile.cx(),
            my: tile.cy(),
            ..test_input()
        };
        preview_frame(e, frame, &input, 0.);
        assert!(matches!(e.grip.as_ref().unwrap().source,Source::New(p) if p==part));
    }

    fn place(e: &mut Editor, (mx, my): (f32, f32), ctrl: bool, click: bool) -> Frame {
        let mut input = Input {
            mx,
            my,
            pressed: click,
            released: click,
            press_control: ctrl,
            ..test_input()
        };
        // Control may change again between the placement click and render.
        input.keys[platform::CONTROL] = u8::from(ctrl != click);
        draw(e, input)
    }

    fn start_with(e: &mut Editor, part: Part) {
        e.replace(Craft::empty());
        click_tile(e, part);
        assert!(e.grip.is_none());
        assert_eq!(e.craft.part(0), Some(part));
    }

    #[test]
    fn strut_tool_picks_both_boosters_across_a_camera_move_and_undo() {
        let mut e = Editor::default();
        let before = e.craft.clone();
        let instances = e.report.instances();
        let booster = instances.iter().rposition(|v| v.part == Booster).unwrap();
        let core = instances.iter().position(|v| v.part == Core).unwrap();
        let target = |e: &Editor, slot: usize| {
            let [x, y, z] = e.report.instances()[slot].center();
            camera(e).project(x, -y, z)
        };
        let button = Tools::strut_button();
        let frame = place(&mut e, (button.cx(), button.cy()), false, true);
        assert!(
            frame
                .texts
                .iter()
                .any(|t| t.text.contains("200 kN compression"))
        );
        let at = target(&e, booster);
        place(&mut e, at, false, true);
        let invalid = place(&mut e, at, false, true);
        assert!(
            invalid
                .texts
                .iter()
                .any(|t| t.text.contains("different parts"))
        );
        keypress(&mut e, 27, false);
        assert!(e.struts.is_some() && e.undo.is_empty());
        place(&mut e, at, false, true);
        e.orbit.yaw += 0.12;
        let end = target(&e, core);
        place(&mut e, end, false, false);
        assert_eq!(e.craft, before);
        place(&mut e, end, false, true);
        assert_eq!(e.undo.len(), 1);
        let installed = e.craft.clone();
        assert_eq!(installed.struts().len(), 2);
        let strut = installed.struts()[1];
        assert_eq!(strut.slots, [core, booster]);
        let [a, b] = strut.points(e.report.instances());
        let mid = (a + b) * 0.5;
        let remove = camera(&e).project(mid.x as f32, -mid.y as f32, mid.z as f32);
        place(&mut e, remove, false, true);
        assert_eq!(e.craft, before);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, installed);
        keypress(&mut e, b'Y', false);
        assert_eq!(e.craft, before);
        keypress(&mut e, b'L', false);
        assert!(e.struts.is_none());
    }

    #[test]
    fn hangar_strut_uses_the_same_design_space_as_the_mesh() {
        let mut craft = Craft::empty();
        craft.insert(Tank, 0).unwrap();
        craft.insert(Tank, 1).unwrap();
        let mut e = Editor::with_design(craft, "Pair", true);
        keypress(&mut e, b'L', false);
        let camera = camera(&e);
        let picks = [0.5, 1.5].map(|t| camera.socket(t * Tank.spec().height));
        for at in picks {
            place(&mut e, at, false, true);
        }
        let strut = e.craft.struts()[0];
        for (p, (x, y)) in strut.points(e.report.instances()).into_iter().zip(picks) {
            let (u, v) = camera.project(p.x as f32, -p.y as f32, p.z as f32);
            assert!((u - x).hypot(v - y) < 0.1);
        }
        keypress(&mut e, 27, false);
        assert!(e.struts.is_none());
        keypress(&mut e, b'Z', false);
        assert!(e.craft.struts().is_empty());
    }

    fn drag(e: &mut Editor, (mx, my): (f32, f32), ctrl: bool, release: bool) -> Frame {
        let mut i = Input {
            mx,
            my,
            down: !release,
            released: release,

            ..test_input()
        };
        i.keys[platform::CONTROL] = u8::from(ctrl);
        draw(e, i)
    }

    #[test]
    fn tile_keys_neither_place_parts_nor_appear_in_the_picker() {
        let mut e = Editor::default();
        e.replace(Craft::empty());
        let history = e.undo.len();
        for (j, &key) in b"1234567890-=".iter().enumerate() {
            let mut input = test_input();
            let tile = catalogue::tile(input.height, j);
            input.hits[key as usize] = 1;
            let frame = draw(&mut e, input);
            assert!(
                !frame
                    .texts
                    .iter()
                    .any(|t| tile.has(t.x, t.y) && t.text.as_bytes() == [key])
            );
            assert!(e.craft.is_empty() && e.grip.is_none());
            assert_eq!(e.undo.len(), history);
        }
    }

    #[test]
    fn civilian_catalogue_description_fits_at_both_ui_scales() {
        use crate::ui_scale::UiScale;
        let input = test_input();
        for scale in [UiScale::MIN, UiScale::MAX] {
            for p in [Part::Cabin, Part::Probe, Part::Battery] {
                let mut frame = Frame::default();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                info(&mut g, p, TOP, 0.);
                let label = &g.f.texts[1];
                assert_eq!(label.text, p.spec().kind.as_ref());
                let right = g.f.vertices.iter().map(|v| v.x).fold(0., f32::max) - 14. * g.scale;
                assert!(label.x + platform::measure(&label.text, label.size, label.font) <= right);
                assert_eq!(label.size, 12. * g.scale);
            }
        }
    }

    #[test]
    fn adjustable_adapter_tooltip_shows_inline_fit_and_preset_diameters() {
        use crate::ui_scale::UiScale;

        let input = test_input();
        for scale in [UiScale::MIN, UiScale::MAX] {
            for (part, top, bottom) in [
                (Part::from_code(695).unwrap(), "5 m", "8.4 m"),
                (Part::SIITaper, "6.61416 m", "10.0584 m"),
            ] {
                let mut frame = Frame::default();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                info(&mut g, part, TOP, 0.);
                let text_right =
                    |t: &platform::Text| t.x + platform::measure(&t.text, t.size, t.font);
                let description = &g.f.texts[1];
                let panel_right = g.f.vertices.iter().map(|v| v.x).fold(0., f32::max);
                assert_eq!(description.text, "Auto-fits inline sockets");
                assert!(text_right(description) <= panel_right - 14. * g.scale);
                for (name, value) in [("Top diameter", top), ("Bottom diameter", bottom)] {
                    let row =
                        g.f.texts
                            .windows(2)
                            .find(|row| row[0].text == name)
                            .unwrap();
                    assert_eq!(row[1].text, value);
                    assert!(text_right(&row[0]) < row[1].x);
                    assert!(text_right(&row[1]) <= panel_right - 15. * g.scale);
                }
            }
        }
    }

    #[test]
    fn catalogue_tooltips_show_the_full_title_within_the_panel() {
        let input = test_input();
        for &p in craft::parts() {
            let mut frame = Frame::default();
            info(&mut Canvas::new(&mut frame, &input), p, TOP, 0.);
            let config = astral_explorers::craft::Config::for_part(p);
            let name = &frame.texts[0];
            assert_eq!(name.text, config::title(p, config));
            let right = frame.vertices.iter().map(|v| v.x).fold(0., f32::max);
            assert!(name.x + platform::measure(&name.text, name.size, BOLD) <= right);
            assert!(right <= input.width - RIGHT);
            let short = config::fitted_title(p, config, 191., 15., BOLD);
            assert!(platform::measure(short, 15., BOLD) <= 191.);
        }
    }

    #[test]
    fn surveyed_stock_motor_ratios_fit_picker_at_both_ui_scales() {
        use crate::ui_scale::UiScale;

        let input = test_input();
        for (part, expected) in [
            (Part::F1, Some("2.27 / 1")),
            (Part::J2Engine, Some("5.5 / 1")),
            (Part::R4D, Some("1.6 / 1")),
            (Part::SIC, None),
            (Part::GR1, None),
            (Part::PSOM, None),
            (Part::HF120, None),
            (Part::NSTAR, None),
        ] {
            for atm in [0., 1.] {
                for scale in [UiScale::MIN, UiScale::MAX] {
                    let mut frame = Frame::default();
                    info(
                        &mut Canvas::scaled(&mut frame, &input, scale),
                        part,
                        TOP,
                        atm,
                    );
                    let row = frame
                        .texts
                        .windows(2)
                        .find(|row| row[0].text == "O/F by mass");
                    assert_eq!(row.map(|row| row[1].text.as_str()), expected, "{part:?}");
                    if let Some(row) = row {
                        let text_right =
                            |t: &platform::Text| t.x + platform::measure(&t.text, t.size, t.font);
                        let panel_right = frame.vertices.iter().map(|v| v.x).fold(0., f32::max);
                        assert!(text_right(&row[0]) < row[1].x);
                        assert!(text_right(&row[1]) <= panel_right);
                        assert!(row[1].y + row[1].size < input.height - FOOT * scale.factor());
                    }
                }
            }
        }
    }

    #[test]
    fn small_parts_and_decouplers_use_readable_picker_units() {
        use crate::ui_scale::UiScale;

        let fixtures: [(_, &[_]); 4] = [
            (Part::GR1, &[("Dry mass", "0.3 kg")]),
            (
                Part::from_code(696).unwrap(),
                &[
                    ("Dry mass", "2.6263 kg"),
                    ("Axial height", "0.0563372 m"),
                    ("Diameter", "0.432308 m"),
                    ("Ejection", "6.1 J"),
                ],
            ),
            (
                Part::SpringRail,
                &[
                    ("Axial height", "1.6 m"),
                    ("Width", "0.58 m"),
                    ("Ejection", "2 kJ"),
                ],
            ),
            (
                Part::from_code(b'K' as u16).unwrap(),
                &[("Ejection", "2 MJ")],
            ),
        ];
        let input = test_input();
        for (part, ratings) in fixtures {
            for scale in [UiScale::MIN, UiScale::MAX] {
                let mut frame = Frame::default();
                info(
                    &mut Canvas::scaled(&mut frame, &input, scale),
                    part,
                    TOP,
                    0.,
                );
                let right = frame.vertices.iter().map(|v| v.x).fold(0., f32::max);
                for &(label, value) in ratings {
                    let row = frame
                        .texts
                        .windows(2)
                        .find(|row| row[0].text == label)
                        .unwrap();
                    let text_right =
                        |t: &platform::Text| t.x + platform::measure(&t.text, t.size, t.font);
                    assert_eq!(row[1].text, value);
                    assert_eq!(row[0].y, row[1].y);
                    assert!(text_right(&row[0]) < row[1].x);
                    assert!(text_right(&row[1]) < right);
                    assert!(row[1].y + row[1].size < input.height - FOOT * scale.factor());
                }
                if part.separator() || part.rail() {
                    assert!(!frame.texts.iter().any(|t| t.text == "Fuel"));
                }
            }
        }
    }

    #[test]
    fn equipment_tooltips_preserve_small_power_and_torque_ratings() {
        for (code, label, value) in [
            (750, "Probe draw", "12 W"),
            (750, "Solar (1 AU)", "35 W"),
            (621, "Solar (1 AU)", "37.15 W"),
            (757, "Wheel", "0.7 N m"),
            (757, "Full draw", "1.1 kW"),
        ] {
            let part = Part::from_code(code).unwrap();
            let mut frame = Frame::default();
            info(&mut Canvas::new(&mut frame, &test_input()), part, TOP, 1.);
            let row = frame
                .texts
                .windows(2)
                .find(|row| row[0].text == label)
                .unwrap();
            assert_eq!(row[1].text, value);
            let right = row[0].x + platform::measure(&row[0].text, row[0].size, row[0].font);
            assert!(right < row[1].x);
        }
        assert_eq!(equipment_power(2.5), (2.5, "kW"));
    }

    #[test]
    fn nstar_tooltip_and_stage_show_vacuum_millinewtons() {
        for pressure in [0., 1.] {
            let mut frame = Frame::default();
            info(
                &mut Canvas::new(&mut frame, &test_input()),
                Part::NSTAR,
                TOP,
                pressure,
            );
            let row = |name: &str| {
                frame.texts.windows(2).find(|r| r[0].text == name).unwrap()[1]
                    .text
                    .as_str()
            };
            assert_eq!(row("Xenon"), "81.5 kg");
            assert_eq!(row("Thrust (vac)"), "92 mN");
            assert_eq!(row("Isp (vacuum)"), "3100 s");
            assert_eq!(row("Power input"), "2.5 kW");
            assert!(
                !frame
                    .texts
                    .iter()
                    .any(|t| t.text == "Fuel" || t.text == "Isp (1 atm)")
            );
        }
        let craft = Craft::decode("KSP7 1 ~02FDa;0,0,0,0,0,0,0,0").unwrap();
        let mut editor = Editor::with_design(craft, "Ion stage", false);
        let frame = draw(&mut editor, test_input());
        assert!(frame.texts.iter().any(|t| t.text == "92 mN"));
        assert_eq!(ThrustReading(1.1).to_string(), "1.1 N");
        assert_eq!(ThrustReading(1200.).to_string(), "1 kN");
    }

    #[test]
    fn wren_hover_separates_the_nose_mount_from_the_disk() {
        use crate::ui_scale::UiScale;
        for (part, disk, power, governor, flow) in [
            (
                Part::WrenProp,
                "1.9000 m",
                "140 kW",
                "2 blades / 2400 rpm",
                "0.011 kg/s",
            ),
            (
                Part::WrenProp180,
                "2.0000 m",
                "180 kW",
                "3 blades / 2400 rpm",
                "0.014 kg/s",
            ),
        ] {
            for scale in [UiScale::MIN, UiScale::MAX] {
                let mut frame = Frame::default();
                let input = test_input();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                info(&mut g, part, input.height, 0.);
                let texts = &g.f.texts[..g.text_count];
                for (label, value) in [
                    ("Prop diameter", disk),
                    ("Shaft power", power),
                    ("Full fuel flow", flow),
                    ("Nose tractor", "1.30 m mount"),
                    ("Governor", governor),
                    ("Requires", "Air + liquid fuel"),
                ] {
                    let row = texts.windows(2).find(|r| r[0].text == label).unwrap();
                    assert_eq!(row[1].text, value);
                    let right = |t: &crate::platform::Text| {
                        t.x + platform::measure(&t.text, t.size, t.font)
                    };
                    assert!(right(&row[0]) < row[1].x);
                    assert!(right(&row[1]) < input.width - RIGHT * g.scale);
                    assert!(row[1].y + row[1].size < input.height - FOOT * g.scale);
                }
            }
        }
    }

    #[test]
    fn caravan_hover_shows_shaft_power_prop_size_and_static_thrust() {
        use crate::ui_scale::UiScale;
        let spec = Part::CaravanTurboprop.spec();
        let fuel_flow = format!("{:.3} kg/s", spec.thrust / (spec.isp * G0));
        for horizontal in [false, true] {
            let mut editor = Editor::with_design(Craft::empty(), "Caravan tooltip", horizontal);
            editor.filter_parts("Caravan prop").unwrap();
            for scale in [UiScale::MIN, UiScale::MAX] {
                let mut frame = Frame::default();
                let mut input = test_input();
                let factor = scale.factor();
                let tile = catalogue::tile(input.height / factor, 0);
                (input.mx, input.my) = (tile.cx() * factor, tile.cy() * factor);
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                editor.draw(&mut g, 0.);
                let texts = &g.f.texts[..g.text_count];
                let right =
                    |t: &crate::platform::Text| t.x + platform::measure(&t.text, t.size, t.font);
                for (label, value) in [
                    ("Dry mass", "300 kg"),
                    ("Prop diameter", "2.5908 m"),
                    ("Shaft power", "647 kW"),
                    ("Static thrust (sea)", "13.3 kN"),
                    ("Full fuel flow", fuel_flow.as_str()),
                    ("Aft pusher", "0.90 m mount"),
                    ("Governor", "4 blades / 1900 rpm"),
                ] {
                    let row = texts.windows(2).find(|r| r[0].text == label).unwrap();
                    assert_eq!(row[1].text, value);
                    assert!(right(&row[0]) < row[1].x);
                    assert!(row[1].y + row[1].size < input.height - FOOT * factor);
                }
                let kind = texts.iter().find(|t| t.text == *spec.kind).unwrap();
                let edge = texts.iter().find(|t| t.text == "647 kW").unwrap();
                assert!(right(kind) <= right(edge) + 2. * factor + 0.01);
                assert!(!texts.iter().any(|t| t.text.starts_with("Thrust (")));
            }
        }
    }

    #[test]
    fn tooltip_isp_ratings_match_the_motor_pressure_curves() {
        for &part in craft::parts() {
            let mut frame = Frame::default();
            info(&mut Canvas::new(&mut frame, &test_input()), part, TOP, 1.);
            let spec = part.spec();
            let rows: Vec<_> = frame
                .texts
                .windows(2)
                .filter(|w| w[0].text.starts_with("Isp"))
                .collect();
            if spec.thrust == 0. {
                assert!(rows.is_empty());
                continue;
            }
            if spec.ion_kw > 0. {
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0][0].text, "Isp (vacuum)");
                assert_eq!(rows[0][1].text, format!("{:.0} s", spec.isp));
                continue;
            }
            if crate::air_power::high_speed(spec) {
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0][0].text, "Isp (design)");
                assert_eq!(rows[0][1].text, format!("{:.0} s", spec.isp));
                continue;
            }
            assert_eq!(rows.len(), if spec.airbreathing { 1 } else { 2 });
            assert_eq!(rows[0][0].text, "Isp (1 atm)");
            assert_eq!(
                rows[0][1].text,
                format!("{:.0} s", spec.isp_at_pressure(1.))
            );
            if !spec.airbreathing {
                assert_eq!(rows[1][0].text, "Isp (vacuum)");
                assert_eq!(rows[1][1].text, format!("{:.0} s", spec.isp));
                assert!(rows[1][0].y > rows[0][0].y);
            }
        }
    }

    #[test]
    fn air_hardware_catalogue_shows_design_values_and_attached_air_totals() {
        use crate::{air_power::tests::design, ui_scale::UiScale};
        for (engine, inlet, wrong) in [
            (Part::DartRamjet, Part::ConeInlet, Part::RampInlet),
            (Part::LanceRamjet, Part::SpikeInlet, Part::WedgeInlet),
            (Part::ArrowScramjet, Part::RampInlet, Part::ConeInlet),
            (Part::MeteorScramjet, Part::WedgeInlet, Part::SpikeInlet),
        ] {
            for scale in [UiScale::MIN, UiScale::MAX] {
                let input = test_input();
                for part in [engine, inlet] {
                    let mut frame = Frame::default();
                    let mut g = Canvas::scaled(&mut frame, &input, scale);
                    let spec = part.spec();
                    let e = spec.air_envelope().unwrap();
                    info(&mut g, part, input.height, 0.);
                    let texts = &g.f.texts[..g.text_count];
                    let row = |label: &str| {
                        let pair = texts.windows(2).find(|p| p[0].text == label).unwrap();
                        let t = &pair[0];
                        assert!(t.x + platform::measure(&t.text, t.size, t.font) < pair[1].x);
                        assert!(t.y + t.size < input.height - FOOT * g.scale);
                        pair[1].text.clone()
                    };
                    assert_eq!(
                        row("Mach range"),
                        format!("{} - {}", e.min_mach, e.max_mach)
                    );
                    assert_eq!(
                        row("Pressure"),
                        format!("{} - {} atm", e.min_atm, e.max_atm)
                    );
                    if part == engine {
                        assert_eq!(row("Start"), format!("Boost above M{}", e.min_mach));
                        assert_eq!(row("Design thrust"), format!("{} kN", spec.thrust / 1000.));
                        assert_eq!(row("Intake type"), spec.air_class().unwrap().label());
                    } else {
                        assert_eq!(row("Duct capacity"), format!("{} kg/s", spec.intake_kg_s));
                    }
                }
                for air in [inlet, wrong] {
                    let mut editor = Editor::with_design(design(engine, Some(air)), "Fit", true);
                    editor.capture_config(2).unwrap();
                    let mut frame = Frame::default();
                    let mut g = Canvas::scaled(&mut frame, &input, scale);
                    editor.draw_part_window(&mut g);
                    let texts = &g.f.texts[..g.text_count];
                    let supply = if air == inlet {
                        2. * inlet.spec().intake_kg_s
                    } else {
                        0.
                    };
                    assert!(texts.iter().any(|t| t.text
                        == format!("{supply:.0} / {:.0} kg/s", engine.spec().air_draw_kg_s)));
                    assert_eq!(
                        texts.iter().any(|t| t.text.contains("Add matching")),
                        air == wrong
                    );
                }
            }
        }
    }

    #[test]
    fn bay_and_hangar_hover_distinguish_driven_and_passive_wheels() {
        use crate::ui_scale::UiScale;

        let fixtures: [(_, _, &[_]); 5] = [
            (
                "Sojourner wheel",
                "Electric rover wheel with brake",
                &[
                    ("Outer diameter", "0.13 m"),
                    ("Tread width", "0.065 m"),
                    ("Mount depth", "0.23 m"),
                    ("Drive torque", "0.35 N m"),
                    ("Rim speed", "10 mm/s"),
                ],
            ),
            (
                "Perseverance wheel",
                "Electric rover wheel with brake",
                &[
                    ("Outer diameter", "0.525 m"),
                    ("Tread width", "0.3356 m"),
                    ("Mount depth", "0.875 m"),
                    ("Drive torque", "130 N m"),
                    ("Rim speed", "42.22 mm/s"),
                ],
            ),
            (
                "Caravan gear",
                "Single-tyre landing gear",
                &[
                    ("Outer diameter", "0.59 m"),
                    ("Tread per tyre", "0.216 m"),
                    ("Radial reach", "1.15 m"),
                ],
            ),
            (
                "Swift gear",
                "Retracts into fuselage / G",
                &[
                    ("Outer diameter", "0.53 m"),
                    ("Tread per tyre", "0.18 m"),
                    ("Radial reach", "1.15 m"),
                ],
            ),
            (
                "Dash 8 gear",
                "Twin-tyre landing gear",
                &[
                    ("Outer diameter", "0.78 m"),
                    ("Tread per tyre", "0.27305 m"),
                    ("Radial reach", "2.35 m"),
                ],
            ),
        ];
        for horizontal in [false, true] {
            let mut editor = Editor::with_design(Craft::empty(), "Wheel tooltip test", horizontal);
            for (query, kind, ratings) in fixtures {
                editor.filter_parts(query).unwrap();
                for scale in [UiScale::MIN, UiScale::MAX] {
                    let mut frame = Frame::default();
                    let factor = scale.factor();
                    let mut input = test_input();
                    let tile = catalogue::tile(input.height / factor, 0);
                    (input.mx, input.my) = (tile.cx() * factor, tile.cy() * factor);
                    let mut g = Canvas::scaled(&mut frame, &input, scale);
                    editor.draw(&mut g, 0.);
                    let texts = &g.f.texts[..g.text_count];
                    let kind = texts.iter().find(|t| t.text == kind).unwrap();
                    let right =
                        |t: &platform::Text| t.x + platform::measure(&t.text, t.size, t.font);
                    assert!(right(kind) < (LEFT + 8. + 244. - 14.) * factor);
                    for &(label, value) in ratings {
                        let pair = texts
                            .windows(2)
                            .find(|pair| pair[0].text == label)
                            .unwrap_or_else(|| {
                                panic!("{query}: missing {label} at {scale:?}, hangar {horizontal}")
                            });
                        let [heading, reading] = pair else {
                            unreachable!()
                        };
                        assert_eq!(reading.text, value);
                        assert_eq!(heading.y, reading.y);
                        assert!(right(heading) < reading.x);
                        assert!(right(reading) <= input.width - RIGHT * factor);
                        assert!(reading.y + reading.size < input.height - FOOT * factor);
                    }
                    if query.ends_with("gear") {
                        assert!(!texts.iter().any(|t| {
                            matches!(
                                t.text.as_str(),
                                "Drive torque" | "Rim speed" | "Mount depth"
                            )
                        }));
                    } else {
                        assert!(!texts.iter().any(|t| t.text == "Radial reach"));
                    }
                }
            }
            assert!(editor.craft.is_empty() && editor.undo.is_empty());
        }
    }

    #[test]
    fn scenario_wheel_tooltip_uses_fallback_dimensions() {
        let mut frame = Frame::default();
        info(
            &mut Canvas::new(&mut frame, &test_input()),
            Part::RunwayWheel,
            TOP,
            1.,
        );
        assert!(frame.texts.iter().any(|t| t.text == "Passive runway wheel"));
        assert!(!frame.texts.iter().any(|t| t.text == "Radial reach"));
        for (label, value) in [("Outer diameter", "0.65 m"), ("Tread width", "0.24 m")] {
            let row = frame
                .texts
                .windows(2)
                .find(|row| row[0].text == label)
                .unwrap();
            assert_eq!(row[1].text, value);
        }
    }

    #[test]
    fn bay_and_hangar_hover_show_thruster_and_intake_ratings() {
        use crate::ui_scale::UiScale;

        for horizontal in [false, true] {
            let mut editor = Editor::with_design(Craft::empty(), "Tooltip test", horizontal);
            let (gr_label, gr_thrust) = if horizontal {
                ("Thrust (1 atm)", "<0.1 N")
            } else {
                ("Thrust (vac)", "1.1 N")
            };
            for (query, label, value, static_thrust) in [
                ("GPIM GR-1", gr_label, gr_thrust, None),
                ("Ghost", "Air demand", "38 kg/s", Some("22 kN")),
                ("JT8D-17", "Air demand", "148.3 kg/s", Some("71 kN")),
                ("HF120", "Intake", "Integral", Some("9 kN")),
                ("727 dorsal intake", "Duct capacity", "148.3 kg/s", None),
            ] {
                editor.filter_parts(query).unwrap();
                for scale in [UiScale::MIN, UiScale::MAX] {
                    let mut frame = Frame::default();
                    let factor = scale.factor();
                    let mut input = test_input();
                    let tile = catalogue::tile(input.height / factor, 0);
                    (input.mx, input.my) = (tile.cx() * factor, tile.cy() * factor);
                    let mut g = Canvas::scaled(&mut frame, &input, scale);
                    editor.draw(&mut g, 0.);
                    let texts = &g.f.texts[..g.text_count];
                    let row = |name: &str| {
                        texts
                            .windows(2)
                            .find(|pair| pair[0].text == name)
                            .unwrap_or_else(|| {
                                panic!(
                                    "{query}: {name} is missing at {scale:?}, hangar {horizontal}"
                                )
                            })
                    };
                    let [heading, reading] = row(label) else {
                        unreachable!()
                    };
                    assert_eq!(reading.text, value);
                    assert_eq!(heading.y, reading.y);
                    let heading_right =
                        heading.x + platform::measure(&heading.text, heading.size, heading.font);
                    assert!(heading_right < reading.x);
                    assert!(reading.y + reading.size < input.height - FOOT * factor);
                    if let Some(thrust) = static_thrust {
                        assert_eq!(row("Thrust (1 atm)")[1].text, thrust);
                        assert!(!texts.iter().any(|t| t.text == "Isp (vacuum)"));
                    }
                }
            }
            assert!(editor.craft.is_empty() && editor.undo.is_empty());
        }
    }

    #[test]
    fn every_catalogue_tile_renders_a_loose_part_on_the_pickup_frame() {
        let mut e = Editor::default();
        let mut escape = test_input();
        escape.hits[27] = 1;
        let mut thumbnails = Default::default();
        for &part in craft::parts() {
            // Retain the catalogue previews, but require a fresh pickup mesh for each part.
            let mut frame = Frame {
                thumbnails,
                ..Frame::default()
            };
            click_stock_tile(&mut e, part, &mut frame);
            let draft = e.lifted().unwrap();
            let expected = if part.spec().wing_area > 0. {
                Part::Wing
            } else {
                part
            };
            assert_eq!(draft.craft.floating_part(draft.index), Some(expected));
            assert_eq!(
                draft.craft.config(draft.index),
                Some(craft::Config::for_part(part))
            );
            assert_eq!(draft.craft.floating_count(), 1);
            assert_eq!(frame.scene[70], draft.index as f32);
            assert!(
                frame
                    .model
                    .mesh
                    .vertices
                    .iter()
                    .any(|v| v.part & (1 << 28) != 0 && v.logical as usize == draft.index)
            );
            assert!(
                !frame
                    .texts
                    .iter()
                    .any(|t| t.text == "Click to park in the bay")
            );
            assert_eq!(e.craft, Craft::default());
            assert!(e.undo.is_empty());
            preview_frame(&mut e, &mut frame, &escape, 0.);
            thumbnails = frame.thumbnails;
            assert!(e.grip.is_none());
        }
    }

    #[test]
    fn first_tile_click_centers_a_live_part_in_one_edit_in_both_buildings() {
        for horizontal in [false, true] {
            let mut e = Editor::with_design(Craft::empty(), "First", horizontal);
            let part = craft::parts()[0];
            let b = catalogue::tile(test_input().height, 0);
            let origin = camera(&e).socket(0.);
            let mut frame = draw(
                &mut e,
                Input {
                    mx: b.cx(),
                    my: b.cy(),
                    pressed: true,
                    down: true,
                    ..test_input()
                },
            );
            assert_eq!(e.craft.part(0), Some(part));
            assert_eq!(e.selected, Some(0));
            assert!(e.grip.is_none() && e.craft.floating_count() == 0);
            let center = camera(&e).socket(part.spec().height * 0.5);
            assert!((center.0 - origin.0).hypot(center.1 - origin.1) < 0.01);
            let input = Input {
                mx: center.0,
                my: center.1,
                ..test_input()
            };
            assert_eq!(
                camera(&e).pick(&mut Canvas::new(&mut frame, &input)),
                Some(0)
            );
            draw(
                &mut e,
                Input {
                    released: true,
                    ..input
                },
            );
            assert_eq!(e.undo.len(), 1);
            e.history(true);
            assert!(e.craft.is_empty() && e.grip.is_none());
            e.history(false);
            assert_eq!(e.craft.part(0), Some(part));
            assert_eq!(camera(&e).socket(part.spec().height * 0.5), center);
        }
    }

    #[test]
    fn catalogue_ghost_can_be_parked_or_cancelled_after_starting() {
        let mut e = Editor::default();
        start_with(&mut e, Tank);
        let history = e.undo.len();
        let original = e.craft.clone();
        grab(&mut e, Radial);
        place(&mut e, (65., TOP + 90.), false, true);
        assert!(e.grip.is_none());
        assert_eq!(e.craft, original);
        grab(&mut e, Booster);
        place(&mut e, (355., 375.), false, true);
        assert_eq!(e.craft.floating_part(e.selected.unwrap()), Some(Booster));
        assert_eq!(e.report.mass, original.check().mass);
        assert_eq!(Craft::decode(&e.craft.encode()).unwrap(), e.craft);
        e.history(true);
        assert_eq!(e.craft, original);
        assert_eq!(e.undo.len(), history);
    }

    #[test]
    fn first_click_suspends_a_live_stack_and_keeps_the_root_fixed_as_it_grows() {
        let mut e = Editor::default();
        e.replace(Craft::empty());
        e.orbit.yaw = 0.69;
        e.orbit.elevation = 0.29;
        let at = camera(&e).socket(0.);
        click_tile(&mut e, Tank);
        let placed = draw(&mut e, test_input());
        assert_eq!(e.report.mass, Tank.spec().dry + Tank.spec().fuel);
        let origin = e.view.tip;
        let root_height = Tank.spec().height;
        let above_deck = |f: &Frame| f.scene[57] - f.scene[72];
        assert!(above_deck(&placed) > root_height + 5.);
        let center = camera(&e).socket(root_height * 0.5);
        assert!((center.0 - at.0).hypot(center.1 - at.1) < 0.01);

        let lower = camera(&e).socket(root_height);
        grab(&mut e, Engine);
        let preview = place(&mut e, lower, false, false);
        assert_eq!(preview.scene[71..74], placed.scene[71..74]);
        assert_eq!(preview.scene[56..59], placed.scene[56..59]);
        place(&mut e, lower, false, true);
        assert_eq!(e.craft.part(1), Some(Engine));
        assert_eq!(e.view.tip, origin);
        let top = camera(&e).socket(0.);
        grab(&mut e, Part::Capsule);
        place(&mut e, top, false, true);
        assert_eq!(e.craft.part(1), Some(Tank));
        let center =
            |e: &Editor, i: usize| e.view.tip + floating::vec3(e.report.instances()[i].center());
        let root = center(&e, 1);
        assert_eq!(e.craft.root(), 1);
        e.history(true);
        assert_eq!(e.craft.root(), 0);
        assert_eq!(e.view.tip, origin);
        assert!((center(&e, 0) - root).len() < 1e-5);
        e.history(false);
        assert_eq!(center(&e, 1), root);
        assert_eq!(e.craft.root(), 1);
        e.remove(0);
        assert_eq!(e.craft.root(), 0);
        assert!((center(&e, 0) - root).len() < 1e-5);

        // The editor frame contributes no offsets to the pad vehicle.
        let mut stack = Craft::empty();
        stack.insert(Tank, 0).unwrap();
        stack.insert(Engine, 1).unwrap();
        let stack = stack.with_welds(vec![[0, 1]]).unwrap();
        assert_eq!(stack.encode(), e.craft.encode());
        assert_eq!(stack.check().instances(), e.report.instances());
    }

    #[test]
    fn moving_the_original_part_keeps_the_assembly_live_and_parked_hardware_still() {
        let mut e = Editor::default();
        start_with(&mut e, Tank);
        let bottom = camera(&e).socket(Tank.spec().height);
        grab(&mut e, Engine);
        place(&mut e, bottom, false, true);
        let top = camera(&e).socket(0.);
        grab(&mut e, Part::Capsule);
        place(&mut e, top, false, true);
        e.orbit.yaw = 0.65;
        e.orbit.elevation = 0.33;
        grab(&mut e, Booster);
        place(&mut e, (938., 374.), false, true);
        assert_eq!(e.craft.root(), 1);
        let parked = |e: &Editor| e.view.tip + floating::vec3(e.view.parked(&e.craft)[0].center());
        let before = parked(&e);
        let origin = e.view.tip;
        let craft = e.craft.clone();
        let history = e.undo.len();
        let [x, y, z] = e.report.instances()[1].center();
        let at = camera(&e).project(x, -y, z);
        let start = (at.0 + 5., at.1 - 9.);
        let end = (start.0 - 122., start.1 + 54.);
        for cancel in [true, false] {
            place(&mut e, start, false, true);
            assert_eq!(e.selected, Some(1));
            let ghost = place(&mut e, end, false, false);
            assert_eq!(ghost.scene[11], 1.);
            assert_eq!(e.view.tip, origin);
            assert_eq!(e.undo.len(), history);
            if cancel {
                keypress(&mut e, 27, false);
                assert!(e.grip.is_none());
                assert_eq!(e.view.tip, origin);
            } else {
                let placed = place(&mut e, end, false, true);
                assert_eq!(placed.scene[56..59], ghost.scene[56..59]);
            }
        }
        let moved = camera(&e).project(x, -y, z);
        assert!((moved.0 + 5. - end.0).hypot(moved.1 - 9. - end.1) < 0.01);
        assert_eq!(e.undo.len(), history + 1);
        assert_eq!(e.craft, craft);
        assert_eq!(e.report.instances(), craft.check().instances());
        assert!((parked(&e) - before).len() < 1e-5);
        let destination = e.view.tip;
        assert_ne!(destination, origin);
        e.history(true);
        assert_eq!(e.view.tip, origin);
        e.history(false);
        assert_eq!(e.view.tip, destination);
    }

    #[test]
    fn translating_the_first_part_moves_the_vehicle_in_the_bay_only() {
        let mut e = Editor {
            selected: Some(0),
            ..Editor::default()
        };
        keypress(&mut e, b'T', false);
        let cam = camera(&e);
        let origin = e.view.tip;
        let [x, y, z] = e.report.instances()[0].center();
        let (mx, my) = cam.project(x + 1.7, -y, z);
        draw(
            &mut e,
            Input {
                mx,
                my,
                pressed: true,
                down: true,
                ..test_input()
            },
        );
        assert!(e.handle.is_some());
        let end = cam.project(x + 2.7, -y, z);
        let ghost = drag(&mut e, end, false, false);
        assert_eq!(e.view.tip, origin);
        assert!(e.undo.is_empty());
        let drop = drag(&mut e, end, false, true);
        assert_eq!(drop.scene[56..59], ghost.scene[56..59]);
        assert!((e.view.tip.x - origin.x - 1.).abs() < 1e-5);
        assert_eq!(e.craft, Craft::default());
        assert_eq!(e.undo.len(), 1);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.view.tip, origin);
    }

    #[test]
    fn parked_hardware_stays_at_its_bay_position_when_the_nose_changes() {
        let mut e = Editor::default();
        e.replace(Craft::empty());
        click_tile(&mut e, Tank);
        grab(&mut e, Booster);
        place(&mut e, (936., 370.), false, true);
        let index = e.selected.unwrap();
        assert!(e.craft.is_floating(index));
        let parked = |e: &Editor| {
            let part = e.focus_part(&e.craft, &e.report, index).unwrap();
            e.view.tip + floating::vec3(part.center())
        };
        let before = parked(&e);
        let top = camera(&e).socket(0.);
        grab(&mut e, Part::Capsule);
        place(&mut e, top, false, true);
        assert_eq!(e.craft.part(0), Some(Part::Capsule));
        assert!((parked(&e) - before).len() < 1e-5);
        keypress(&mut e, b'C', false);
        let cam = camera(&e);
        let [x, y, z] = e.view.parked(&e.craft)[0].center();
        let at = cam.project(x, -y, z);
        place(&mut e, at, false, true);
        assert!(matches!(e.grip.as_ref().unwrap().source, Source::Existing(i) if i == index));
    }

    #[test]
    fn placement_waits_for_a_second_press_even_after_releasing_on_a_node() {
        let mut e = Editor::default();
        let at = camera(&e).socket(e.report.instances()[3].depth);
        grab(&mut e, Split);
        let mut release = Input {
            mx: at.0,
            my: at.1,
            released: true,
            ..test_input()
        };
        release.keys[platform::CONTROL] = 1;
        assert_eq!(draw(&mut e, release).scene[11], 3.);
        assert_eq!(place(&mut e, at, true, false).scene[11], 3.);
        assert!(e.undo.is_empty() && e.grip.is_some());
        place(&mut e, at, true, true);
        assert_eq!(e.craft.part(3), Some(Split));
        assert!(e.grip.is_none());
        assert_eq!(e.undo.len(), 1);
    }

    fn delete_key(e: &mut Editor, key: usize, ctrl: bool) {
        let mut input = test_input();
        input.hits[key] = 1;
        // The player changed Control after the native key press.
        input.hits[platform::CONTROL_DELETE] = u8::from(ctrl);
        input.keys[platform::CONTROL] = u8::from(!ctrl);
        draw(e, input);
    }

    #[test]
    fn branch_delete_uses_the_modifier_at_key_down_or_inspector_press() {
        let c = Craft::decode("KSP16 0 1 BaBaBaBaDa")
            .unwrap()
            .with_welds(vec![[0, 1], [1, 2], [2, 3]])
            .unwrap();
        for single in [false, true] {
            let mut e = Editor::with_design(c.clone(), "Branch", false);
            let expected = Craft::decode(if single {
                "KSP16 0 1 BaBaBaDa"
            } else {
                "KSP16 0 1 BaBa"
            })
            .unwrap()
            .with_welds(vec![[0, 1]])
            .unwrap();
            for key in [8, 127] {
                e.selected = Some(2);
                delete_key(&mut e, key, single);
                assert_eq!(e.craft, expected);
                e.history(true);
                assert_eq!(e.craft, c);
            }
            e.selected = Some(2);
            let remove = (test_input().width - RIGHT + 185., TOP + 140.);
            place(&mut e, remove, single, true);
            assert_eq!(e.craft, expected);
        }
    }

    #[test]
    fn branch_delete_in_hand_uses_the_pickup_even_after_control_changes() {
        let c = Craft::decode("KSP16 0 1 BaBaBaBaDa").unwrap();
        for single in [false, true] {
            let mut e = Editor::with_design(c.clone(), "Branch", true);
            let [x, y, z] = e.report.instances()[2].center();
            let at = camera(&e).project(x, -y, z);
            place(&mut e, at, single, true);
            let held = e.lifted().unwrap();
            assert_eq!(held.craft.floating_count(), if single { 1 } else { 3 });
            keypress(&mut e, 27, false);
            assert_eq!(e.craft, c);
            assert!(e.undo.is_empty());
            let expected = c.remove_selection(2, single).unwrap();
            place(&mut e, at, single, true);
            delete_key(&mut e, 127, !single);
            assert_eq!(e.craft, expected);
            e.history(true);
            assert_eq!(e.craft, c);
            e.history(false);
            assert_eq!(e.craft, expected);
            e.history(true);
            place(&mut e, at, single, true);
            place(&mut e, (65., TOP + 90.), !single, true);
            assert_eq!(e.craft, expected);
        }
    }

    #[test]
    fn unsafe_splice_refuses_pickup_without_taking_the_lower_stage() {
        let c = Craft::decode("KSP7 0 BaDaEaFaHa").unwrap();
        let mut e = Editor::with_design(c.clone(), "Splice", false);
        let [x, y, z] = e.report.instances()[2].center();
        let at = camera(&e).project(x, -y, z);
        place(&mut e, at, true, true);
        assert_eq!(e.selected, Some(2));
        assert!(e.grip.is_none());
        assert_eq!(e.notice.map(|n| n.0), Some("Incompatible stack nodes"));
        delete_key(&mut e, 8, true);
        assert_eq!(e.craft, c);
        assert!(e.undo.is_empty());
        place(&mut e, at, false, true);
        assert_eq!(e.lifted().unwrap().craft.floating_count(), 3);
    }

    #[test]
    fn branch_delete_while_moving_the_root_keeps_parked_spares() {
        let c = Craft::decode("KSP16 0 1 BaBaBaBaDa").unwrap();
        let (c, spare) = c.duplicated(4, [600, 200, 0]).unwrap();
        let mut e = Editor::with_design(c.clone(), "Root", false);
        let [x, y, z] = e.report.instances()[1].center();
        let at = camera(&e).project(x, -y, z);
        place(&mut e, at, false, true);
        assert!(e.grip.as_ref().unwrap().vehicle_grab.is_some());
        delete_key(&mut e, 127, true);
        assert!(e.craft.is_empty());
        assert_eq!(e.craft.part(spare), c.part(4));
        e.history(true);
        assert_eq!(e.craft, c);
    }

    #[test]
    fn pickup_defaults_to_descendants_and_discards_exactly_the_held_group() {
        let mut e = Editor::default();
        let original = e.craft.clone();
        e.pick_up(6, false, false);
        assert_eq!(e.lifted().unwrap().craft.count(), 6);
        e.discard_held();
        assert_eq!(e.craft.count(), 6);
        e.history(true);
        assert_eq!(e.craft, original);
        e.pick_up(6, false, true);
        assert_eq!(e.lifted().unwrap().craft.floating_count(), 11);
        assert_eq!(e.lifted().unwrap().craft.part(6), Some(craft::stock::Main));
    }

    #[test]
    fn option_click_carries_a_copy_with_all_descendants_and_one_undo() {
        let mut e = Editor::default();
        let original = e.craft.clone();
        // The copy starts at the core and includes Atlas and all side mounts.
        let descendants = original.count() - 6;
        let v = e.report.instances()[6];
        let (mx, my) = camera(&e).socket((v.depth + v.bottom()) * 0.5);
        let pick = |e: &mut Editor| {
            let mut input = Input {
                mx,
                my,
                pressed: true,
                released: true,
                ..test_input()
            };
            input.hits[platform::OPTION_CLICK] = 1;
            draw(e, input);
            let copy = e.lifted().unwrap();
            assert_eq!(copy.craft.floating_count(), descendants);
            assert_eq!(copy.report.mass, e.report.mass);
            assert_eq!(e.craft, original);
            assert!(e.undo.is_empty());
        };
        pick(&mut e);
        keypress(&mut e, 27, false);
        pick(&mut e);
        place(&mut e, (65., TOP + 90.), false, true);
        assert!(e.grip.is_none());
        pick(&mut e);
        delete_key(&mut e, 8, false);
        assert!(e.grip.is_none());
        pick(&mut e);
        place(&mut e, (937., 315.), false, true);
        assert_eq!(e.craft.floating_count(), descendants);
        assert_eq!(e.craft.count(), original.count());
        assert_eq!(e.undo.len(), 1);
        e.history(true);
        assert_eq!(e.craft, original);
    }

    #[test]
    fn hovering_the_catalogue_keeps_the_entire_pair_lifted_until_click_or_escape() {
        let mut e = Editor::default();
        let cam = camera(&e);
        let booster = e
            .report
            .instances()
            .iter()
            .find(|v| v.part == Booster)
            .unwrap();
        let id = booster.index;
        let [x, y, z] = booster.center();
        let at = cam.project(x, -y, z);
        let tile = (65., TOP + 90.);
        for cancel in [true, false] {
            place(&mut e, at, false, true);
            assert_eq!(e.selected, Some(id));
            for _ in 0..2 {
                let mut frame = place(&mut e, tile, false, false);
                let input = Input {
                    mx: at.0,
                    my: at.1,
                    ..test_input()
                };
                assert_eq!(cam.pick(&mut Canvas::new(&mut frame, &input)), None);
                assert!(frame.texts.iter().any(|t| t.text == "Click here to delete"));
                assert_eq!(e.craft, Craft::default());
                assert!(e.undo.is_empty());
            }
            if cancel {
                keypress(&mut e, 27, false);
                assert_eq!(e.craft, Craft::default());
                assert!(e.undo.is_empty());
            } else {
                place(&mut e, tile, false, true);
                assert_eq!(e.craft, Craft::default().removed(id).unwrap());
                assert_eq!(e.undo.len(), 1);
                e.history(true);
                assert_eq!(e.craft, Craft::default());
            }
            assert!(e.grip.is_none());
        }
    }

    #[test]
    fn kestrel_fins_can_be_removed_and_refitted_from_the_catalogue() {
        let mut e = Editor::default();
        let original = e.craft.clone();
        let mut sockets = Vec::new();
        for (part, yaw) in [(Part::Fin, 0.7), (Part::SteeringFin, 0.)] {
            e.orbit.yaw = yaw;
            let fin = *e
                .report
                .instances()
                .iter()
                .find(|v| v.wing.is_some_and(|w| w.preset == part))
                .unwrap();
            let [x, y, z] = fin.center();
            let at = camera(&e).project(x, -y, z);
            place(&mut e, at, false, true);
            assert_eq!(e.selected, Some(fin.index));
            place(&mut e, (65., TOP + 90.), false, true);
            assert!(
                !e.report
                    .instances()
                    .iter()
                    .any(|v| v.wing.is_some_and(|w| w.preset == part))
            );

            // The wall is one centimetre inboard of the root.
            let s = part.spec();
            let wall = fin.point([0., -0.5 * s.height, -0.5 * s.mount_depth - 0.01]);
            sockets.push((part, yaw, wall, original.copies(fin.index)));
        }
        keypress(&mut e, b'F', false); // place to the centimetre
        for (part, yaw, [x, y, z], copies) in sockets.into_iter().rev() {
            e.orbit.yaw = yaw;
            e.tools.grab_ring(copies, false);
            let at = camera(&e).project(x, -y, z);
            grab(&mut e, part);
            place(&mut e, at, false, true);
            assert_eq!(
                e.craft.config(e.selected.unwrap()).unwrap(),
                astral_explorers::craft::Config::for_part(part)
            );
        }
        // Only the fixed pair accepts a structural seam. The steering
        // fins must stay free to pivot at their original mounts.
        let refitted = original.with_welds(vec![[9, 16], [11, 17]]).unwrap();
        assert_eq!(e.craft, refitted);
    }

    #[test]
    fn ctrl_is_sampled_at_click_and_an_invalid_drop_leaves_history_intact() {
        let mut e = Editor::default();
        let count = e.craft.count();
        let stages = e.report.groups.len();
        keypress(&mut e, b'R', false); // Nodes only. Auto also allows a face mount.
        let at = camera(&e).socket(e.report.instances()[3].depth); // between gear and Pico
        grab(&mut e, Split);
        let preview = place(&mut e, at, true, false);
        assert_eq!(preview.scene[11], 3.);
        assert!(preview.texts.iter().any(|t| t.text == "PREVIEW"));
        assert_eq!(e.craft, Craft::default());
        place(&mut e, at, false, true);
        assert_eq!(e.craft, Craft::default());
        assert!(e.undo.is_empty());

        assert!(e.grip.is_some());
        assert_eq!(place(&mut e, at, false, false).scene[11], BLOCKED as f32);
        place(&mut e, at, true, true);
        assert_eq!(e.craft.part(3), Some(Split));
        assert_eq!(e.report.groups.len(), stages + 1);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, Craft::default());
        grab(&mut e, Engine);
        place(&mut e, at, true, true);
        assert_eq!(e.craft, Craft::default());
        keypress(&mut e, b'Y', false);
        assert_eq!(e.report.groups.len(), stages + 1);
        grab(&mut e, Tank);
        place(&mut e, (360., 420.), false, true);
        assert_eq!(e.craft.count(), count + 1);
    }

    #[test]
    fn inline_sizing_rebuilds_adapter_fit_from_catalogue_presets() {
        let mut e = Editor::default();
        let tank = Part::from_code(682).unwrap();
        let adapter = Part::from_code(695).unwrap();
        start_with(&mut e, tank);
        for (part, index, top) in [
            (Part::FriendshipCommand, 0, true),
            (Part::NineMerlin, 1, false),
            (adapter, 1, true),
        ] {
            keypress(&mut e, b'C', false);
            let host = e.report.instances()[index];
            let at = camera(&e).socket(if top { host.depth } else { host.bottom() });
            click_stock_tile(&mut e, part, &mut Frame::default());
            place(&mut e, at, part == adapter, true);
            assert!(e.grip.is_none(), "{part:?} at {at:?}");
        }
        assert_eq!(e.craft.part(1), Some(adapter));
        let mut cfg = e.craft.config(1).unwrap();
        cfg.tank.as_mut().unwrap().height_um = 6_000_000;
        e.craft.set_config(1, cfg).unwrap();
        let example = Craft::decode(include_str!("../examples/adapter-fit.craft")).unwrap();
        // Insertion replaces the pod-to-tank seam with the two
        // adapter interfaces. The engine weld survives the edit.
        let welded = example.with_welds(vec![[0, 1], [1, 2], [2, 3]]).unwrap();
        assert_eq!(e.craft, welded);
    }

    #[test]
    fn inline_sizing_previews_and_commits_both_diameters_in_one_edit() {
        for hangar in [false, true] {
            for (part, insert) in [
                (Part::SIC, false),
                (Part::SIC, true),
                (Part::SIITaper, true),
            ] {
                let original = Craft::decode(if insert {
                    "KSP7 0 ~02F0a~01AFa"
                } else {
                    "KSP7 0 ~02F0a"
                })
                .unwrap();
                let mut e = Editor::with_design(original.clone(), "Fit", hangar);
                let depth = e.report.instances()[0].bottom();
                let joint = camera(&e).socket(depth);
                click_stock_tile(&mut e, part, &mut Frame::default());
                let preview = place(&mut e, joint, insert, false);
                assert_eq!(preview.scene[11], 1.);
                assert_eq!(e.craft, original);
                assert!(e.undo.is_empty());
                // The preview mesh already has the final end diameters,
                // including the S-IC art's 8% bevel at its exposed end.
                let mesh = &preview.model.mesh;
                let bottom = if insert { 3_700_000 } else { 1_905_000 };
                let bevel = if insert { 1. } else { 0.92 };
                for (end, expected) in [
                    (depth, 1.905),
                    (
                        depth + part.spec().height,
                        craft::TankShape::metres(bottom) as f32 * bevel,
                    ),
                ] {
                    let diameter = mesh
                        .indices
                        .iter()
                        .map(|&i| mesh.vertices[i as usize])
                        .filter(|v| v.logical == 1 && (v.pos[1] + end).abs() < 1e-5)
                        .map(|v| 2. * v.pos[0].hypot(v.pos[2]))
                        .fold(0., f32::max);
                    assert!(
                        (diameter - expected).abs() < 1e-5,
                        "{part:?} {end}: {diameter}"
                    );
                }
                place(&mut e, joint, insert, true);
                assert_eq!(e.selected, Some(1));
                assert_eq!(e.undo.len(), 1);
                let fitted = e.craft.clone();
                let shape = fitted.config(1).unwrap().tank.unwrap();
                assert_eq!([shape.top_um, shape.bottom_um], [1_905_000, bottom]);
                assert_eq!(shape.height(), part.spec().height);
                keypress(&mut e, b'Z', false);
                assert_eq!(e.craft, original);
                keypress(&mut e, b'Y', false);
                assert_eq!(e.craft, fitted);
            }
        }
    }

    #[test]
    fn insert_above_the_main_engine_and_retrofit_existing_boosters() {
        let mut e = Editor::with_design(direct_mount_rocket(), "Retrofit", false);
        let initial = e.report.mass;
        let seam = camera(&e).socket(e.report.instances()[7].depth);
        grab(&mut e, Tank);
        place(&mut e, seam, true, true);
        assert_eq!(e.craft.part(7), Some(Tank));
        keypress(&mut e, b'Z', false);
        let b = e
            .report
            .instances()
            .iter()
            .find(|v| v.part == Booster)
            .unwrap();
        let at = camera(&e).project(b.x, (b.depth + b.bottom()) * 0.5, b.z);
        grab(&mut e, Radial);
        place(&mut e, at, true, true);
        assert_eq!(e.report.groups.len(), 3);
        assert_eq!(e.report.groups[2].count, 4);
        assert_eq!(e.report.mass, initial + 2. * Radial.spec().dry);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, direct_mount_rocket());
    }

    #[test]
    fn wheel_and_snap_keep_the_held_part_until_a_wall_click() {
        let mut e = Editor::default();
        start_with(&mut e, Core);
        let craft = e.craft.clone();
        let history = e.undo.len();
        grab(&mut e, Radial);
        for x in [55., 55., LEFT - 55.] {
            let frame = place(&mut e, (x, test_input().height - 58.), false, true);
            assert_eq!(frame.scene[70], e.lifted().unwrap().index as f32);
            assert_eq!(e.craft, craft);
            assert_eq!(e.undo.len(), history);
        }
        assert!(!e.tools.snap);
        let at = core_wall(&e, 32., 0.63);
        place(&mut e, at, false, true);
        assert_eq!(e.craft.copies(1), 4);
        assert_eq!(e.craft.degrees(1), 32);
        assert_eq!(e.undo.len(), history + 1);
    }

    #[test]
    fn surface_rail_and_side_nodes_share_symmetry_and_undo() {
        let mut e = Editor::default();
        start_with(&mut e, Core);
        keypress(&mut e, b'X', false);
        keypress(&mut e, b'X', false);
        e.orbit.yaw = 0.83;
        let at = core_wall(&e, 47., 0.63);
        grab(&mut e, Radial);
        place(&mut e, at, false, true);
        let rail = e.selected.unwrap();
        assert_eq!(e.craft.copies(rail), 4);
        assert_eq!(e.craft.degrees(rail), 45);
        let v = e.report.instances()[1];
        let depth = (Core.spec().height - Radial.spec().height) * 0.5 + 0.60;
        assert!((v.depth - depth).abs() < 1e-5);
        let at = camera(&e).project(v.x, v.depth + 0.8, v.z);
        keypress(&mut e, b'X', false); // Attachments inherit the rail symmetry.
        grab(&mut e, Tank);
        place(&mut e, at, false, true);
        assert_eq!(e.report.groups.len(), 2);
        assert_eq!(e.craft.count(), 9);
        let tanks = e.craft.clone();
        let tank = e
            .report
            .instances()
            .iter()
            .find(|v| v.part == Tank)
            .unwrap();
        let at = camera(&e).project(tank.x, tank.bottom(), tank.z);
        grab(&mut e, Engine);
        place(&mut e, at, false, true);
        assert_eq!(e.craft.count(), 13);
        assert_eq!(e.report.groups[1].stage.thrust, 4. * Engine.spec().thrust);
        grab(&mut e, Tank);
        place(&mut e, at, true, true);
        assert_eq!(e.craft.stack_len(), 1);
        assert_eq!(e.craft.count(), 17);
        keypress(&mut e, b'Z', false);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, tanks);
        keypress(&mut e, b'Y', false);
        assert_eq!(e.craft.count(), 13);
        e.selected = Some(rail);
        keypress(&mut e, 127, false);
        assert_eq!(e.craft.count(), 1);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft.count(), 13);
    }

    #[test]
    fn gentle_fit_commits_the_nearest_clear_seat_on_either_side() {
        let mut craft = Craft::decode("KSP7 0 Fa").unwrap();
        craft.attach(Part::BrickCell, 0, 0, 0, 1).unwrap();
        for sign in [-1, 1] {
            // Two 53 cm packs can share a 1 cm recess, but not 2 cm.
            let mut expected = craft.clone();
            for distance in [50, 51] {
                assert_eq!(
                    expected.attach(Part::BrickCell, 0, 0, sign * distance, 1),
                    Err("Parts overlap")
                );
            }
            let index = expected
                .attach(Part::BrickCell, 0, 0, sign * 52, 1)
                .unwrap();
            let mut e = Editor::with_design(craft.clone(), "Fit", false);
            e.capture_placement("Brick 100", 1).unwrap();
            let at = core_wall(&e, 0., f32::from(sign) * 0.50);
            let frame = place(&mut e, at, false, false);
            assert!(frame.texts.iter().any(|t| t.text.starts_with("Fit 1x")));
            assert!(frame.vertices.iter().any(|v| v.color == 0x64f69aff));
            assert_eq!(e.craft, craft);
            place(&mut e, at, false, true);
            assert!(e.grip.is_none());
            assert_eq!(
                e.report.instances()[index],
                expected.check().instances()[index]
            );
            keypress(&mut e, b'Z', false);
            assert_eq!(e.craft, craft);
        }
    }

    #[test]
    fn welded_ring_outlines_the_actual_placement_and_previews_capacity() {
        let mut e = Editor::default();
        let c = Craft::decode("KSP7 0 ~02AFa").unwrap();
        e.replace(c.clone());
        e.orbit.yaw = 0.;
        assert!(e.capture_placement("2.5 m upper", 5).is_err());
        assert!(e.capture_placement("Missing part", 1).is_err());
        e.capture_placement("2.5 m upper", 8).unwrap();
        let at = camera(&e).project(0., 2.5, 1.25);
        let preview = place(&mut e, at, false, false);
        assert!(preview.vertices.iter().any(|v| v.color == 0x64f69aff));
        assert!(preview.vertices.iter().any(|v| v.color == 0xffb874ff));
        let weld = preview
            .texts
            .iter()
            .find(|t| t.text.starts_with("Tank weld"))
            .unwrap();
        assert_eq!(e.craft, c);
        place(&mut e, at, false, true);
        assert!(e.grip.is_none());
        assert_eq!(e.craft.count(), 9);
        assert_eq!(e.report.tank_welds.len(), 8);
        let capacity = e.report.tank_welds[0].usable;
        assert_eq!(
            weld.text,
            format!("Tank weld   {:.1}% capacity", 100. * capacity)
        );
        assert!(e.report.mass < c.check().mass * 9.);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, c);
    }

    #[test]
    fn linked_branch_survives_parking_radial_drop_and_splice_undo() {
        // Only the back column has a weld and a brace across its last seam.
        let craft =
            Craft::decode("KSP9 0 Fa 0,0,0,2,0,0,BaBaBa|5,6@5,6,-590,150,0,-590,-250,0").unwrap();
        let mut e = Editor::with_design(craft.clone(), "Linked tanks", false);
        e.orbit.yaw = 0.;
        let pick = |e: &mut Editor, slot: usize| {
            let [x, y, z] = e.report.instances()[slot].center();
            let at = camera(e).project(x, -y, z);
            place(e, at, false, true);
        };
        // An axial cut would flatten the unlike columns into one pattern.
        pick(&mut e, 2);
        assert!(e.notice.unwrap().0.contains("Split symmetry"));
        assert!(e.grip.is_none() && e.undo.is_empty());
        assert_eq!(e.craft, craft);

        pick(&mut e, 1);
        place(&mut e, (937., 315.), false, true);
        let parked = Craft::decode(&e.craft.encode()).unwrap();
        assert_eq!(parked.floating_count(), 6);
        assert_eq!(parked.design_links(), (1, 1));
        let mut e = Editor::with_design(parked.clone(), "Reload", false);
        e.orbit.yaw = 0.;
        let visible = e.view.parked(&e.craft);
        assert_eq!(visible.len(), 3);
        let [x, y, z] = visible[0].center();
        let at = camera(&e).project(x, -y, z);
        place(&mut e, at, false, true);
        let mut radial = test_input();
        radial.hits[b'R' as usize] = 1;
        radial.hits[platform::ALT_R] = 1;
        draw(&mut e, radial);
        let wall = core_wall(&e, 0., 0.);
        place(&mut e, wall, false, true);
        assert!(e.grip.is_none());
        assert_eq!(e.craft.count(), 7);
        assert_eq!(e.craft.struts(), craft.struts());
        assert!(e.craft.welds().contains(&[5, 6]));
        assert!(!e.craft.welds().contains(&[2, 3]));
        assert!(e.craft.welds().contains(&[0, 1]));
        assert!(e.craft.welds().contains(&[0, 4]));
        let attached = e.craft.clone();

        // Removing the first pair leaves the middle tanks' contacts with the tall
        // core in place, along with the weld and brace on the back column.
        keypress(&mut e, b'V', false);
        let panel = draw(&mut e, test_input());
        let row = panel.texts.iter().find(|t| t.text == "01 + 02").unwrap();
        place(&mut e, (row.x + 3., row.y + 3.), false, true);
        keypress(&mut e, 13, false);
        assert_eq!(e.craft.welds(), [[0, 2], [0, 5], [5, 6]]);
        assert_eq!(e.craft.struts(), craft.struts());
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, attached);

        for (ctrl, remaining) in [(true, 5), (false, 3)] {
            e.selected = Some(2);
            delete_key(&mut e, 127, ctrl);
            assert_eq!(e.craft.count(), remaining);
            keypress(&mut e, b'Z', false);
            assert_eq!(e.craft, attached);
        }
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, parked);
    }

    #[test]
    fn newly_placed_copies_weld_but_replacing_the_same_ring_keeps_removals() {
        let mut e = Editor::with_design(Craft::decode("KSP7 0 Fa").unwrap(), "Ring", false);
        e.orbit.yaw = 0.;
        e.tools.grab_ring(8, false);
        let at = core_wall(&e, 0., 0.);
        grab(&mut e, Core);
        place(&mut e, at, false, true);
        assert!(e.craft.welds().contains(&[1, 2]));

        let removed = e.craft.with_welds(vec![[2, 3]]).unwrap();
        e.replace(removed.clone());
        e.orbit.yaw = 0.;
        e.pick_up(1, false, false);
        let at = core_wall(&e, 0., 0.);
        place(&mut e, at, false, true);
        assert!(e.grip.is_none());
        assert!(e.craft.welds().contains(&[0, 1]));
        assert!(e.craft.welds().contains(&[2, 3]));
        assert!(!e.craft.welds().contains(&[1, 2]));
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, removed);
    }

    #[test]
    fn blocked_ring_draws_red_hardware_and_stays_held_for_a_valid_retry() {
        let mut e = Editor::default();
        let mut c = Craft::empty();
        c.insert(Core, 0).unwrap();
        e.replace(c.clone());
        e.orbit.yaw = 0.;
        e.tools.grab_ring(8, false);
        let at = camera(&e).project(0., Core.spec().height * 0.5, Core.spec().width * 0.5);
        grab(&mut e, Part::GyroHeavy);
        let history = e.undo.len();
        for click in [false, true] {
            let f = place(&mut e, at, false, click);
            assert_eq!(f.scene[11], BLOCKED as f32);
            assert!(
                f.texts
                    .iter()
                    .any(|t| t.text == "Parts overlap" && t.color == RED)
            );
            assert!(
                f.model
                    .mesh
                    .vertices
                    .iter()
                    .any(|v| v.logical == BLOCKED as u32)
            );
            assert!(e.grip.is_some());
            assert_eq!(e.craft, c);
            assert_eq!(e.undo.len(), history);
        }
        keypress(&mut e, b'X', false);
        let f = place(&mut e, at, false, false);
        assert_eq!(f.scene[11], 1.);
        assert!(
            !f.model
                .mesh
                .vertices
                .iter()
                .any(|v| v.logical == BLOCKED as u32)
        );
        place(&mut e, at, false, true);
        assert_eq!(e.craft.count(), 2);
        assert_eq!(e.undo.len(), history + 1);
        assert!(e.grip.is_none());
    }

    #[test]
    fn placing_on_an_outboard_wall_uses_the_frontmost_host_and_inherits_its_symmetry() {
        for part in [Booster, Tank] {
            let mut c = Craft::empty();
            c.insert(Core, 0).unwrap();
            let side = c.attach(part, 0, 0, 0, 2).unwrap();
            let mut e = Editor::default();
            e.replace(c.clone());
            e.orbit.yaw = 0.;
            e.tools.grab_ring(4, false);
            let host = e.report.instances()[1];
            let [x, y, z] = host.point([0., -part.spec().height * 0.5, part.spec().width * 0.5]);
            let at = camera(&e).project(x, -y, z);
            grab(&mut e, Radial);
            let preview = place(&mut e, at, false, false);
            assert_eq!(preview.scene[11], 2.);
            assert_eq!(e.craft, c);
            place(&mut e, at, false, true);
            let mut expected = c.clone();
            expected.attach(Radial, side, 0, 0, 2).unwrap();
            assert_eq!(e.craft, expected);
            e.history(true);
            assert_eq!(e.craft, c);
        }
    }

    #[test]
    fn mode_toggle_free_angle_and_escape_cancel() {
        let mut e = Editor::default();
        start_with(&mut e, Core);
        let at = core_wall(&e, 32., -0.26);
        keypress(&mut e, b'R', false);
        grab(&mut e, Tank);
        place(&mut e, at, false, true);
        assert_eq!(e.craft.count(), 1);
        keypress(&mut e, b'R', false);
        keypress(&mut e, b'F', false);
        let preview = place(&mut e, at, false, false);
        assert_eq!(preview.scene[11], 1.);
        keypress(&mut e, 27, false);
        place(&mut e, at, false, false);
        assert_eq!(e.craft.count(), 1);
        grab(&mut e, Tank);
        let mut held = Input {
            mx: at.0,
            my: at.1,
            down: true,
            ..test_input()
        };
        held.hits[b'E' as usize] = 1;
        draw(&mut e, held);
        place(&mut e, at, false, true);
        assert_eq!(e.craft.degrees(1), 32);
        assert_eq!(e.craft.pose(1).unwrap().rotation, [0, 15, 0]);
        // Return from explicit face mode to auto for the axial joint.
        keypress(&mut e, b'R', false);
        // An oversized Atlas in the side column must not jump to the core.
        let v = e.report.instances()[1];
        let [x, y, z] = v.point([0., -v.height(), 0.]);
        let bottom = camera(&e).project(x, -y, z);
        grab(&mut e, craft::stock::Main);
        place(&mut e, bottom, false, true);
        assert_eq!(e.craft.count(), 3);
        assert!(e.grip.is_some());
        let depth = (Core.spec().height - Tank.spec().height) * 0.5 - 0.26;
        assert!((v.depth - depth).abs() < 1e-5);
    }

    #[test]
    fn pressure_buttons_update_stages_totals_and_previews_without_editing_the_craft() {
        fn click(e: &mut Editor, sea_level: bool) -> Frame {
            let mut input = test_input();
            let b = Editor::pressure_button(input.height, sea_level);
            input.mx = b.cx();
            input.my = b.cy();
            input.pressed = true;
            draw(e, input)
        }
        fn check(frame: &Frame, report: &Report) {
            let numbers = |unit: &str| {
                frame
                    .texts
                    .iter()
                    .filter(|t| t.text.ends_with(unit))
                    .map(|t| t.text.clone())
                    .collect::<Vec<_>>()
            };
            let expected: Vec<_> = report
                .groups
                .iter()
                .map(|g| g.dv)
                .chain([report.dv])
                .map(|dv| format!("{dv:.0} m/s"))
                .collect();
            assert_eq!(numbers(" m/s"), expected);
            let thrust: Vec<_> = report
                .groups
                .iter()
                .map(|g| format!("{:.0} kN", g.stage.thrust / 1000.))
                .collect();
            assert_eq!(numbers(" kN"), thrust);
            let twr = frame
                .texts
                .windows(2)
                .find(|pair| pair[0].text == "TWR")
                .unwrap();
            assert_eq!(twr[1].text.trim(), format!("{:.2}", report.twr()));
        }

        let mut e = Editor::default();
        let vacuum = e.craft.check();
        let sea = vacuum.at_pressure(1.);
        assert!(sea.dv < vacuum.dv && sea.twr() < vacuum.twr());
        check(&draw(&mut e, test_input()), &vacuum);
        check(&click(&mut e, true), &sea);
        check(&draw(&mut e, test_input()), &sea);
        assert_eq!(e.report.dv, vacuum.dv);
        assert_eq!(e.craft, Craft::default());
        assert!(e.undo.is_empty());

        start_with(&mut e, Tank);
        grab(&mut e, Engine);
        let at = camera(&e).socket(Tank.spec().height);
        let preview = place(&mut e, at, false, false);
        assert_eq!(e.craft.count(), 1);
        place(&mut e, at, false, true);
        assert_eq!(e.craft.count(), 2);
        let expected = e.report.at_pressure(1.);
        check(&preview, &expected);
        check(&draw(&mut e, test_input()), &expected);
        check(&click(&mut e, false), &e.report);
    }

    #[test]
    fn staging_drag_moves_actions_and_whole_rows_and_can_be_cancelled() {
        let mut e = Editor::default();
        let press = |e: &mut Editor, mx, my| {
            draw(
                e,
                Input {
                    pressed: true,
                    down: true,
                    mx,
                    my,
                    ..test_input()
                },
            );
        };
        press(&mut e, 1300., 637.); // + below booster release
        assert_eq!(e.report.groups.len(), 4);
        assert!(e.report.groups[2].actions.is_empty());
        press(&mut e, 1160., 711.); // Atlas
        drag(&mut e, (1200., 640.), false, false);
        assert!(e.report.groups[2].actions.is_empty());
        drag(&mut e, (1200., 640.), false, true);
        assert_eq!(e.report.groups[2].actions, [7]);
        assert_eq!(e.selected, Some(7));
        press(&mut e, 1125., 637.);
        drag(&mut e, (1200., 710.), false, true);
        assert_eq!(e.report.groups[3].actions, [7]);
        press(&mut e, 1160., 711.);
        keypress(&mut e, 27, false);
        drag(&mut e, (1200., 640.), false, true);
        assert_eq!(e.report.groups[3].actions, [7]);
        press(&mut e, 1300., 667.); // merge row two
        assert_eq!(e.report.groups.len(), 3);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.report.groups.len(), 4);
        press(&mut e, 1244., 447.); // reset automatic staging
        assert_eq!(e.craft, Craft::default());
    }

    #[test]
    fn rejected_engine_face_stays_on_the_pointer_without_parking() {
        let mut e = Editor::default();
        start_with(&mut e, Tank);
        e.view = e.view.frame_all(&e.report, &e.craft);
        e.orbit.zoom = 0.47;
        grab(&mut e, Engine);
        let before = e.craft.clone();
        let at = camera(&e).socket(0.);
        let camera = camera(&e);
        let free = e.grip.as_ref().unwrap().free_preview(&camera, at).unwrap();
        let ghost = free.view.parked(&free.craft)[0];
        let frame = place(&mut e, at, false, true);
        assert_eq!(frame.scene[11], BLOCKED as f32);
        let dot = |(x, y): (f32, f32), color| {
            frame
                .vertices
                .iter()
                .any(|v| v.color == color && (v.x - x).hypot(v.y - y) < 0.01)
        };
        assert!(dot(at, RED));
        assert!(dot(camera.socket(Tank.spec().height), MINT));
        for depth in [0., ghost.height()] {
            let [x, y, z] = ghost.point([0., -depth, 0.]);
            assert!(dot(camera.project(x, -y, z), BLUE));
        }
        assert!(
            frame
                .texts
                .iter()
                .any(|t| t.text == "Incompatible stack nodes")
        );
        assert!(e.grip.is_some());
        assert_eq!(e.craft, before);
    }

    #[test]
    fn node_pair_from_held_end_in_both_buildings() {
        for hangar in [false, true] {
            for top in [false, true] {
                let mut e = if hangar {
                    Editor::plane_bench()
                } else {
                    Editor::default()
                };
                start_with(&mut e, Tank);
                e.orbit.yaw += 0.4;
                e.orbit.elevation += 0.12;
                e.view = e.view.frame_all(&e.report, &e.craft);
                e.orbit.zoom = 0.47;
                grab(&mut e, Tank);
                let camera = camera(&e);
                let host = e.report.instances()[0];
                let target = host.point([0., if top { 0. } else { -host.height() }, 0.]);
                let target_px = camera.project(target[0], -target[1], target[2]);
                let grip = e.grip.as_ref().unwrap();
                let mut at = target_px;
                // Aim the rendered free face at the target. The grip moves in
                // the camera plane, which need not contain the host center.
                for _ in 0..4 {
                    let free = grip.free_preview(&camera, at).unwrap();
                    let part = free.view.parked(&free.craft)[0];
                    let end = part.point([0., if top { -part.height() } else { 0. }, 0.]);
                    let px = camera.project(end[0], -end[1], end[2]);
                    at.0 += target_px.0 - px.0;
                    at.1 += target_px.1 - px.1;
                }
                assert!(
                    (at.0 - target_px.0).hypot(at.1 - target_px.1) > 28.,
                    "{hangar} {top} {at:?}"
                );
                let mut input = test_input();
                input.mx = at.0;
                input.my = at.1;
                input.hits[b'A' as usize] = 1;
                input.hits[platform::ALT_A] = 1;
                draw(&mut e, input);
                assert_eq!(e.grip.as_ref().unwrap().tilt, [0; 3]);
                let preview = place(&mut e, at, false, false);
                assert!(e.grip.is_some());
                assert!(preview.texts.iter().any(|t| t.text.starts_with(if top {
                    "Bottom to top"
                } else {
                    "Top to bottom"
                })));
                // The selected target and the mating end have concentric
                // green and blue rings. The remaining end stays blue.
                let ring = |color, radius: f32| {
                    preview
                        .vertices
                        .iter()
                        .filter(|v| {
                            v.color == color
                                && ((v.x - target_px.0).hypot(v.y - target_px.1) - radius).abs()
                                    <= 1.1
                        })
                        .count()
                };
                assert!(ring(MINT, 10.) > 30 && ring(BLUE, 14.) > 30);
                let committed = place(&mut e, at, false, true);
                assert_eq!(
                    preview.model.mesh.vertices.len(),
                    committed.model.mesh.vertices.len()
                );
                assert_eq!(e.craft.stack_len(), 2, "hangar={hangar} top={top}");
                let a = e.report.instances()[0];
                let b = e.report.instances()[1];
                assert!(
                    (floating::vec3(a.point([0., -a.height(), 0.]))
                        - floating::vec3(b.point([0.; 3])))
                    .len()
                        < 1e-5
                );
            }
        }
    }

    #[test]
    fn missed_ctrl_insert_cannot_become_a_radial_wall_drop() {
        for hangar in [false, true] {
            let mut craft = Craft::empty();
            craft.insert(Core, 0).unwrap();
            let mut e = Editor::with_design(craft.clone(), "Wall", hangar);
            let at = core_wall(&e, 32., 0.26);
            grab(&mut e, Tank);
            for click in [false, true] {
                let frame = place(&mut e, at, true, click);
                assert_eq!(frame.scene[11], BLOCKED as f32);
                assert!(e.grip.is_some() && e.undo.is_empty());
                assert_eq!(e.craft, craft);
            }
            let mut input = test_input();
            input.hits[b'R' as usize] = 1;
            input.hits[platform::ALT_R] = 1;
            draw(&mut e, input);
            place(&mut e, at, false, true);
            assert!(e.grip.is_none());
            assert_eq!(e.craft.stack_len(), 1);
            assert!(e.craft.count() > 1);
        }
    }

    #[test]
    fn placement_keys_rotate_all_axes_without_consuming_save() {
        let mut e = Editor::default();
        start_with(&mut e, Tank);
        grab(&mut e, Tank);
        let point = camera(&e).socket(Tank.spec().height);
        for key in b"WQASEDSEAW" {
            let mut held = Input {
                mx: point.0,
                my: point.1,
                down: true,
                ..test_input()
            };
            held.hits[*key as usize] = 1;
            draw(&mut e, held);
            assert!(e.notice.is_none());
        }
        place(&mut e, point, false, true);
        assert_eq!(e.craft.pose(1).unwrap().rotation, [0, 15, 90]);
        keypress(&mut e, b'G', false);
        keypress(&mut e, b'S', false);
        assert_eq!(e.craft.pose(1).unwrap().rotation, [-15, 15, 90]);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft.pose(1).unwrap().rotation, [0, 15, 90]);
    }
    #[test]
    fn rotate_and_translate_share_the_frame_in_both_buildings() {
        for hangar in [false, true] {
            let mut c = Craft::decode("KSP7 0 AaBaDa").unwrap();
            c.tilt(0, [0, 0, 90]).unwrap();
            let mut e = Editor::with_design(c, "Swivel", hangar);
            e.selected = Some(1);
            keypress(&mut e, b'G', false);
            let part = |e: &Editor| e.report.instances()[1];
            let socket = |e: &Editor| floating::vec3(e.craft.attachment_point(part(e)));
            let start = socket(&e);
            let stem = floating::vec3(part(&e).direction([0., 1., 0.]));
            let near = |a: astral_explorers::flight::Vec3, b| assert!((a - b).len() < 1e-5);
            let x = astral_explorers::flight::Vec3::X;
            let y = astral_explorers::flight::Vec3::Y;
            let z = astral_explorers::flight::Vec3::Z;

            // Local X follows the rotated parent and points along bay Y.
            keypress(&mut e, b'W', false);
            near(socket(&e), start);
            near(
                floating::vec3(part(&e).direction([0., 1., 0.])),
                stem.rotated(y, 15_f64.to_radians()),
            );
            keypress(&mut e, b'T', false);
            keypress(&mut e, b'R', false);
            assert_eq!(e.undo.len(), 1);
            keypress(&mut e, b'G', false);
            keypress(&mut e, b'W', false);
            near(socket(&e), start);
            near(
                floating::vec3(part(&e).direction([0., 1., 0.])),
                stem.rotated(y, 15_f64.to_radians())
                    .rotated(x, 15_f64.to_radians()),
            );
            keypress(&mut e, b'T', false);
            let mut frame = Frame::default();
            let input = test_input();
            let g = Canvas::new(&mut frame, &input);
            e.step(&g, 1, 1, 1);
            let up = if hangar { z } else { y };
            near(socket(&e), start + up * 0.1);
            keypress(&mut e, b'R', false);
            let local_x = floating::vec3(part(&e).direction([1., 0., 0.]));
            let before = socket(&e);
            e.step(&g, 1, 0, 1);
            assert!((socket(&e) - before - local_x * 0.1).len() < 0.009);
            assert_eq!(e.undo.len(), 4);
        }
    }

    #[test]
    fn axis_drag_previews_then_commits_once_and_escape_cancels_rotation() {
        let mut e = Editor {
            selected: Some(1),
            ..Editor::default()
        };
        // Keep the ring inside the range drawn at its nominal 28 px/m.
        e.orbit.zoom = 0.75;
        keypress(&mut e, b'T', false);
        let cam = camera(&e);
        let part = e.report.instances()[1];
        let [x, y, z] = part.center();
        // Grab a physical point on the +X shaft, then follow it one
        // metre toward the eye along that axis, including perspective.
        let (mx, my) = cam.project(x + 1.7, -y, z);
        draw(
            &mut e,
            Input {
                mx,
                my,
                pressed: true,
                down: true,
                ..test_input()
            },
        );
        assert!(e.handle.is_some());
        let end = cam.project(x + 2.7, -y, z);
        drag(&mut e, end, false, false);
        assert_eq!(e.craft, Craft::default());
        drag(&mut e, end, false, true);
        assert_eq!(e.craft.pose(1).unwrap().offset, [100, 0, 0]);
        assert_eq!(e.undo.len(), 1);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, Craft::default());
        e.selected = Some(1);
        keypress(&mut e, b'G', false);
        let [x, y, z] = e.craft.attachment_point(part);
        let (mx, my) = cam.project(x + 99. / 28., -y, z);
        draw(
            &mut e,
            Input {
                mx,
                my,
                pressed: true,
                down: true,
                ..test_input()
            },
        );
        assert!(e.handle.is_some());
        drag(&mut e, (mx, my + 40.), false, false);
        keypress(&mut e, 27, false);
        assert_eq!(e.craft, Craft::default());
        assert!(e.handle.is_none());
    }

    #[test]
    fn quarter_turn_follows_a_tilted_ring_without_camera_feedback() {
        let mut e = Editor {
            selected: Some(6),
            ..Editor::default()
        };
        e.orbit.yaw = 0.95;
        e.orbit.elevation = 0.44;
        keypress(&mut e, b'G', false);
        let cam = camera(&e);
        let [x, y, z] = e.craft.attachment_point(e.report.instances()[6]);
        let r = 99. / 28.;
        // Grab the Z grip on the XY plane and pull it a quarter turn.
        let (s, c) = (-0.72_f32).sin_cos();
        let (mx, my) = cam.project(x + c * r, -y - s * r, z);
        draw(
            &mut e,
            Input {
                mx,
                my,
                pressed: true,
                down: true,
                ..test_input()
            },
        );
        assert!(e.handle.is_some());
        let end = cam.project(x - s * r, -y - c * r, z);
        draw(
            &mut e,
            Input {
                mx: end.0,
                my: end.1,
                scroll: 4.,
                down: true,
                ..test_input()
            },
        );
        assert_eq!(e.orbit.zoom, 1.);
        assert_eq!(e.craft, Craft::default());
        drag(&mut e, end, false, true);
        assert_eq!(e.craft.pose(6).unwrap().rotation, [0, 0, 90]);
        assert_eq!(e.undo.len(), 1);
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, Craft::default());
    }

    #[test]
    fn copy_shortcut_leaves_the_original_assembly_in_place() {
        let mut e = Editor {
            selected: Some(6),
            ..Editor::default()
        };
        let mass = e.report.mass;
        keypress(&mut e, b'D', true);
        assert_eq!(e.craft.floating_count(), e.craft.count() - 6);
        assert_eq!(e.report.mass, mass);
        let i = e.selected.unwrap();
        assert!(e.craft.is_floating(i));
        let part = e.focus_part(&e.craft, &e.report, i).unwrap();
        let [x, y, z] = part.center();
        let (mx, my) = camera(&e).project(x, -y, z);
        assert!(
            mx > LEFT
                && mx < test_input().width - RIGHT
                && my > TOP
                && my < test_input().height - FOOT
        );
        keypress(&mut e, b'Z', false);
        assert_eq!(e.craft, Craft::default());
    }
}
