//! The flight deck reads the published craft. Slots, poses and connections
//! belong to this snapshot only, including the unreleased pad assembly.
use super::*;
use flight::{Actuator, AttachmentLoad, Flight, Fracture, ShellSection};

pub(super) const WARNING: f64 = 0.75;
const ICE: Color = 0x93e8ffff;
const WEAR: Color = 0xfca6cfff;
const ROW: f32 = 19.;
pub(super) const ALERT: f32 = 24.;
type Point = (f32, f32);

/// Resolved against this draw only. A missing site has no selectable slot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Target {
    Part(usize),
    Joint(usize),
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Focus {
    pub target: Target,
    pub amount: f64,
}

fn hue(ratio: f64) -> Color {
    if ratio >= 1. {
        RED
    } else if ratio >= WARNING {
        AMBER
    } else {
        ICE
    }
}

fn jammed(load: &AttachmentLoad) -> bool {
    load.actuator == Actuator::Jammed
}

fn attention(load: &AttachmentLoad) -> bool {
    load.utilization() >= WARNING || load.damage > 0. || jammed(load)
}

pub(super) struct Readings {
    pub hottest: usize,
    pub peak: f64,
    pub heat: f64,
    faults: Vec<usize>,
    data: bool,
    folded: bool,
    pub foldable: bool,
    pub hot: bool,
    pub joint: bool,
    pub fins: bool,
}

impl Readings {
    pub(super) fn sample(f: &Flight, data: bool, folded: bool) -> Option<Self> {
        if f.pressure_loss() {
            return None;
        }
        let mut r = Self {
            hottest: 0,
            peak: 0.,
            heat: 0.,
            faults: Vec::new(),
            data,
            folded: false,
            foldable: false,
            hot: false,
            joint: f.stress.utilization >= WARNING || f.stress.damage > 0.,
            fins: f.stalled_fins() != 0
                || f.panels_stalled()
                || f.fin_condition()
                    .is_some_and(|fin| fin.locked || fin.folded != [0; 4])
                || f.control_surfaces().any(|c| c.locked),
        };
        let parts = &f.display_group().instances;
        let mut worst = 0.;
        for (slot, instance) in parts.iter().enumerate() {
            let cell = f.part_heat(slot)?;
            // DATA names the hottest part. A warning should instead name the
            // part closest to burnout, even alongside a hotter heat shield.
            let ratio = cell.kelvin / instance.part.spec().heat_limit;
            if (data && cell.kelvin >= r.peak) || (!data && ratio >= worst) {
                worst = ratio;
                r.hottest = slot;
                r.peak = cell.kelvin;
            }
            r.heat = r.heat.max(cell.damage);
            if cell.damage > 0.
                || f.impact_damage().get(slot).is_some_and(|&loss| loss > 0)
                || f.part_crush()
                    .get(slot)
                    .is_some_and(|&fold| fold != flight::PartCrush::default())
                || f.jammed(slot)
            {
                r.faults.push(slot);
            }
        }
        r.faults.sort_unstable_by_key(|&slot| {
            std::cmp::Reverse((
                f.overheated(slot),
                f.jammed(slot),
                f.impact_damage().get(slot).copied().unwrap_or(0),
                slot,
            ))
        });
        r.hot = worst >= 0.8;
        r.foldable = !data
            && !r.hot
            && !r.fins
            && !r.joint
            && r.faults.is_empty()
            && f.parts_lost == 0
            && f.last_break.is_none()
            && !f.attachment_loads().any(|load| attention(&load));
        r.folded = folded && r.foldable;
        Some(r)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub bounds: Rect,
    pub telemetry: Rect,
    glass: Rect,
    rows: usize,
}

impl Layout {
    pub(super) fn header(self) -> Rect {
        rect(self.glass.x, self.glass.y, self.glass.w, 25.)
    }

    fn reset(self) -> Rect {
        rect(self.glass.x + 146., self.glass.y, 42., 25.)
    }

    fn bar(self) -> Rect {
        let h = if self.glass.h < 165. { 23. } else { 39. };
        rect(self.glass.x + 6., self.glass.bottom() - h - 3., 232., h)
    }

    fn field(self) -> Rect {
        let top = self.header().bottom();
        rect(
            self.glass.x + 6.,
            top,
            232.,
            self.bar().y - self.glass.y - 26.,
        )
    }

    pub(super) fn new(width: f32, bottom: f32, limit: f32, r: &Readings, fracture: bool) -> Self {
        let room = bottom - limit;
        let rows = r.faults.len().min(if room < 315. { 1 } else { 3 });
        let reports = (rows + usize::from(fracture)) as f32 * ROW;
        let h = if !r.data {
            ALERT * (u8::from(r.hot) + u8::from(r.joint) + u8::from(r.fins)) as f32
        } else if room - reports < 340. {
            99.
        } else {
            130.
        };
        let telemetry = rect(width - 244., bottom - h - 2., 244., h);
        let base = telemetry.y - 2. - reports;
        let height = if r.folded {
            25.
        } else {
            (base - limit).clamp(0., 266.)
        };
        let glass = rect(telemetry.x, base - height, 244., height);
        Self {
            bounds: rect(telemetry.x, glass.y, 244., bottom - glass.y),
            telemetry,
            glass,
            rows,
        }
    }
}

// Never use a lost part type to pick a surviving instance.
fn report(
    g: &mut Canvas,
    x: f32,
    y: f32,
    part: astral_explorers::craft::Part,
    label: &str,
    tint: Color,
) {
    let spec = part.spec();
    let name = fitted_telemetry_name(
        &spec.title,
        &spec.label,
        198. - crate::platform::measure(label, 12., MONO),
    );
    g.txt(x + 19., y, TELEMETRY_NAME_SIZE, WHITE, NORMAL, name);
    g.right(x + 224., y, 12., tint, MONO, label);
}

fn fault(f: &Flight, slot: usize) -> (Cow<'static, str>, Color) {
    let part = f.display_group().instances[slot].part;
    let loss = f.impact_damage().get(slot).copied().unwrap_or(0);
    if f.overheated(slot) {
        return ("BURNED OUT".into(), RED);
    }
    if loss == 100 {
        let text = match f.part_crush().get(slot).map(|fold| fold.section) {
            Some(ShellSection::Fore) => "FORE HALF",
            Some(ShellSection::Aft) => "AFT HALF",
            _ if part.spec().thrust > 0. => "OFFLINE",
            _ if part.deployable_gear() => "COLLAPSED",
            _ => "CRUSHED",
        };
        return (text.into(), RED);
    }
    let text = if f.jammed(slot) {
        "JAMMED".into()
    } else if loss > 0 && part.spec().thrust > 0. {
        format!("-{loss}% THRUST").into()
    } else if loss > 0 {
        format!("{loss}% HIT").into()
    } else if let Some(cell) = f.part_heat(slot).filter(|c| c.damage > 0.) {
        format!("{:.0}% HEAT", (cell.damage * 100.).ceil()).into()
    } else {
        "DEFORMED".into()
    };
    (text, AMBER)
}

#[derive(Default)]
pub(super) struct Inspection {
    shape: damage_shape::Scratch,
    pub(super) camera: damage_shape::Camera,
    tracker: damage_focus::Tracker,
    grab: Option<Grab>,
    links: Vec<AttachmentLoad>,
    revision: (u64, Option<(usize, u64)>),
    selected: Option<usize>,
    first: usize,
}

// Defer the click until release. Hold the socket seen at press time even
// while the display moves, but never carry it through a topology change.
struct Grab {
    at: Point,
    socket: Option<usize>,
    turning: bool,
}

fn glass(g: &mut Canvas, field: Rect) {
    g.gradient(field, 0x081820f5, 0x0a2634ef);
    let r = field.inset(4.);
    for y in [r.y, r.bottom()] {
        for (x, sign) in [(r.x, 1.), (r.right(), -1.)] {
            g.line((x, y), (x + sign * 10., y), 1., 0x69bdd6a0);
            g.line((x, y), (x, y + (r.cy() - y).signum() * 8.), 1., 0x69bdd6a0);
        }
    }
    for i in 1..10 {
        let x = r.x + r.w * (i as f32 * 0.1);
        let c = if i == 5 { 0x93def44a } else { 0x93def40d };
        g.fill(rect(x, r.y + 2., 1., r.h - 4.), c);
    }
    for i in 1..6 {
        let y = r.y + r.h * (i as f32 / 6.);
        g.fill(rect(r.x + 2., y, r.w - 4., 1.), 0x93def413);
        for x in [r.x, r.right() - 4.] {
            g.fill(rect(x, y, 4., 1.), 0x93def468);
        }
    }
}

fn site(g: &mut Canvas, link: &AttachmentLoad, (x, y): Point, color: Color, size: f32) {
    if link.strut.is_some() {
        g.fill(rect(x - size, y - size, size * 2., size * 2.), color);
    } else if link.weld {
        g.quad(
            [(x, y - size), (x + size, y), (x, y + size), (x - size, y)],
            [color; 4],
        );
    } else {
        g.ring(x, y, size, 1.6, color);
    }
}

fn mark(g: &mut Canvas, a: &AttachmentLoad, joint: Point, ends: [Point; 2], focus: bool) {
    let (x, y) = joint;
    let live = a.utilization();
    let bright = live >= WARNING || focus;
    let alert = focus && live >= WARNING;
    let color = hue(live);
    if bright || a.strut.is_some() {
        for end in ends {
            if alert {
                // Keep a short overloaded fitting legible against a failed red shell.
                g.line(end, joint, 7., 0x04141bff);
                g.line(end, joint, 5., alpha(color, 90));
                g.line(end, joint, 3.1, color);
                g.line(end, joint, 0.9, WHITE);
            } else if bright {
                g.line(end, joint, 4., 0x03131dd9);
                g.line(end, joint, 1.9, color);
            } else {
                g.line(end, joint, 1., 0x98f9ff60);
            }
        }
    }
    if !bright && !attention(a) {
        g.fill(rect(x - 1., y - 1., 2., 2.), 0x9ce9ff73);
        return;
    }
    let radius = if alert { 8. } else { 4.3 };
    g.circle(x, y, radius, NIGHT);
    if alert {
        g.ring(x, y, radius + 0.6, 1.1, alpha(color, 215));
    }
    site(g, a, joint, color, if alert { 3.8 } else { 2.7 });
    if alert {
        g.circle(x, y, 1.5, WHITE);
    }
    if live >= 1. {
        g.ring(x, y, if alert { 6. } else { 5. }, 1.5, RED);
    }
    if focus {
        for sign in [-1., 1.] {
            for dy in [-3., 3.] {
                g.line(
                    (x + sign * radius, y),
                    (x + sign * (radius + 3.), y + dy),
                    1.7,
                    color,
                );
            }
        }
    }
    if a.damage > 0. {
        g.line((x - 3., y + radius), (x + 3., y + radius), 2., WEAR);
    }
    if jammed(a) {
        g.line((x - 4., y + 4.), (x + 4., y - 4.), 2., RED);
    }
}

fn geometry(f: &Flight, p: &damage_shape::Projection, a: &AttachmentLoad) -> (Point, [Point; 2]) {
    let (joint, ends) = load_path::geometry(a.into(), f.display_group(), f.part_poses());
    (p.project(joint), ends.map(|v| p.project(v)))
}

impl Inspection {
    pub(super) fn cancel_drag(&mut self) {
        self.grab = None;
    }

    pub(super) fn hide(&mut self) {
        self.cancel_drag();
        self.tracker.reset();
        self.camera.focus = None;
    }

    fn adjusted(&self) -> bool {
        self.camera.yaw != 0. || self.camera.pitch != 0. || self.camera.focus.is_some()
    }

    fn turn(&mut self, g: &Canvas, field: Rect) -> bool {
        let i = g.i;
        if i.pressed || i.right_pressed || i.focus_lost || !i.down && !i.released {
            self.cancel_drag();
        }
        let Some(grab) = &mut self.grab else {
            return false;
        };
        // A captured drag can cross another HUD card, which may mask the
        // canvas pointer. Keep taking motion from the device until release.
        let dx = i.mx - grab.at.0;
        let dy = i.my - grab.at.1;
        grab.turning |= dx.hypot(dy) >= (4. * g.scale).max(2.);
        let turning = grab.turning;
        if turning {
            use std::f64::consts::{FRAC_PI_2, PI, TAU};
            let radians = PI / f64::from(field.w * g.scale * 0.75);
            self.camera.yaw = (self.camera.yaw + f64::from(dx) * radians) % TAU;
            self.camera.pitch =
                (self.camera.pitch + f64::from(dy) * radians).clamp(-FRAC_PI_2, FRAC_PI_2);
            grab.at = (i.mx, i.my);
        } else if i.released && g.over(field) {
            self.selected = grab.socket;
        }
        if i.released {
            self.cancel_drag();
        }
        turning
    }

    /// Returns whether the fold control in the header was clicked.
    pub(super) fn draw(
        &mut self,
        g: &mut Canvas,
        f: &Flight,
        r: &Readings,
        layout: Layout,
        shortcuts: bool,
        lease: Option<(usize, u64)>,
    ) -> bool {
        let instrument = layout.glass;
        let revision = (f.topology_revision(), lease);
        if self.revision != revision {
            if self.revision.1 != lease {
                self.camera = Default::default();
            }
            self.revision = revision;
            self.selected = None;
            self.first = 0;
            self.cancel_drag();
        }
        self.links.clear();
        let links = f.attachment_loads();
        if self.links.capacity() > 512 && self.links.capacity() > 4 * links.len() {
            self.links.shrink_to(links.len());
        }
        self.links.extend(links);
        let field = layout.field();
        let reset = !r.folded && self.adjusted() && g.clicked(layout.reset());
        if reset {
            self.camera = Default::default();
            self.tracker.reset_view();
        }
        if r.folded {
            self.cancel_drag();
        }
        let turning = self.turn(g, field);
        // Keep observing the folded, healthy ship. Damage forces it open,
        // and that first damaged publication needs a clean baseline.
        self.camera.focus = self.tracker.update(f, &self.links, lease, turning || reset);
        if r.folded {
            let header = layout.header();
            g.rounded(header, 4., 0x10161def);
            lamp(g, header.x + 16., header.cy(), ICE);
            g.txt(header.x + 29., header.y + 6., 11., WHITE, BOLD, "STRUCTURE");
            g.right(
                header.right() - 12.,
                header.y + 6.,
                11.,
                ICE,
                BOLD,
                "+  SHOW",
            );
            return g.clicked(header);
        }
        let x = instrument.x;
        let bar = layout.bar();
        let mut body = instrument;
        body.h = layout.telemetry.y - 2. - body.y;
        bevel(g, body, 4., 0x324952ed, 0x101920ed);
        let peak = self.links.iter().enumerate().max_by(|(_, a), (_, b)| {
            a.utilization()
                .total_cmp(&b.utilization())
                .then_with(|| a.damage.total_cmp(&b.damage))
        });
        let ratio = peak
            .map_or(0., |(_, a)| a.utilization())
            .max(f.stress.utilization);
        let damaged = !r.faults.is_empty()
            || f.last_break.is_some()
            || f.parts_lost > 0
            || f.stress.damage > 0.;
        lamp(
            g,
            x + 16.,
            body.y + 12.,
            if damaged && ratio < WARNING {
                AMBER
            } else {
                hue(ratio)
            },
        );
        if !r.faults.is_empty() || f.last_break.is_some() || f.parts_lost > 0 {
            g.txt(x + 25., body.y + 6., 10., WHITE, BOLD, "VEHICLE DAMAGE");
        } else {
            g.txt(x + 29., body.y + 6., 11., WHITE, BOLD, "STRUCTURE");
        }
        let adjusted = self.adjusted();
        if adjusted {
            let button = layout.reset();
            let hot = g.over(button);
            g.rounded(
                button.inset(2.),
                3.,
                if hot { 0x386576ff } else { 0x142934ff },
            );
            g.center(
                button.cx(),
                body.y + 6.,
                10.,
                if hot { WHITE } else { ICE },
                BOLD,
                "RESET",
            );
        }
        let (right, top, size) = if adjusted {
            (x + 239., body.y + 6., 10.)
        } else {
            (x + 231., body.y + 5., 12.)
        };
        if f.parts_lost > 0 {
            g.right(
                right,
                top,
                size,
                RED,
                MONO,
                format_args!("{} LOST", f.parts_lost),
            );
        } else if !adjusted && g.over(field) && !g.i.down && !g.i.right_down {
            g.right(x + 234., body.y + 6., 10., ICE, BOLD, "DRAG TO TURN");
        } else {
            g.right(
                right,
                top,
                size,
                ICE,
                MONO,
                format_args!(
                    "{} {}",
                    f.display_group().instances.len(),
                    if f.display_group().instances.len() == 1 {
                        "PART"
                    } else {
                        "PARTS"
                    }
                ),
            );
        }
        if r.foldable {
            let header = layout.header();
            let col = if g.over(header) { WHITE } else { ICE };
            g.line((x + 127., body.y + 12.), (x + 138., body.y + 12.), 1.5, col);
        }
        if ratio >= WARNING {
            g.center(
                x + if adjusted { 128. } else { 137. },
                body.y + 6.,
                10.,
                hue(ratio),
                BOLD,
                if ratio >= 1. { "YIELD" } else { "HIGH" },
            );
        }
        glass(g, field);
        let projection = damage_shape::draw_camera(
            g,
            f,
            field,
            |i| {
                if f.overheated(i) || f.impact_damage().get(i) == Some(&100) {
                    Some(RED)
                } else if f.jammed(i)
                    || f.impact_damage().get(i).is_some_and(|&d| d > 0)
                    || f.part_crush()
                        .get(i)
                        .is_some_and(|v| *v != flight::PartCrush::default())
                    || f.part_heat(i).is_some_and(|cell| cell.damage > 0.)
                {
                    Some(AMBER)
                } else {
                    None
                }
            },
            &self.links,
            &mut self.shape,
            self.camera,
        );

        let hover = (g.over(field) && !turning)
            .then(|| {
                self.links
                    .iter()
                    .enumerate()
                    .filter_map(|(i, a)| {
                        let (joint, _) =
                            load_path::geometry(a.into(), f.display_group(), f.part_poses());
                        let (x, y) = projection.project(joint);
                        let d = (x - g.mx).powi(2) + (y - g.my).powi(2);
                        (d < 9. * 9. && projection.contains((x, y)))
                            .then(|| (i, d, projection.depth(joint)))
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.2.total_cmp(&a.2)))
                    .map(|v| v.0)
            })
            .flatten();
        let n = self.links.len();
        if g.clicked(field) && !g.i.right_down && !g.i.right_pressed {
            if g.i.down && !g.i.released {
                self.grab = Some(Grab {
                    at: (g.i.mx, g.i.my),
                    socket: hover,
                    turning: false,
                });
            } else {
                // AppKit can deliver both edges in the same frame.
                self.selected = hover;
            }
        }
        if shortcuts && g.hit(b'[') || g.clicked(bar) && g.mx < bar.cx() {
            self.selected = self.selected.unwrap_or(n).checked_sub(1);
        } else if shortcuts && g.hit(b']') || g.clicked(bar) {
            let next = self.selected.map_or(0, |i| i + 1);
            self.selected = (next < n).then_some(next);
        }
        let joint = match self.camera.focus.map(|f| f.target) {
            Some(Target::Joint(index)) => Some(index),
            _ => None,
        };
        let focus = hover
            .or(self.selected)
            .or(joint)
            .or_else(|| peak.map(|p| p.0));
        let start = g.f.vertices.len();
        for alerts in [false, true] {
            for (i, a) in self.links.iter().enumerate() {
                if attention(a) != alerts || Some(i) == focus {
                    continue;
                }
                let (p, ends) = geometry(f, &projection, a);
                mark(g, a, p, ends, false);
            }
        }
        let reading = focus.and_then(|i| self.links.get(i));
        if let Some(a) = reading {
            let (p, ends) = geometry(f, &projection, a);
            mark(
                g,
                a,
                p,
                ends,
                hover.is_some()
                    || self.selected.is_some()
                    || joint.is_some()
                    || a.utilization() >= WARNING,
            );
        }
        projection.clip(g, start, &mut self.shape);
        if let Some(a) = reading {
            detail(g, bar, a, f);
        } else {
            g.center(bar.cx(), bar.cy() - 7., 11., SILVER, BOLD, "NO CONNECTIONS");
        }
        let mut y = instrument.bottom();
        if let Some(failure) = f.last_break {
            let (part, tint, label) = match failure {
                Fracture::Seam(p) => (p, AMBER, "SEAM LOST"),
                Fracture::Detached(p) => (p, RED, "DETACHED"),
                Fracture::Torn(p) => (p, RED, "WALL TORN"),
            };
            report(g, x, y, part, label, tint);
            y += ROW;
        }
        let more = r.faults.len() > layout.rows;
        if more
            && (shortcuts && g.hit(b'N') || g.clicked(rect(x, y, 244., ROW * layout.rows as f32)))
        {
            self.first = (self.first + layout.rows) % r.faults.len();
        }
        if !more || self.first >= r.faults.len() {
            self.first = 0;
        }
        for i in 0..layout.rows {
            let slot = r.faults[(self.first + i) % r.faults.len()];
            let (text, tint) = fault(f, slot);
            report(g, x, y, f.display_group().instances[slot].part, &text, tint);
            if more {
                g.txt(x + 231., y, 11., ICE, BOLD, ">");
            }
            y += ROW;
        }
        g.clicked(layout.header()) && !reset
    }
}

fn detail(g: &mut Canvas, bar: Rect, a: &AttachmentLoad, f: &Flight) {
    let [i, j] = a.slots;
    let x = bar.x;
    let y = bar.y;
    let color = hue(a.utilization());
    g.gradient(bar, 0x12232ddd, 0x101d27dd);
    site(g, a, (x + 11., y + 11.), color, 3.);
    g.txt(
        x + 20.,
        y + 5.,
        10.,
        color,
        BOLD,
        format_args!("{} {}-{}", load_path::kind(a), i + 1, j + 1),
    );
    let compact = bar.h < 30.;
    if !compact {
        if jammed(a) {
            g.txt(x + 7., y + 20., 11., RED, BOLD, "JAMMED");
        } else {
            let spec = f.display_group().instances[j].part.spec();
            let name = fitted_telemetry_name(&spec.title, &spec.label, 101.);
            g.txt(x + 7., y + 20., 11., WHITE, NORMAL, name);
        }
    }
    for (right, label, ratio, tint) in [
        (x + 161., "LIVE", a.utilization(), color),
        (
            x + 224.,
            "WEAR",
            a.damage,
            if a.damage > 0. { WEAR } else { SILVER },
        ),
    ] {
        let size = if compact { 11. } else { 14. };
        if compact {
            g.right(right - 34., y + 6., 9., SILVER, BOLD, label);
        } else {
            g.right(right, y + 4., 10., SILVER, BOLD, label);
        }
        let top = if compact { y + 5. } else { y + 17. };
        if ratio > 0. && ratio < 0.01 {
            g.right(right, top, size, tint, MONO, "<1%");
        } else {
            g.right(
                right,
                top,
                size,
                tint,
                MONO,
                format_args!("{:.0}%", ratio * 100.),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        platform::{Frame, Input, measure, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::craft::Craft;

    fn render(m: &mut Mission, scale: UiScale, mut input: Input) -> Frame {
        let mut frame = Frame::default();
        input.dt = 0.;
        let mut g = Canvas::scaled(&mut frame, &input, scale);
        m.draw(&mut g, 0., &mut None, &mut Default::default());
        g.f.active_labels = g.text_count;
        frame
    }

    fn has(frame: &Frame, text: &str) -> bool {
        frame.texts[..frame.active_labels]
            .iter()
            .any(|label| label.text == text)
    }

    fn key_input(key: u8) -> Input {
        let mut input = test_input();
        input.hits[key as usize] = 1;
        input
    }

    fn assert_brief(frame: &Frame) {
        for absent in [
            "FLIGHT COMPUTER",
            "HOTTEST PART",
            "TURN RATE",
            "AIR DRAG",
            "Manual flight",
        ] {
            assert!(!has(frame, absent), "unexpected {absent}");
        }
    }

    #[test]
    fn data_round_trip_restores_the_exact_pilot_frame() {
        use crate::{Game, Screen, platform::test_record};
        for (ui_scale, tag) in [(UiScale::MIN, "70"), (UiScale::MAX, "120")] {
            let mut game = Game {
                ui_scale,
                screen: Screen::Flight(Box::new(Mission::new(&Editor::default()).unwrap())),
                ..Default::default()
            };
            let mut input = test_input();
            input.dt = 0.;
            // Establish the pilot camera before comparing the same stationary view.
            test_record(&mut game, &input);
            let clean = test_record(&mut game, &input);
            input.hits[b'0' as usize] = 1;
            let detailed = test_record(&mut game, &input);
            assert!(game.mission().hud.data);
            let returned = test_record(&mut game, &input);
            assert!(!game.mission().hud.data);
            assert!(clean.draws == detailed.draws && clean.poses == detailed.poses);
            assert!(clean.shapes == returned.shapes && clean.glyphs == returned.glyphs);
            assert!(clean == returned);
            if let Some(out) = std::env::var_os("ASTRAL_STRUCTURE_FRAMES") {
                for (name, frame) in [("clean", clean), ("data", detailed), ("returned", returned)]
                {
                    let path = std::path::Path::new(&out).join(format!("{name}-{tag}.kfr"));
                    std::fs::write(path, frame.encode().unwrap()).unwrap();
                }
            }
        }
    }

    #[test]
    fn ignition_loads_override_collapse_without_opening_the_cards() {
        for (design, alert) in [
            ("KSP7 0 AaFaCaFaHa 3,90,0,2,0,0,Ga", "HIGH"),
            ("KSP7 0 AaFaFaFaHa 3,90,0,1,0,0,FaHa", "YIELD"),
        ] {
            for scale in [UiScale::MIN, UiScale::MAX] {
                let mut e = Editor::default();
                e.replace(Craft::decode(design).unwrap());
                let mut m = Mission::new(&e).unwrap();
                m.hud.folded = true;
                m.run.sim.launch();
                m.advance_preview(0.1);
                let frame = render(&mut m, scale, test_input());
                assert_brief(&frame);
                assert!(has(&frame, alert) && has(&frame, "LIVE") && has(&frame, "WEAR"));
                assert!(!m.hud.data && !m.hud.forces.loads);
            }
        }
    }

    #[test]
    fn data_is_a_view_preference_and_warnings_survive_it() {
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut m = Mission::new(&Editor::default()).unwrap();
            m.run.sim.stress.utilization = WARNING.next_down();
            let clean = render(&mut m, scale, test_input());
            assert!(has(&clean, "STRUCTURE") && has(&clean, "LIVE"));
            assert_brief(&clean);
            render(&mut m, scale, key_input(b';'));
            assert!(!has(&render(&mut m, scale, test_input()), "LIVE"));
            assert!(m.hud.folded);
            m.run.sim.stress.utilization = WARNING;
            let warning = render(&mut m, scale, test_input());
            for label in ["STRUCTURE", "JOINT", "75%", "LIVE", "WEAR"] {
                assert!(has(&warning, label), "{label}");
            }
            assert_brief(&warning);
            assert!(!m.hud.data && !m.hud.forces.loads);
            m.run.sim.stress.utilization = 0.;
            m.run.sim.stress.damage = 0.2;
            assert!(has(&render(&mut m, scale, test_input()), "LIVE"));
            m.run.sim.stress.damage = 0.;
            let data = render(&mut m, scale, key_input(b'0'));
            assert!(m.hud.data && has(&data, "STRUCTURE"));
            assert!(has(&data, "FLIGHT COMPUTER") && has(&data, "HOTTEST PART"));
            let button = data.texts[..data.active_labels]
                .iter()
                .find(|t| t.text == "DATA")
                .unwrap();
            let click = Input {
                mx: button.x + 2.,
                my: button.y + 2.,
                pressed: true,
                ..test_input()
            };
            let returned = render(&mut m, scale, click);
            assert!(has(&returned, "STRUCTURE") && !has(&returned, "LIVE"));
            assert_brief(&returned);
            assert!(!m.hud.data);
            for modifier in [
                crate::platform::SHIFT,
                crate::platform::ALT,
                crate::platform::CONTROL,
            ] {
                let mut chord = key_input(b'0');
                chord.keys[modifier] = 1;
                render(&mut m, scale, chord);
                assert!(!m.hud.data);
            }
            m.hud.help = true;
            render(&mut m, scale, key_input(b'0'));
            m.hud.help = false;
            m.view = View::Map;
            render(&mut m, scale, key_input(b'0'));
            m.view = View::Pilot;
            m.set_menu(true);
            m.capture_debug();
            render(&mut m, scale, key_input(b'0'));
            m.set_menu(false);
            assert!(!m.hud.data && !m.hud.forces.loads);
            m.show_loads();
            let debug = render(&mut m, scale, key_input(b'0'));
            assert!(has(&debug, "JOINT LOADS") && has(&debug, "STRUCTURE"));
            assert_eq!(m.run.sim.time, 0.);
            assert_eq!(m.run.sim.status, Status::Pad);
        }
    }

    #[test]
    fn idle_and_paused_panels_release_every_hidden_hit_region() {
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut m = Mission::new(&Editor::default()).unwrap();
            m.run.sim.orbit_test();
            let idle = render(&mut m, scale, test_input());
            assert_brief(&idle);
            let title = idle.texts[..idle.active_labels]
                .iter()
                .find(|t| t.text == "STRUCTURE")
                .unwrap();
            let click = Input {
                pressed: true,
                mx: title.x + 2.,
                my: title.y + 2.,
                ..test_input()
            };
            render(&mut m, scale, click);
            assert!(m.hud.folded);
            let mut frame = Frame::default();
            let input = test_input();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            assert_eq!(m.status_height(&g), 0.);
            g.mx = g.w - 100.;
            let bottom = crew::pilot_top(g.h, &m.run.sim)
                - if m.power_reading().is_some() { 48. } else { 0. };
            g.my = bottom - 120.;
            assert!(!m.over_flight_controls(&g));
            m.show_data();
            assert!(m.over_flight_controls(&g));
            m.hud.data = false;
            m.run.paused = true;
            for view in [View::Pilot, View::Map] {
                m.view = view;
                let pause = render(&mut m, scale, test_input());
                assert_brief(&pause);
                assert!(has(&pause, "Flight paused") && has(&pause, "RESUME    P"));
                assert_eq!(has(&pause, "STRUCTURE"), view == View::Pilot);
            }
        }
    }

    #[test]
    fn independent_live_wear_and_jam_marks_at_the_socket() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let mut a = f.attachment_loads().next().unwrap();
        a.actuator = Actuator::Passive;
        a.fitting_ratio = 0.;
        a.wall_ratio = WARNING.next_down();
        assert!(!attention(&a));
        for (wall, wear, latch, expected) in [
            (WARNING, 0., Actuator::Passive, AMBER),
            (1., 0., Actuator::Passive, RED),
            (0., 0.15, Actuator::Passive, WEAR),
            (0., 0., Actuator::Jammed, RED),
        ] {
            a.wall_ratio = wall;
            a.damage = wear;
            a.actuator = latch;
            assert!(attention(&a));
            let mut frame = Frame::default();
            let input = test_input();
            let mut g = Canvas::new(&mut frame, &input);
            mark(&mut g, &a, (100., 80.), [(90., 80.), (115., 100.)], false);
            assert!(g.f.vertices.iter().any(|v| v.color == expected
                && (v.x - 100.).abs() <= 5.
                && (v.y - 80.).abs() <= 6.));
            detail(&mut g, rect(30., 20., 232., 39.), &a, &f);
            let labels = &g.f.texts[..g.text_count];
            assert!(
                labels
                    .iter()
                    .any(|t| t.text == format!("{:.0}%", wall * 100.))
            );
            if wear > 0. {
                assert!(labels.iter().any(|t| t.text == "15%" && t.color == WEAR));
            }
            if latch == Actuator::Jammed {
                assert!(labels.iter().any(|t| t.text == "JAMMED"));
            }
        }
    }

    #[test]
    fn tight_stack_preserves_rcs_telemetry_and_hit_rect() {
        let mut editor = Editor::default();
        editor.load_jets();
        let mut m = Mission::new(&editor).unwrap();
        m.show_data();
        let f = &m.run.sim;
        assert!(f.has_rcs() && f.pilot_slot().is_some());
        let mut r = Readings::sample(f, true, false).unwrap();
        r.faults = vec![0, 1, 2, 3];
        let bottom = crew::pilot_top(850., f) - 129. - 28. - 48.;
        let limit = jets::bounds(1340.).bottom() + 4.;
        let full = Layout::new(1340., bottom, limit, &r, true);
        assert!(full.glass.y >= limit && full.glass.h >= 117.);
        assert!(full.telemetry.bottom() < bottom);
        assert!(full.glass.bottom() + ROW * ((full.rows + 1) as f32) < full.telemetry.y);
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut frame = Frame::default();
            let input = test_input();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            let (readings, layout) = m.instrument_stack(&g, bottom).unwrap();
            m.telemetry(&mut g, layout.telemetry, &readings);
            let labels = &g.f.texts[..g.text_count];
            for t in labels {
                let right = t.x + measure(&t.text, t.size, t.font);
                assert!(
                    t.y >= layout.telemetry.y * g.scale && (t.y + t.size) <= bottom * g.scale,
                    "{}",
                    t.text
                );
                assert!(right <= g.w * g.scale, "{}", t.text);
            }
            let input = Input {
                pressed: true,
                mx: (g.w - 122.) * g.scale,
                my: (crew::pilot_top(g.h, f) - 129. - 48. - 150.) * g.scale,
                ..test_input()
            };
            let g = Canvas::scaled(&mut frame, &input, scale);
            assert!(m.flight_control_pressed(&g));
            let right = Input {
                pressed: false,
                right_pressed: true,
                ..input
            };
            let g = Canvas::scaled(&mut frame, &right, scale);
            assert!(m.over_flight_controls(&g));
            assert!(!m.flight_control_pressed(&g));
        }
    }

    #[test]
    fn active_slots_and_selected_link_follow_a_stage_and_an_unplanned_break() {
        let mut m = Mission::new(&Editor::default()).unwrap();
        m.show_data();
        let n = m.run.sim.display_group().instances.len();
        let pad = render(&mut m, UiScale::MAX, key_input(b']'));
        assert!(has(&pad, &format!("{n} PARTS")));
        assert_eq!(m.hud.inspection.selected, Some(0));
        m.run.sim.launch();
        m.advance(15.);
        render(&mut m, UiScale::MAX, key_input(b']'));
        assert_eq!(m.hud.inspection.selected, Some(0));
        assert!(m.run.sim.stage());
        render(&mut m, UiScale::MAX, test_input());
        assert!(m.hud.inspection.selected.is_none());
        assert_eq!(
            m.hud.inspection.links.len(),
            m.run.sim.attachment_loads().len()
        );
        assert!(
            m.hud
                .inspection
                .links
                .iter()
                .all(|a| a.slots.iter().all(|&s| m.run.sim.part_id(s).is_some()))
        );
        let mut m =
            Mission::capture_strike(astral_explorers::recording::StrikeSpeed::Mps500, 3).unwrap();
        let frame = render(&mut m, UiScale::MAX, test_input());
        assert_brief(&frame);
        let f = &m.run.sim;
        assert!(f.parts_lost > 0 && has(&frame, &format!("{} LOST", f.parts_lost)));
        assert!(has(&frame, "VEHICLE DAMAGE") && !m.hud.data);
        assert_eq!(m.hud.inspection.links.len(), f.attachment_loads().len());
    }

    #[test]
    fn current_pilot_models_stay_in_their_glass() {
        for source in [
            include_str!("../../examples/saturn-v.craft"),
            include_str!("../../examples/wren-trainer.craft"),
            include_str!("../../examples/tapered-weld.craft"),
            include_str!("../../examples/weld-yard.craft"),
            include_str!("../../examples/struts.craft"),
            include_str!("../../examples/inspection-arm.craft"),
            "KSP7 0 Aa",
            &format!("KSP7 0 Aa{}Da", "Ba".repeat(128)),
        ] {
            let mut editor = Editor::default();
            editor.replace(Craft::decode(source).unwrap());
            let mut m = Mission::new(&editor).unwrap();
            m.show_data();
            for scale in [UiScale::MIN, UiScale::MAX] {
                let mut frame = Frame::default();
                let input = test_input();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                let f = &m.run.sim;
                let area = rect(0., 0., g.w, g.h);
                g.scene(1, area, 0.);
                crate::spatial::pilot(&mut g, area, &mut Default::default(), f.display_group(), f);
                let (r, layout) = m.instrument_stack(&g, 495.).unwrap();
                let start = g.f.vertices.len();
                m.hud.inspection.draw(&mut g, f, &r, layout, false, None);
                let vertices = &g.f.vertices[start..];
                eprintln!(
                    "{} parts, {} links, {} vertices at {scale:?}",
                    f.display_group().instances.len(),
                    m.hud.inspection.links.len(),
                    vertices.len()
                );
                assert!(vertices.len() < 50_000);
                assert!(
                    vertices
                        .iter()
                        .all(|v| layout.bounds.inset(-1.).has(v.x / g.scale, v.y / g.scale))
                );
                for a in &m.hud.inspection.links {
                    assert!(a.slots.iter().all(|&slot| f.part_id(slot).is_some()));
                }
            }
        }
    }
}
