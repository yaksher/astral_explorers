//! The category rail and scrollable three-column parts picker.
use super::*;

mod badge_text;
mod families;
use badge_text::BadgeText;
use families::{Sections, Tile};

use Category::{All, Group};
use craft::PartCategory::{self, *};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Category {
    #[default]
    All,
    Group(PartCategory),
}

impl Category {
    const TABS: [Self; 11] = [
        All,
        Group(Pods),
        Group(FuelTanks),
        Group(Engines),
        Group(Control),
        Group(Structural),
        Group(Coupling),
        Group(Aerodynamics),
        Group(Ground),
        Group(Electrical),
        Group(Utility),
    ];

    fn name(self) -> &'static str {
        match self {
            All => "All parts",
            Group(Pods) => "Pods",
            Group(FuelTanks) => "Fuel Tanks",
            Group(Engines) => "Engines",
            Group(Control) => "Command and Control",
            Group(Structural) => "Structural",
            Group(Coupling) => "Coupling",
            Group(Aerodynamics) => "Aerodynamics",
            Group(Ground) => "Ground",
            Group(Electrical) => "Electrical",
            Group(Utility) => "Utility",
        }
    }

    fn includes(self, part: Part) -> bool {
        self == All || self == Group(part.category())
    }

    fn tabs(parts: &[Part]) -> impl Iterator<Item = Self> + Clone {
        let available = || {
            Self::TABS.map(|category| {
                category == All || parts.iter().any(|&part| category.includes(part))
            })
        };
        // craft::parts() is the immutable, process-local catalogue snapshot.
        // A test or other caller may pass a different slice; never retain
        // availability derived from an arbitrary (possibly mutable) slice.
        static CANONICAL: std::sync::OnceLock<[bool; 11]> = std::sync::OnceLock::new();
        let present = if std::ptr::eq(parts, craft::parts()) {
            *CANONICAL.get_or_init(available)
        } else {
            available()
        };
        Self::TABS
            .into_iter()
            .zip(present)
            .filter_map(|(category, visible)| visible.then_some(category))
    }

    fn icon(self, g: &mut Canvas, r: Rect, c: Color) {
        let (x, y) = (r.cx(), r.cy());
        match self {
            All => {
                for dx in [-10., 1.] {
                    for dy in [-10., 1.] {
                        bevel(g, rect(x + dx, y + dy, 9., 9.), 1., c, mix(c, BLACK, 0.25));
                    }
                }
            }
            Group(Pods) => {
                g.quad(
                    [
                        (x - 4., y - 9.),
                        (x + 4., y - 9.),
                        (x + 11., y + 8.),
                        (x - 11., y + 8.),
                    ],
                    [c; 4],
                );
                g.fill(rect(x - 5., y - 4., 10., 4.), BLACK);
                g.fill(rect(x - 11., y + 9., 22., 2.), c);
            }
            Group(FuelTanks) => {
                g.rounded(rect(x - 8., y - 11., 16., 22.), 4., c);
                for dy in [-6., 4.] {
                    g.fill(rect(x - 8., y + dy, 16., 2.), BLACK);
                }
            }
            Group(Engines) => {
                g.fill(rect(x - 9., y - 10., 18., 4.), c);
                g.quad(
                    [
                        (x - 4., y - 4.),
                        (x + 4., y - 4.),
                        (x + 10., y + 6.),
                        (x - 10., y + 6.),
                    ],
                    [c; 4],
                );
                for dx in [-5., 0., 5.] {
                    g.line((x + dx, y + 8.), (x + dx, y + 12.), 2., GOLD);
                }
            }
            Group(Control) => {
                g.ring(x, y, 8.5, 2., c);
                for sign in [-1., 1.] {
                    g.line((x + 6. * sign, y), (x + 12. * sign, y), 2., c);
                    g.line((x, y + 6. * sign), (x, y + 12. * sign), 2., c);
                }
                g.circle(x, y, 3., GOLD);
            }
            Group(Structural) => {
                for dx in [-8., 6.] {
                    g.fill(rect(x + dx, y - 11., 2., 22.), c);
                }
                for dy in [-11., -1., 9.] {
                    g.fill(rect(x - 8., y + dy, 16., 2.), c);
                }
                for dy in [-10., 10.] {
                    g.line((x - 7., y + dy), (x + 7., y), 2., c);
                }
            }
            Group(Coupling) => {
                for dy in [-9., 5.] {
                    g.fill(rect(x - 11., y + dy, 22., 4.), c);
                }
                for dx in [-8., -1., 6.] {
                    g.line((x + dx, y + 3.), (x + dx + 3., y - 3.), 3., GOLD);
                }
            }
            Group(Aerodynamics) => {
                for sign in [-1., 1.] {
                    g.triangle((x, y - 12.), (x + 12. * sign, y + 9.), (x, y + 4.), c);
                }
                g.line((x, y - 4.), (x, y + 9.), 2., STEEL);
            }
            Group(Ground) => legs::icon(g, x, y, 12.),
            Group(Electrical) => {
                g.quad(
                    [
                        (x, y - 12.),
                        (x + 7., y - 12.),
                        (x, y + 1.),
                        (x - 9., y + 1.),
                    ],
                    [c; 4],
                );
                g.triangle((x - 1., y - 2.), (x + 9., y - 2.), (x - 5., y + 13.), c);
            }
            Group(Utility) => {
                for dx in [-10., 0., 10.] {
                    g.line((x + dx, y - 2.), (x, y + 8.), 1.6, c);
                }
                g.rounded(rect(x - 3., y + 6., 6., 5.), 1., GOLD);
                let mut previous = (x - 11., y - 1.);
                for i in 1..=12 {
                    let (s, co) = (i as f32 * std::f32::consts::PI / 12.).sin_cos();
                    let next = (x - 11. * co, y - 1. - 10. * s);
                    g.triangle((x, y - 1.), previous, next, c);
                    previous = next;
                }
            }
        }
    }
}

// These spans are generic screen chrome, not part-specific artwork. No
// input handling, thumbnail page references, text or animation is cached.
const CHROME_SLOTS: usize = 128;
const CHROME_VERTICES: usize = 512;

#[derive(Clone, Copy, PartialEq, Eq)]
struct ChromeKey {
    rect: [u32; 4],
    scale: u32,
    transform: [u32; 4],
    state: u32,
}

#[derive(Default)]
struct ChromeEntry {
    key: Option<ChromeKey>,
    vertices: Vec<crate::platform::Vertex>,
}

#[derive(Default)]
pub(super) struct Chrome {
    slots: Vec<ChromeEntry>,
    #[cfg(test)]
    force_fresh: bool,
    #[cfg(test)]
    hits: usize,
}

impl Chrome {
    fn draw(
        &mut self,
        g: &mut Canvas,
        slot: usize,
        r: Rect,
        state: u32,
        paint: impl FnOnce(&mut Canvas),
    ) {
        #[cfg(test)]
        if self.force_fresh {
            paint(g);
            return;
        }
        if slot >= CHROME_SLOTS {
            paint(g);
            return;
        }
        if self.slots.len() <= slot {
            self.slots.resize_with(slot + 1, ChromeEntry::default);
        }
        let key = ChromeKey {
            rect: [r.x, r.y, r.w, r.h].map(f32::to_bits),
            scale: g.scale.to_bits(),
            transform: g.tr.bits(),
            state,
        };
        let entry = &mut self.slots[slot];
        if entry.key == Some(key) {
            g.f.vertices.extend_from_slice(&entry.vertices);
            #[cfg(test)]
            {
                self.hits += 1;
            }
        } else {
            let start = g.f.vertices.len();
            paint(g);
            let vertices = &g.f.vertices[start..];
            entry.vertices.clear();
            entry.key = None;
            if vertices.len() <= CHROME_VERTICES {
                entry.vertices.reserve_exact(vertices.len());
                entry.vertices.extend_from_slice(vertices);
                entry.key = Some(key);
            }
        }
    }
}

fn tile_chrome(g: &mut Canvas, b: Rect, hot: bool) {
    bevel(
        g,
        b,
        4.,
        if hot { GOLD } else { BLACK },
        if hot { GOLD } else { 0x555d63ff },
    );
    bevel(
        g,
        b.inset(1.),
        3.,
        if hot { 0x34404aff } else { 0x14191eff },
        0x293138ff,
    );
}

fn tab(i: usize) -> Rect {
    rect(4., TOP + 49. + i as f32 * 49., 39., 45.)
}

fn bounds(h: f32) -> Rect {
    rect(0., TOP, LEFT, balance::Balance::bounds(h).y - TOP)
}

const COLUMNS: usize = 3;
const TAB_RAIL: f32 = 47.;
const SCROLLBAR: f32 = 14.;
const GAP: f32 = 4.;
const ROW_PITCH: f32 = 80.;
const TOP_INSET: f32 = 49.;
const HELP: f32 = 30.;

// Drawing, picking and dropping a held part share the same grid. Only
// reserve a scrollbar gutter if the filtered list actually scrolls.
struct Grid {
    area: Rect,
    rows: usize,
    pitch: f32,
}

impl Grid {
    fn new(h: f32, count: usize) -> Self {
        let r = bounds(h);
        let available = r.h - TOP_INSET - HELP;
        let rows = (available / ROW_PITCH).floor().max(1.) as usize;
        let margin = if count > rows * COLUMNS {
            SCROLLBAR
        } else {
            2.
        };
        Self {
            area: rect(TAB_RAIL, r.y, r.w - TAB_RAIL - margin, r.h),
            rows,
            pitch: (available / rows as f32).min(ROW_PITCH * 1.1),
        }
    }

    fn tile(&self, j: usize) -> Rect {
        let inset = self.area.inset(3.);
        let column = (inset.w + GAP) / COLUMNS as f32;
        rect(
            inset.x + column * (j % COLUMNS) as f32,
            self.area.y + TOP_INSET + self.pitch * (j / COLUMNS) as f32,
            column - GAP,
            self.pitch - GAP,
        )
    }
    fn scrollbar(&self) -> Rect {
        let top = self.tile(0).y;
        let bottom = self.tile(self.rows * COLUMNS - 1).bottom();
        rect(LEFT - SCROLLBAR, top, SCROLLBAR - 1., bottom - top)
    }
}

#[cfg(test)]
pub(super) fn tile(h: f32, j: usize) -> Rect {
    Grid::new(h, craft::parts().len()).tile(j)
}

#[derive(Default)]
pub(crate) struct Scroll {
    // Accumulate small trackpad deltas, but always show complete rows.
    row: f32,
    grab: Option<f32>,
}

impl Scroll {
    fn update(&mut self, g: &mut Canvas, count: usize, grid: &Grid, keyboard: bool) -> usize {
        let total = count.div_ceil(COLUMNS);
        use crate::platform::{CONTROL, DOWN, LEFT as KEY_LEFT, RIGHT as KEY_RIGHT, SHIFT, UP};
        // The caller excludes active edits and selected parts. Do not fight
        // a scrollbar grab, mouse gesture or a simultaneous wheel movement.
        if keyboard
            && self.grab.is_none()
            && !g.i.down
            && !g.i.pressed
            && !g.i.released
            && !g.i.right_down
            && !g.i.right_pressed
            && g.i.scroll == 0.
            && g.i.keys[CONTROL] != 0
            && g.i.keys[SHIFT] != 0
        {
            if g.i.hits[KEY_LEFT] != 0 {
                self.row = 0.;
            } else if g.i.hits[KEY_RIGHT] != 0 {
                self.row = total.saturating_sub(grid.rows) as f32;
            } else {
                let step = isize::from(g.i.hits[DOWN] != 0) - isize::from(g.i.hits[UP] != 0);
                if step != 0 {
                    self.move_rows(step * grid.rows as isize, total, grid.rows);
                }
            }
        }
        self.scroll_rows(g, bounds(g.h), grid.scrollbar(), total, grid.rows) * COLUMNS
    }

    pub(crate) fn first_row(&self, total: usize, visible: usize) -> usize {
        (self.row.round() as usize).min(total.saturating_sub(visible))
    }

    pub(crate) fn show_row(&mut self, row: usize, visible: usize) {
        self.row = self
            .row
            .clamp((row + 1).saturating_sub(visible) as f32, row as f32);
    }

    pub(super) fn move_rows(&mut self, delta: isize, total: usize, visible: usize) {
        self.row = (self.row + delta as f32).clamp(0., total.saturating_sub(visible) as f32);
    }

    pub(crate) fn scroll_rows(
        &mut self,
        g: &mut Canvas,
        area: Rect,
        track: Rect,
        total: usize,
        visible: usize,
    ) -> usize {
        if total <= visible {
            *self = Self::default();
            return 0;
        }
        let limit = (total - visible) as f32;
        let top = track.y;
        let height = (track.h * visible as f32 / total as f32).max(24.);
        let travel = track.h - height;
        let thumb_y = |row: f32| top + travel * row.round() / limit;

        if g.over(area) && self.grab.is_none() {
            self.row -= g.i.scroll;
        }
        self.row = self.row.clamp(0., limit);
        if g.clicked(track) {
            let offset = g.my - thumb_y(self.row);
            self.grab = Some(if (0. ..height).contains(&offset) {
                offset
            } else {
                height * 0.5
            });
        }
        if let Some(offset) = self.grab {
            self.row = ((g.my - top - offset) / travel).clamp(0., 1.) * limit;
            if !g.i.down || g.i.released {
                self.grab = None;
            }
        }
        let c = if g.over(track) || self.grab.is_some() {
            GOLD
        } else {
            STEEL
        };
        g.rounded(rect(track.x + 1., top, 9., track.h), 4., BLACK);
        g.rounded(rect(track.x + 2., thumb_y(self.row), 7., height), 3., c);
        self.row.round() as usize
    }

    #[cfg(test)]
    pub(super) fn reveal(&mut self, h: f32, index: usize) -> Rect {
        let grid = Grid::new(h, craft::parts().len());
        let row = (index / COLUMNS + 1).saturating_sub(grid.rows);
        self.row = row as f32;
        grid.tile(index - row * COLUMNS)
    }
}

// Only the static caption layout is retained. The font atlas is immutable
// for the process, and the final scaled centering/color is still live.
const CAPTION_SLOTS: usize = 64;
const CAPTION_LABEL_LIMIT: usize = 256;

struct Caption {
    label: std::borrow::Cow<'static, str>,
    split: Option<usize>,
    sizes: [f32; 2],
    diameter: Option<(BadgeText, f32)>,
}

// Nominal diameters from the preset, before any fitting to a neighbour.
// A nozzle exit or the swept area of a propeller is not the stack size.
fn diameter_label(part: Part) -> Option<BadgeText> {
    let spec = part.spec();
    if !part.axial() || part.gear() {
        return None;
    }
    // Generic probe buses, electrical boxes and arbitrary imported modules
    // may have only a bounding width. A measured radial profile is sufficient
    // to identify a round body even in those categories.
    if matches!(spec.profile, Profile::Module { .. })
        && spec.wall_profile.is_empty()
        && (spec.probe
            || part == Part::EagleCommand
            || part.category() == Electrical
            || (!spec.model.is_empty() && spec.crew == 0))
    {
        return None;
    }
    let width = spec
        .prop_installation()
        .map_or(spec.width, |prop| prop.mount);
    let metres = |v: f32| {
        let scale = if v >= 10. { 100. } else { 1000. };
        (v * scale).round() / scale
    };
    let base = metres(width);
    if let Profile::Adapter { top_width } = spec.profile
        && metres(top_width) != base
    {
        return Some(BadgeText::format(format_args!(
            "{}/{base}m",
            metres(top_width)
        )));
    }
    Some(BadgeText::format(format_args!("{base}m")))
}

impl Caption {
    fn for_part(part: Part, width: f32) -> Self {
        Self {
            diameter: diameter_label(part).map(|label| {
                let width = crate::platform::measure(&label, 10., BOLD);
                (label, width)
            }),
            ..Self::new(&part.spec().label, width)
        }
    }

    fn new(label: &'static str, width: f32) -> Self {
        // The tile font uses ASCII. Render the multiplication sign as x
        // so it does not become two replacement glyphs.
        let label = if label.contains('×') {
            std::borrow::Cow::Owned(label.replace('×', "x"))
        } else {
            std::borrow::Cow::Borrowed(label)
        };
        let measure = |s: &str| crate::platform::measure(s, 11., BOLD);
        let split = if measure(&label) > width {
            label.find(' ')
        } else {
            None
        };
        let fit = |s: &str| 11. * (width / measure(s)).min(1.);
        let sizes = if let Some(i) = split {
            [fit(&label[..i]), fit(&label[i + 1..])]
        } else {
            [fit(&label), 0.]
        };
        Self {
            label,
            split,
            sizes,
            diameter: None,
        }
    }

    fn height(&self) -> f32 {
        if self.split.is_some() { 27. } else { 17. }
    }

    fn draw(&self, g: &mut Canvas, b: Rect, color: Color) {
        let mut line = |s: &str, y: f32, size: f32| {
            g.center(b.cx(), y - size * 0.6, size, color, BOLD, s);
        };
        if let Some(i) = self.split {
            line(&self.label[..i], b.bottom() - 20., self.sizes[0]);
            line(&self.label[i + 1..], b.bottom() - 9., self.sizes[1]);
        } else {
            line(&self.label, b.bottom() - 10., self.sizes[0]);
        }
    }
}

#[derive(Default)]
struct CaptionEntry {
    key: Option<(Part, u32, u32)>,
    layout: Option<Caption>,
}

#[derive(Default)]
pub(super) struct Captions {
    slots: Vec<CaptionEntry>,
    #[cfg(test)]
    force_fresh: bool,
    #[cfg(test)]
    builds: usize,
    #[cfg(test)]
    hits: usize,
    #[cfg(test)]
    normalized_allocations: usize,
}

impl Captions {
    fn paint(
        &mut self,
        slot: usize,
        part: Part,
        width: f32,
        scale: f32,
        draw: impl FnOnce(&Caption),
    ) {
        let label = &*part.spec().label;
        let retain = slot < CAPTION_SLOTS && label.len() <= CAPTION_LABEL_LIMIT;
        #[cfg(test)]
        let retain = retain && !self.force_fresh;
        if !retain {
            let layout = Caption::for_part(part, width);
            #[cfg(test)]
            {
                self.builds += 1;
                self.normalized_allocations +=
                    usize::from(matches!(&layout.label, std::borrow::Cow::Owned(_)));
            }
            draw(&layout);
            return;
        }
        if self.slots.is_empty() {
            self.slots.resize_with(CAPTION_SLOTS, CaptionEntry::default);
        }
        let key = (part, width.to_bits(), scale.to_bits());
        let entry = &mut self.slots[slot];
        if entry.key != Some(key) {
            let layout = Caption::for_part(part, width);
            #[cfg(test)]
            {
                self.builds += 1;
                self.normalized_allocations +=
                    usize::from(matches!(&layout.label, std::borrow::Cow::Owned(_)));
            }
            entry.layout = Some(layout);
            entry.key = Some(key);
        } else {
            #[cfg(test)]
            {
                self.hits += 1;
            }
        }
        draw(entry.layout.as_ref().unwrap());
    }
}

// Wrap longer names at a space when possible. The tooltip still shows
// the full part title, including for imported hardware.
fn part_icon(
    g: &mut Canvas,
    b: Rect,
    p: Part,
    color: Color,
    hot: bool,
    time: f32,
    caption: &Caption,
) {
    let space = b.h - caption.height();
    // Imported icons already have transparent margins.
    let size = if p.spec().model.is_empty() {
        space - 9.
    } else {
        space - 2.
    };
    // Scale the picker artwork independently of stage and held-part icons.
    // Keep the preview above the caption even when the label wraps.
    let size = (size * 1.10).min(b.w * 0.77).min(space - 2.);
    let x = b.cx();
    let y = b.y + space * 0.5 + 1.;
    if !g.f.thumbnails.push_preview(
        p,
        (x - size * 0.5) * g.scale,
        (y - size * 0.5) * g.scale,
        size * g.scale,
        g.f.vertices.len(),
        hot.then_some(time),
    ) {
        model::icon(g, p, x, y, size);
    }
    // Pack both marks against opposite corners without shrinking the model.
    let right = if let Some(kind) = crew_mark(p) {
        let (label, tint) = match kind {
            CrewMark::Command => ("CMD", MINT),
            CrewMark::Probe => ("PROBE", BLUE),
            CrewMark::Passenger => ("PAX", GOLD),
        };
        let width = crate::platform::measure(label, 10., MONO) + 5.;
        let mark = rect(b.right() - width - 3., b.y + 3., width, 15.);
        g.rounded(mark, 3., 0x20272dff);
        g.center(
            mark.cx(),
            mark.y + 2.,
            10.,
            if hot { WHITE } else { tint },
            MONO,
            label,
        );
        mark.x
    } else if let Some(prop) = p.spec().prop_installation() {
        let mark = rect(b.right() - 27., b.y + 3., 24., 15.);
        g.rounded(mark, 3., 0x20272dff);
        let ink = if hot { GOLD } else { STEEL };
        let hub = (mark.x + 7., mark.cy());
        for blade in 0..prop.blades {
            let angle = std::f32::consts::TAU * f32::from(blade) / f32::from(prop.blades);
            g.line(
                hub,
                (hub.0 + 5. * angle.sin(), hub.1 - 5. * angle.cos()),
                2.,
                ink,
            );
        }
        g.center(mark.x + 18., mark.y + 2., 10., ink, MONO, prop.blades);
        mark.x
    } else if matches!(p.spec().profile, Profile::Engine { .. }) && p.spec().model.is_empty() {
        let mark = rect(b.right() - 27., b.y + 3., 24., 15.);
        nozzle_mark(g, mark, p, hot);
        mark.x
    } else {
        b.right() - 1.
    };
    if let Some((text, natural)) = &caption.diameter {
        paint_left_badge(g, b, right, text.as_str(), *natural, hot);
    }
    if config::editable(p) {
        adjustable_mark(g, b.right() - 17., b.bottom() - caption.height() - 14., hot);
    }
    caption.draw(g, b, color);
}

fn adjustable_mark(g: &mut Canvas, x: f32, y: f32, hot: bool) {
    let color = if hot { GOLD } else { MINT };
    g.rounded(rect(x, y, 15., 13.), 3., 0x10282cf3);
    for (dx, dy) in [(4., 4.), (9., 9.)] {
        g.fill(rect(x + 2., y + dy - 0.75, 11., 1.5), color);
        g.fill(rect(x + dx, y + dy - 2.25, 2., 4.5), color);
    }
}

fn paint_left_badge(g: &mut Canvas, b: Rect, right: f32, text: &str, natural: f32, hot: bool) {
    let width = natural.min(right - b.x - 9.);
    let size = 10. * width / natural;
    let mark = rect(b.x + 3., b.y + 3., width + 4., 15.);
    g.rounded(mark, 3., 0x101820db);
    g.txt(
        mark.x + 2.,
        mark.cy() - size * 0.6,
        size,
        if hot { GOLD } else { 0xc4d9eaff },
        BOLD,
        text,
    );
}

#[cfg(test)]
mod neutral_badge_tests {
    use super::*;
    use crate::{
        platform::{Frame, test_input},
        ui_scale::UiScale,
    };

    #[test]
    fn exact_badge_packet_for_inline_and_fallback_on_supported_viewports() {
        // Synthetic labels only. The same existing paint helper used by a
        // real tile is compared against the previous String-based layout.
        for (screen_w, screen_h) in [
            (390., 844.),
            (844., 390.),
            (768., 1024.),
            (1340., 850.),
            (1920., 1080.),
        ] {
            let mut input = test_input();
            input.width = screen_w;
            input.height = screen_h;
            for ui in [UiScale::MIN, UiScale::MAX] {
                for label in [
                    "A/B",
                    "123.45/67.89",
                    "abcdefghijklmnopqrstuvwx exact fallback ✓",
                ] {
                    let old = label.to_owned();
                    let new = BadgeText::format(format_args!("{label}"));
                    assert_eq!(new.as_str(), old);
                    let natural = crate::platform::measure(&old, 10., BOLD);
                    assert_eq!(
                        crate::platform::measure(new.as_str(), 10., BOLD).to_bits(),
                        natural.to_bits()
                    );
                    for hot in [false, true] {
                        let mut expected = Frame::default();
                        let mut actual = Frame::default();
                        let mut a = Canvas::scaled(&mut actual, &input, ui);
                        let mut e = Canvas::scaled(&mut expected, &input, ui);
                        let b = Grid::new(a.h, 500).tile(0);
                        let right = b.right() - 26.;
                        // Prior exact layout formula, with heap text.
                        let width = natural.min(right - b.x - 9.);
                        let size = 10. * width / natural;
                        let mark = rect(b.x + 3., b.y + 3., width + 4., 15.);
                        let color = if hot { GOLD } else { 0xc4d9eaff };
                        e.rounded(mark, 3., 0x101820db);
                        e.txt(mark.x + 2., mark.cy() - size * 0.6, size, color, BOLD, &old);
                        paint_left_badge(&mut a, b, right, new.as_str(), natural, hot);
                        let factor = a.scale;
                        assert_eq!(actual.texts.len(), expected.texts.len());
                        let t = &actual.texts[0];
                        let previous = &expected.texts[0];
                        assert_eq!(t.text, previous.text);
                        assert_eq!(
                            [t.x, t.y, t.size].map(f32::to_bits),
                            [previous.x, previous.y, previous.size].map(f32::to_bits)
                        );
                        assert_eq!((t.color, t.font), (previous.color, previous.font));
                        assert_eq!(actual.vertices.len(), expected.vertices.len());
                        for (av, ev) in actual.vertices.iter().zip(&expected.vertices) {
                            assert_eq!(
                                [av.x, av.y].map(f32::to_bits),
                                [ev.x, ev.y].map(f32::to_bits)
                            );
                            assert_eq!(av.color, ev.color);
                        }
                        assert!(t.size.is_finite() && t.size > 0.);
                        let end = t.x / factor
                            + crate::platform::measure(&t.text, t.size, t.font) / factor;
                        assert!(t.x / factor >= b.x && end + 1. < right);
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CrewMark {
    Command,
    Probe,
    Passenger,
}

fn crew_mark(part: Part) -> Option<CrewMark> {
    let spec = part.spec();
    if spec.probe {
        Some(CrewMark::Probe)
    } else if spec.cabin && spec.crew > 0 {
        Some(CrewMark::Passenger)
    } else if part.command() && spec.crew > 0 {
        Some(CrewMark::Command)
    } else {
        None
    }
}

// The end view uses the same nozzle centers as the installed engine. Keep
// the count visible even on small tiles where individual dots are tiny.
fn nozzle_points(part: Part) -> impl ExactSizeIterator<Item = (f32, f32)> {
    let nozzles = part.spec().nozzles();
    let scale = if nozzles.offset > 0. {
        5. / nozzles.offset
    } else {
        0.
    };
    nozzles.centers().map(move |[x, z]| (x * scale, z * scale))
}

fn nozzle_mark(g: &mut Canvas, mark: Rect, part: Part, hot: bool) {
    g.rounded(mark, 3., 0x20272dff);
    let color = if hot { GOLD } else { STEEL };
    let points = nozzle_points(part);
    let count = points.len();
    for (x, z) in points {
        g.circle(mark.x + 8. + x, mark.cy() + z, 1.35, color);
    }
    g.center(mark.x + 19., mark.y + 2., 10., color, MONO, count);
}

fn name_bytes(text: &str) -> impl Iterator<Item = u8> + Clone + '_ {
    let bytes = text.as_bytes();
    bytes.iter().enumerate().filter_map(move |(i, &b)| {
        // An x between a count and a name is the ASCII form of ×. Keep x
        // in names such as X200 and Phoenix.
        if b.eq_ignore_ascii_case(&b'x') {
            let before = bytes[..i].iter().rev().find(|c| !c.is_ascii_whitespace());
            let after = bytes[i + 1..].iter().find(|c| !c.is_ascii_whitespace());
            if before.is_some_and(u8::is_ascii_digit) && after.is_none_or(u8::is_ascii_alphanumeric)
            {
                return None;
            }
        }
        b.is_ascii_alphanumeric().then(|| b.to_ascii_lowercase())
    })
}

// Normalize once per filter rebuild. Names are scanned without allocating
// strings for each tile. A punctuation-only query must not match everything.
struct NameQuery {
    bytes: [u8; files::MAX_NAME_CHARS],
    len: usize,
    empty: bool,
}

impl NameQuery {
    fn new(query: &str) -> Self {
        let mut result = Self {
            bytes: [0; files::MAX_NAME_CHARS],
            len: 0,
            empty: query.is_empty(),
        };
        for byte in name_bytes(query) {
            if result.len == result.bytes.len() {
                result.len = 0;
                return result;
            }
            result.bytes[result.len] = byte;
            result.len += 1;
        }
        result
    }

    // A search for a ramjet must not offer incompatible scramjet ducts
    // just because the family names overlap. Apply to both lookup paths.
    fn compatible(&self, part: Part) -> bool {
        !self.bytes[..self.len].starts_with(b"ramjet")
            || part.spec().air_class() != Some(craft::AirClass::Scramjet)
    }

    fn in_name(&self, name: &str) -> bool {
        if self.len == 0 {
            return self.empty;
        }
        let needle = &self.bytes[..self.len];
        let mut bytes = name_bytes(name);
        while let Some(first) = bytes.next() {
            if first == needle[0]
                && bytes
                    .clone()
                    .take(self.len - 1)
                    .eq(needle[1..].iter().copied())
            {
                return true;
            }
        }
        false
    }
}

fn matches_name(part: Part, query: &NameQuery) -> bool {
    query.compatible(part)
        && SearchIndex::fields(part)
            .into_iter()
            .any(|field| query.in_name(field))
}

// Normalize each immutable field once using the same rules as the live
// scan. Keep separate boundaries so a query cannot span two fields.
const SEARCH_INDEX_MIN: usize = 256;
const SEARCH_INDEX_BUDGET: usize = 4 << 20;

struct SearchEntry {
    category: PartCategory,
    offsets: [u32; 5],
}

struct SearchIndex {
    text: String,
    entries: Vec<SearchEntry>,
}

impl SearchIndex {
    fn fields(part: Part) -> [&'static str; 4] {
        let spec = part.spec();
        [
            &spec.title,
            &spec.label,
            if matches!(spec.profile, craft::Profile::Engine { .. }) {
                &spec.name
            } else if part.chute() {
                // Ringsail names omit "chute". This also matches both singular forms.
                "parachutes"
            } else {
                ""
            },
            match spec.prop_installation() {
                Some(prop) if prop.tractor => "Nose tractor piston propeller",
                Some(_) => "Aft pusher propeller",
                None if spec.intake_kg_s > 0. => match spec.air_class() {
                    Some(craft::AirClass::Ramjet) => "Ramjet inlet",
                    Some(craft::AirClass::Scramjet) => "Scramjet inlet",
                    _ => "Turbine intake inlet",
                },
                None => "",
            },
        ]
    }

    fn build(parts: &[Part], budget: usize) -> Option<Self> {
        let mut remaining = budget.checked_sub(
            parts
                .len()
                .checked_mul(std::mem::size_of::<SearchEntry>())?,
        )?;
        let initial_remaining = remaining;
        for &part in parts {
            for field in Self::fields(part) {
                remaining = remaining.checked_sub(field.len())?;
            }
        }
        let bytes = initial_remaining - remaining;
        let mut text = String::new();
        text.try_reserve_exact(bytes).ok()?;
        let mut entries = Vec::new();
        entries.try_reserve_exact(parts.len()).ok()?;
        for &part in parts {
            let mut offsets = [0; 5];
            offsets[0] = text.len().try_into().ok()?;
            for (i, field) in Self::fields(part).into_iter().enumerate() {
                text.extend(name_bytes(field).map(char::from));
                offsets[i + 1] = text.len().try_into().ok()?;
            }
            entries.push(SearchEntry {
                category: part.category(),
                offsets,
            });
        }
        if text.capacity().checked_add(
            entries
                .capacity()
                .checked_mul(std::mem::size_of::<SearchEntry>())?,
        )? > budget
        {
            return None;
        }
        Some(Self { text, entries })
    }

    fn append_matches(
        &self,
        parts: &[Part],
        category: Category,
        query: &NameQuery,
        out: &mut Vec<Part>,
    ) {
        debug_assert_eq!(self.entries.len(), parts.len());
        if !query.empty && query.len == 0 {
            return;
        }
        let needle = std::str::from_utf8(&query.bytes[..query.len]).expect("ASCII name query");
        out.extend(
            parts
                .iter()
                .copied()
                .zip(&self.entries)
                .filter_map(|(part, entry)| {
                    if category != Category::All && category != Category::Group(entry.category) {
                        return None;
                    }
                    if !query.compatible(part) {
                        return None;
                    }
                    let [a, b, c, d, e] = entry.offsets.map(|v| v as usize);
                    (query.empty
                        || self.text[a..b].contains(needle)
                        || self.text[b..c].contains(needle)
                        || self.text[c..d].contains(needle)
                        || self.text[d..e].contains(needle))
                    .then_some(part)
                }),
        );
    }

    fn canonical(parts: &[Part]) -> Option<&'static Self> {
        if parts.len() < SEARCH_INDEX_MIN || !std::ptr::eq(parts, craft::parts()) {
            return None;
        }
        static INDEX: std::sync::OnceLock<Option<SearchIndex>> = std::sync::OnceLock::new();
        INDEX
            .get_or_init(|| Self::build(parts, SEARCH_INDEX_BUDGET))
            .as_ref()
    }
}

// A catalogue query is accepted once, but its result is drawn on every
// idle, pointer and scrolling frame. Retain only the last exact ordered
// selection of the immutable process snapshot. Query/category changes
// rebuild with the exact predicate (packed metadata only for large canonical
// snapshots); arbitrary input slices always use the original scan, even if
// their address or length happens to match.
#[derive(Default)]
pub(super) struct FilterCache {
    canonical: bool,
    category: Category,
    query: String,
    matches: Vec<Part>,
    sections: Sections,
    #[cfg(test)]
    force_original: bool,
    #[cfg(test)]
    indexed_rebuilds: usize,
    #[cfg(test)]
    rebuilds: usize,
}

impl FilterCache {
    fn select<'a>(&'a mut self, parts: &'a [Part], category: Category, query: &str) -> &'a [Part] {
        if category == Category::All && query.is_empty() {
            return parts;
        }
        let canonical = std::ptr::eq(parts, craft::parts());
        if !canonical || !self.canonical || self.category != category || self.query != query {
            let needle = NameQuery::new(query);
            self.matches.clear();
            let use_index = canonical && !query.is_empty();
            #[cfg(test)]
            let use_index = use_index && !self.force_original;
            let index = use_index.then(|| SearchIndex::canonical(parts)).flatten();
            if let Some(index) = index {
                index.append_matches(parts, category, &needle, &mut self.matches);
                #[cfg(test)]
                {
                    self.indexed_rebuilds += 1;
                }
            } else {
                self.matches.extend(
                    parts
                        .iter()
                        .copied()
                        .filter(|&p| category.includes(p) && matches_name(p, &needle)),
                );
            }
            if canonical && category != All && query.is_empty() {
                self.sections = Sections::build(&self.matches, category);
            }
            self.query.clear();
            self.query.push_str(query);
            self.category = category;
            self.canonical = canonical;
            #[cfg(test)]
            {
                self.rebuilds += 1;
            }
        }
        &self.matches
    }
}

impl Editor {
    pub(crate) fn filter_parts(&mut self, query: &str) -> Result<(), &'static str> {
        let query = query.trim();
        if query.chars().count() > files::MAX_NAME_CHARS
            || !query
                .chars()
                .all(|c| (' '..='~').contains(&c) || matches!(c, '×' | '·'))
        {
            return Err("Use at most 48 printable ASCII characters, × or · for the part search");
        }
        self.part_query = query.to_owned();
        self.category = Category::All;
        self.catalogue_scroll = Scroll::default();
        Ok(())
    }

    fn hold_catalogue_part(&mut self, p: Part) -> Result<(), &'static str> {
        let (craft, id) = self.craft.loose_part(p)?;
        self.tools.tool = Tool::Place;
        self.grip = Some(Grip::new(Source::New(p), craft, id, self.view));
        Ok(())
    }

    pub(crate) fn capture_placement(
        &mut self,
        label: &str,
        copies: u8,
    ) -> Result<(), &'static str> {
        if !craft::SYMMETRY.contains(&copies) {
            return Err("Expected symmetry count 1, 2, 3, 4, 6 or 8");
        }
        let &part = craft::parts()
            .iter()
            .find(|p| p.spec().label.eq_ignore_ascii_case(label))
            .ok_or("Expected a catalogue part label")?;
        self.hold_catalogue_part(part)?;
        self.tools.grab_ring(copies, false);
        Ok(())
    }

    pub(crate) fn capture_category(&mut self, name: &str) -> Result<(), &'static str> {
        self.category = Category::tabs(craft::parts())
            .find(|tab| tab.name().eq_ignore_ascii_case(name))
            .ok_or("Unknown or empty part category. Use the name shown in the assembly bay.")?;
        self.catalogue_scroll = Scroll::default();
        Ok(())
    }

    pub(super) fn catalogue(
        &mut self,
        g: &mut Canvas,
        parts: &[Part],
        time: f32,
    ) -> Option<(Part, f32)> {
        let r = bounds(g.h);
        let holding = self.grip.is_some();
        g.gradient(r, 0x40484fff, 0x272e34ff);
        g.fill(rect(0., r.y + 43., TAB_RAIL, r.h - 43.), 0x1c2126ff);
        g.fill(rect(r.right() - 2., r.y, 2., r.h), BLACK);
        let mut hint = None;
        let tabs = Category::tabs(parts).enumerate();
        for (i, category) in tabs.clone() {
            let b = tab(i);
            if g.clicked(b) {
                self.category = category;
                self.catalogue_scroll = Scroll::default();
            }
            if g.over(b) {
                hint = Some(category.name());
            }
        }
        for (i, category) in tabs {
            let b = tab(i);
            let selected = category == self.category;
            key(g, b, "", selected);
            if selected {
                g.fill(rect(b.x, b.y + 4., 3., b.h - 8.), MINT);
            }
            let color = if g.over(b) {
                GOLD
            } else if selected {
                MINT
            } else {
                WHITE
            };
            // Use the category ordinal (not the compacted rail index), to
            // disambiguate a rail whose set of available categories changes.
            let ordinal = Category::TABS.iter().position(|&c| c == category).unwrap();
            self.catalogue_chrome
                .draw(g, ordinal, b, color, |g| category.icon(g, b, color));
        }

        let category = self.category;
        let query = self.part_query.as_str();
        let automatic = self.auto_supports();
        let listing = self.catalogue_filter.listing(parts, category, query);
        let count = listing.count();
        let slots = listing.slots();
        let grid = Grid::new(g.h, slots);
        // Arrow keys remain assembly shortcuts while a part is selected or
        // an edit is active. This affordance never selects a catalogue tile.
        let keyboard = self.selected.is_none()
            && !holding
            && self.handle.is_none()
            && self.stage_drag.is_none()
            && self.part_window.is_none()
            && self.dialog.is_none();
        let first = self.catalogue_scroll.update(g, slots, &grid, keyboard);
        let head = rect(0., TOP, LEFT, 43.);
        g.gradient(head, 0x47525aff, 0x343a40ff);
        g.fill(rect(0., head.bottom(), LEFT, 1.), BLACK);
        let badge = rect(LEFT - 65., head.y + 9., 54., 25.);
        let find = rect(badge.x - 55., badge.y, 50., badge.h);
        let find_clicked = key(
            g,
            find,
            if query.is_empty() { "Find" } else { "Find *" },
            !query.is_empty(),
        );
        let name = self.category.name();
        let size = 16. * ((find.x - 22.) / crate::platform::measure(name, 16., BOLD)).min(1.);
        g.txt(14., head.cy() - size * 0.65, size, WHITE, BOLD, name);
        well(g, badge);
        g.center(
            badge.cx(),
            badge.y + 4.,
            13.,
            MINT,
            MONO,
            format_args!("{count:02}"),
        );

        // The scrollbar is outside the drop-to-delete area, even on a quick
        // click that begins and ends in a single frame.
        let discard =
            holding && !g.over(find) && g.over(grid.area) && self.catalogue_scroll.grab.is_none();
        let mut picked = None;
        let mut tooltip = None;
        let mut action = None;
        // Design tools are picked like hardware, but do not add phantom
        // mass, flight IDs or separators to the assembled vehicle.
        listing.page(g, &grid, first, |g, j, tile, b| {
            let hot = !holding && self.catalogue_scroll.grab.is_none() && g.over(b);
            let Tile::Hardware(p) = tile else {
                tile.draw_tool(g, b, hot, automatic);
                if hot {
                    hint = Some(tile.help());
                    if g.i.pressed {
                        action = Some(tile);
                    }
                }
                return;
            };
            let color = if hot { GOLD } else { WHITE };
            self.catalogue_chrome.draw(
                g,
                Category::TABS.len() + j * 2 + usize::from(hot),
                b,
                u32::from(hot),
                |g| tile_chrome(g, b, hot),
            );
            self.catalogue_captions
                .paint(j, p, b.w - 5., g.scale, |caption| {
                    part_icon(g, b, p, color, hot, time, caption);
                });
            if hot && g.i.pressed {
                picked = Some(p);
            }
            if hot && picked.is_none() {
                tooltip = Some((p, b.y));
                if config::editable(p) {
                    hint = Some(tile.help());
                }
            }
        });
        if count == 0 && !query.is_empty() {
            g.txt(
                52.,
                TOP + TOP_INSET + 10.,
                14.,
                WHITE,
                BOLD,
                "No matching parts",
            );
            g.txt(
                52.,
                TOP + TOP_INSET + 33.,
                12.,
                STEEL,
                NORMAL,
                "Use Find to change the filter.",
            );
        }
        if discard && g.pointer.place(g.i) {
            self.discard_held();
        }
        // A touch drag still owns the loose part until release. A tap
        // can arrive in one frame or finish a draft from an earlier frame.
        let tap = g.pointer.quick_tap();
        let first = match self.grip.as_ref().map(|grip| grip.source) {
            Some(Source::New(p)) if tap => Some(p),
            _ if !g.pointer.touch() || tap => picked,
            _ => None,
        };
        if let Some(tile) = action {
            match tile {
                Tile::Brace => self.open_struts(),
                Tile::Stand => self.open_supports(),
                Tile::Automatic => self.toggle_auto_supports(),
                Tile::Hardware(_) => unreachable!(),
            }
        } else if self.craft.is_empty()
            && let Some(p) = first.filter(|p| p.axial())
        {
            self.tools.tool = Tool::Place;
            match self
                .craft
                .placed(Source::New(p), craft::Placement::First, false)
            {
                Ok((craft, index)) => {
                    let report = craft.check();
                    let mut view = self.view;
                    view.tip = view.focus - floating::vec3(report.instances()[index].center());
                    self.commit_at(craft, report, Some(index), view);
                }
                Err(reason) => self.notify(reason),
            }
        } else if let Some(p) = picked
            && let Err(reason) = self.hold_catalogue_part(p)
        {
            self.notify(reason);
        }
        let help = rect(0., r.bottom() - HELP, LEFT, HELP);
        g.fill(help, if discard { 0x584027ff } else { 0x1c2126ff });
        let search_hint = if g.over(find) {
            Some(if holding {
                "Place or cancel the held part first"
            } else {
                "Find parts by name (Ctrl+F)"
            })
        } else {
            None
        };
        let scroll_hint =
            (keyboard && slots.div_ceil(COLUMNS) > grid.rows && g.over(grid.scrollbar()))
                .then_some("Ctrl+Shift+arrows: pages / ends");
        let filter = &self.part_query;
        let label = search_hint
            .or(scroll_hint)
            .or(hint)
            .or_else(|| self.balance.hint(g, &self.report))
            .unwrap_or_else(|| match self.grip.as_ref().map(|g| g.source) {
                Some(Source::Existing(_)) if g.pointer.touch() => "Drop here to delete",
                Some(Source::New(_)) if g.pointer.touch() => "Drop here to cancel",
                Some(Source::Existing(_)) => "Click here to delete",
                Some(Source::New(_)) => "Click here to cancel",
                None if !filter.is_empty() => filter,
                None if self.craft.is_empty() && g.pointer.touch() => "Tap or drag a stack part",
                None if self.craft.is_empty() => "Click a stack part to start",
                None if g.pointer.touch() => "Drag a part into the bay",
                None => "Adjustable parts",
            });
        if matches!(label, "Adjustable parts" | "Configure after placement") {
            let w = crate::platform::measure(label, 12., BOLD);
            adjustable_mark(g, help.cx() - w * 0.5 - 21., help.y + 7., false);
        }
        g.center(
            help.cx(),
            help.y + 7.,
            (12. * (help.w - 14.) / crate::platform::measure(label, 12., BOLD)).min(12.),
            if discard { AMBER } else { STEEL },
            BOLD,
            label,
        );
        if find_clicked && !holding {
            self.find_parts();
        }
        tooltip
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::tests::preview_frame;
    use crate::platform::{Frame, Input, test_input};
    use astral_explorers::craft::stock::{Core, Tank};

    fn press(e: &mut Editor, r: Rect) {
        let input = Input {
            mx: r.cx(),
            my: r.cy(),
            pressed: true,
            released: true,
            ..test_input()
        };
        e.draw(&mut Canvas::new(&mut Frame::default(), &input), 0.);
    }

    fn draw_list(e: &mut Editor, parts: &[Part], input: &Input) -> Option<Part> {
        let mut frame = Frame::default();
        e.catalogue(&mut Canvas::new(&mut frame, input), parts, 0.)
            .map(|(part, _)| part)
    }

    #[test]
    fn structural_search_starts_a_two_point_strut() {
        let mut e = Editor::default();
        e.filter_parts("strut").unwrap();
        e.category = Group(Structural);
        let b = tile(test_input().height, 0);
        draw_list(
            &mut e,
            craft::parts(),
            &Input {
                mx: b.cx(),
                my: b.cy(),
                pressed: true,
                ..test_input()
            },
        );
        assert!(e.struts.is_some() && e.grip.is_none());
    }

    #[test]
    fn diameter_uses_the_body_or_mount_and_both_adapter_ends() {
        for (part, label) in [
            (Part::FriendshipCommand, "1.905m"),
            (Tank, "1.25m"),
            (Part::SIC, "10.06m"),
            (Part::FiveF1, "10.06m"),
            (Part::Rutherford, "0.3m"),
            (Part::CaravanTurboprop, "0.9m"),
            (Part::WrenProp, "1.3m"),
            (Part::WrenProp180, "1.3m"),
            (Part::WrenCabin, "1.3m"),
            (Part::SICCollar, "10.06m"),
            (Part::SIITaper, "6.614/10.06m"),
            (Part::P120C, "3.4m"),
            (Part::DoveFrontCabin, "1.9m"),
            (Part::DockingRing, "1.6m"),
        ] {
            assert_eq!(diameter_label(part).as_deref(), Some(label), "{part:?}");
        }
        for part in [
            Part::Radial,
            Part::R4D,
            Part::Solar,
            Part::Fin,
            Part::EagleLandingGear,
            Part::from_code(750).unwrap(),
        ] {
            assert!(diameter_label(part).is_none(), "{part:?}");
        }
    }

    #[test]
    fn diameter_fits_the_upper_left_corner_beside_the_other_badges() {
        use crate::ui_scale::UiScale;
        let input = test_input();
        for scale in [UiScale::MIN, UiScale::MAX] {
            for &p in craft::parts() {
                let Some(label) = diameter_label(p) else {
                    continue;
                };
                for hot in [false, true] {
                    let mut f = Frame::default();
                    let mut g = Canvas::scaled(&mut f, &input, scale);
                    let b = tile(g.h, 0);
                    let factor = g.scale;
                    let caption = Caption::for_part(p, b.w - 5.);
                    part_icon(&mut g, b, p, WHITE, hot, 0.75, &caption);
                    let badge = f.texts.iter().find(|t| t.text == label.as_str()).unwrap();
                    let left = badge.x / factor;
                    let top = badge.y / factor;
                    assert!((b.x..b.x + 7.).contains(&left) && (b.y..b.y + 9.).contains(&top));
                    let end = left
                        + crate::platform::measure(&badge.text, badge.size, badge.font) / factor;
                    let right = if matches!(p.spec().profile, Profile::Engine { .. })
                        && p.spec().model.is_empty()
                    {
                        b.right() - 27.
                    } else {
                        f.texts
                            .iter()
                            .filter(|t| t.text != label.as_str() && t.y / factor < b.y + 16.)
                            .map(|t| t.x / factor)
                            .fold(b.right(), f32::min)
                    };
                    assert!(
                        end + 1. < right,
                        "{p:?} ends at {end}, next item starts at {right}"
                    );
                }
            }
        }
    }

    #[test]
    fn crew_badges_distinguish_command_and_passengers_without_changing_selection() {
        use crate::ui_scale::UiScale;
        let named = |name: &str| {
            craft::parts()
                .iter()
                .copied()
                .find(|p| p.spec().name.as_ref() == name)
                .unwrap()
        };
        let command = named("DoveFrontCabin");
        let passenger = named("DovePassengerCabin");
        let probe = named("MarCOCore");
        assert_eq!(crew_mark(command), Some(CrewMark::Command));
        assert_eq!(crew_mark(passenger), Some(CrewMark::Passenger));
        assert_eq!(crew_mark(probe), Some(CrewMark::Probe));
        assert_eq!(crew_mark(Tank), None);

        for scale in [UiScale::MIN, UiScale::MAX] {
            for (part, badge) in [(command, "CMD"), (passenger, "PAX"), (probe, "PROBE")] {
                let input = test_input();
                let mut frame = Frame::default();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                let b = tile(g.h, 0);
                let factor = g.scale;
                let caption = Caption::for_part(part, b.w - 5.);
                part_icon(&mut g, b, part, WHITE, false, 0., &caption);
                let mark = frame.texts.iter().find(|t| t.text == badge).unwrap();
                assert!(mark.x >= b.x * factor && mark.x + mark.size < b.right() * factor);
                assert!(mark.y >= b.y * factor && mark.y + mark.size < b.bottom() * factor);
            }
            let mut editor = Editor::default();
            editor.filter_parts("Dove").unwrap();
            for (index, part) in [command, passenger].into_iter().enumerate() {
                let mut frame = Frame::default();
                let input = test_input();
                let g = Canvas::scaled(&mut frame, &input, scale);
                let b = tile(g.h, index);
                let click = Input {
                    mx: b.cx() * g.scale,
                    my: b.cy() * g.scale,
                    pressed: true,
                    ..test_input()
                };
                let mut frame = Frame::default();
                editor.catalogue(
                    &mut Canvas::scaled(&mut frame, &click, scale),
                    craft::parts(),
                    0.,
                );
                assert_eq!(
                    editor.grip.as_ref().map(|g| g.source),
                    Some(Source::New(part))
                );
                editor.grip = None;
            }
        }
    }

    #[test]
    fn find_matches_short_names_and_preserves_catalogue_order_within_a_category() {
        use astral_explorers::craft::stock::Split;
        let parts = [Core, Split, Tank];
        let mut editor = Editor::default();
        editor.filter_parts("  DEC.  ").unwrap();
        let b = tile(test_input().height, 0);
        let input = Input {
            mx: b.cx(),
            my: b.cy(),
            ..test_input()
        };
        assert_eq!(draw_list(&mut editor, &parts, &input), Some(Split));
        editor.filter_parts("tank").unwrap();
        assert_eq!(draw_list(&mut editor, &parts, &input), Some(Core));
        let next = tile(input.height, 1);
        assert_eq!(
            draw_list(
                &mut editor,
                &parts,
                &Input {
                    mx: next.cx(),
                    ..input
                }
            ),
            Some(Tank)
        );
        editor.capture_category("Electrical").unwrap();
        assert_eq!(draw_list(&mut editor, &parts, &input), None);
        assert_eq!(editor.part_query, "tank");
    }

    #[test]
    fn wren_search_finds_propellers_by_layout_and_the_cabin_as_a_cockpit() {
        let parts = craft::parts();
        let mut cache = FilterCache::default();
        let tractors = [Part::WrenProp, Part::WrenProp180];
        for query in ["Wren", "wren prop", "nose tractor", "piston"] {
            let engines = cache.select(parts, Group(Engines), query);
            assert!(engines.starts_with(&tractors), "{query} {engines:?}");
        }
        let pushers = cache.select(parts, Group(Engines), "aft pusher");
        assert!(pushers.starts_with(&[Part::CaravanTurboprop]));
        assert!(!pushers.iter().any(|p| tractors.contains(p)));
        let props = cache.select(parts, Group(Engines), "propeller");
        assert!(
            props.contains(&Part::CaravanTurboprop) && tractors.iter().all(|p| props.contains(p))
        );
        for query in ["Wren cabin", "cockpit"] {
            assert!(
                cache
                    .select(parts, Group(Pods), query)
                    .contains(&Part::WrenCabin)
            );
        }
        assert_eq!(crew_mark(Part::WrenCabin), Some(CrewMark::Command));
    }

    #[test]
    fn parachute_search_finds_the_stack_and_side_packs_in_utility() {
        let mut cache = FilterCache::default();
        let parts = craft::parts();
        let packs = [
            Part::from_code(755).unwrap(),
            Part::from_code(452).unwrap(),
            Part::from_code(756).unwrap(),
            Part::Parachute,
            Part::SideChute,
        ];
        // Local catalogues can append additional recovery packs.
        for query in ["parachute", "chute", "Chutes", "parachutes"] {
            for category in [All, Group(Utility)] {
                let found = cache.select(parts, category, query);
                assert!(
                    found.starts_with(&packs),
                    "{query} in {category:?}: {found:?}"
                );
            }
            assert!(cache.select(parts, Group(Pods), query).is_empty());
        }
        let ringsails = cache.select(parts, All, "ringsail");
        assert!(ringsails.starts_with(&packs[..3]));
    }

    #[test]
    fn engine_family_search_includes_packs_and_vacuum_variants() {
        for (query, names) in [
            ("merLIN", vec!["Merlin", "NineMerlin", "MerlinVac"]),
            (
                "Rutherford",
                vec!["Rutherford", "NineRutherford", "RutherfordVac"],
            ),
            ("rl10", vec!["RL10", "TwinRL10"]),
        ] {
            let query = NameQuery::new(query);
            let found: Vec<_> = craft::parts()
                .iter()
                .copied()
                .filter(|&part| matches_name(part, &query))
                .map(|part| part.spec().name.as_ref())
                .collect();
            assert_eq!(found, names);
        }
    }

    #[test]
    fn printed_multipliers_and_ascii_searches_agree() {
        let full = craft::parts();
        let mut cache = FilterCache::default();
        let mut editor = Editor::default();
        for part in [
            Part::FiveF1,
            Part::FiveJ2,
            Part::NineRutherford,
            Part::NineMerlin,
            Part::TwinRL10,
        ] {
            let label = &part.spec().label;
            assert!(label.contains('×'));
            editor.filter_parts(label).unwrap();
            let printed = cache.select(full, Category::All, label).to_vec();
            assert!(printed.contains(&part), "{label}");
            for query in [label.replace('×', "x"), label.replace('×', " ")] {
                editor.filter_parts(&query).unwrap();
                assert_eq!(cache.select(full, Category::All, &query), printed);
            }
        }
        assert!(NameQuery::new("5xF1").in_name("5 × F-1"));
        assert!(NameQuery::new("5 x").in_name("5 × F-1"));
        assert!(NameQuery::new("F-1 x5").in_name("F-1 ×5"));
        assert!(NameQuery::new("X200").in_name("X200"));
        assert!(NameQuery::new("Dove · cabin").in_name("Dove · cabin"));
        editor.filter_parts("Dove · cabin").unwrap();
        for query in ["Fé", "F🚀", "F\n1", &"×".repeat(files::MAX_NAME_CHARS + 1)] {
            assert!(editor.filter_parts(query).is_err(), "{query:?}");
        }
    }

    #[test]
    fn hardware_names_ignore_spacing_and_punctuation() {
        let full = craft::parts();
        let mut cache = FilterCache::default();
        for (variants, expected) in [
            (["F-1", "f 1", "F1"], "F1"),
            (["R-4D", "r 4 d", "R4D"], "R4D"),
            (["RL10", "rl-10", "RL 10"], "RL10"),
            (["MarCO", "mar co", "MAR-CO"], "MarCOCore"),
        ] {
            let first = cache.select(full, Category::All, variants[0]).to_vec();
            assert!(first.iter().any(|p| p.spec().name.as_ref() == expected));
            for query in &variants[1..] {
                assert_eq!(cache.select(full, Category::All, query), first);
                let builds = cache.rebuilds;
                assert_eq!(cache.select(full, Category::All, query), first);
                assert_eq!(cache.rebuilds, builds);
            }
        }
        for query in ["-", " / . ", "___"] {
            assert!(cache.select(full, Category::All, query).is_empty());
        }
        assert_eq!(cache.select(full, Category::All, "").len(), full.len());
        assert!(!matches_name(Part::F1, &NameQuery::new("kerosene")));
        assert!(!NameQuery::new(&"a".repeat(files::MAX_NAME_CHARS + 1)).in_name("aaa"));
    }

    #[test]
    fn engine_tile_marks_use_installed_nozzle_centers() {
        let part = |name| {
            craft::parts()
                .iter()
                .copied()
                .find(|p| p.spec().name.as_ref() == name)
                .unwrap()
        };
        assert_eq!(
            nozzle_points(part("Merlin")).collect::<Vec<_>>(),
            [(0., 0.)]
        );
        let twin: Vec<_> = nozzle_points(part("TwinRL10")).collect();
        assert_eq!(twin.len(), 2);
        assert!((twin[0].0 - twin[1].0).abs() < 1e-5);
        assert!((twin[0].1 + twin[1].1).abs() < 1e-5);
        let nine: Vec<_> = nozzle_points(part("NineMerlin")).collect();
        assert_eq!(nine.len(), 9);
        assert_eq!(nine[8], (0., 0.));
        for (x, z) in &nine[..8] {
            assert!((x.hypot(*z) - 5.).abs() < 1e-5);
        }
    }

    #[test]
    fn wheel_moves_one_row_and_clicks_follow_the_shown_part() {
        let mut e = Editor::default();
        e.replace(Craft::empty());
        let mut parts = [Tank; 40];
        parts[3] = Core;
        let b = tile(test_input().height, 0);
        let mut input = Input {
            mx: b.cx(),
            my: b.cy(),
            scroll: -1.,
            ..test_input()
        };
        assert_eq!(draw_list(&mut e, &parts, &input), Some(Core));
        assert!(e.craft.is_empty());
        input.scroll = 0.;
        input.pressed = true;
        draw_list(&mut e, &parts, &input);
        assert_eq!(e.craft.part(0), Some(Core));
        assert!(e.grip.is_none());
    }

    #[test]
    fn scroll_stops_at_partial_last_row_and_clamps_after_a_resize() {
        let mut e = Editor::default();
        let mut parts = [Tank; 40];
        parts[39] = Core;
        let mut input = test_input();
        let grid = Grid::new(input.height, parts.len());
        let b = grid.tile((grid.rows - 1) * COLUMNS);
        input.my = b.cy();
        input.mx = LEFT + 20.;
        input.scroll = -100.;
        draw_list(&mut e, &parts, &input);
        assert_eq!(e.catalogue_scroll.row, 0.);
        input.mx = b.cx();
        assert_eq!(draw_list(&mut e, &parts, &input), Some(Core));
        input.mx = tile(input.height, 1).cx();
        assert_eq!(draw_list(&mut e, &parts, &input), None);
        input.height = 1458.;
        draw_list(&mut e, &parts, &input);
        assert_eq!(e.catalogue_scroll.row, 0.);
    }

    #[test]
    fn dragging_the_scrollbar_cannot_discard_a_part() {
        let mut e = Editor::default();
        let craft = e.craft.clone();
        e.pick_up(8, false, false);
        let mut input = Input {
            mx: LEFT - 8.,
            my: TOP + TOP_INSET + 6.,
            pressed: true,
            down: true,
            ..test_input()
        };
        let parts = [Tank; 61];
        draw_list(&mut e, &parts, &input);
        assert!(e.catalogue_scroll.grab.is_some());
        input.pressed = false;
        input.my = input.height;
        input.down = false;
        input.released = true;
        draw_list(&mut e, &parts, &input);
        assert!(e.catalogue_scroll.grab.is_none());
        assert_eq!(
            e.catalogue_scroll.row as usize,
            parts.len().div_ceil(COLUMNS) - Grid::new(input.height, parts.len()).rows
        );
        assert!(e.grip.is_some());
        assert_eq!(e.craft, craft);
        assert!(e.undo.is_empty());
    }

    #[test]
    fn filters_change_the_pickable_tiles_and_keep_the_held_part() {
        let mut e = Editor::default();
        let original = e.craft.clone();
        e.catalogue_scroll.row = 1.;
        press(&mut e, tab(2));
        assert_eq!(e.catalogue_scroll.row, 0.);
        assert!(e.category == Group(FuelTanks));
        press(&mut e, tile(test_input().height, 1));
        press(&mut e, tab(0));
        assert!(e.category == Category::All);
        assert_eq!(e.grip.unwrap().source, Source::New(Part::SII));
        assert_eq!(e.craft, original);
    }

    #[test]
    fn stock_parts_follow_their_primary_function() {
        use astral_explorers::craft::stock::*;
        for (category, parts) in [
            (Pods, &[Capsule, Probe][..]),
            (FuelTanks, &[Tank, Core]),
            (Engines, &[Engine, Main, Booster]),
            (Control, &[Jet, Wheel]),
            (Structural, &[Adapter]),
            (Coupling, &[Split, Radial]),
            (Ground, &[Gear]),
            (Electrical, &[Battery, Generator, Solar]),
            (Utility, &[Cabin, Parachute, SideChute]),
        ] {
            for &part in parts {
                assert_eq!(part.category(), category, "{}", part.spec().title);
            }
        }
    }

    #[test]
    fn category_clicks_filter_tiles_and_skip_empty_groups() {
        use astral_explorers::craft::stock::{Battery, Jet, Parachute, Solar, Wheel};
        let parts = [Jet, Solar, Wheel, Parachute, Battery];
        let mut editor = Editor::default();
        assert!(Category::tabs(&parts).eq([
            All,
            Group(Control),
            Group(Electrical),
            Group(Utility)
        ]));
        for (i, name, expected) in [
            (1, "Command and Control", &[Jet, Wheel][..]),
            (2, "Electrical", &[Solar, Battery]),
            (3, "Utility", &[Parachute]),
            (0, "All parts", &parts),
        ] {
            let button = tab(i);
            let mut input = Input {
                mx: button.cx(),
                my: button.cy(),
                pressed: true,
                ..test_input()
            };
            let mut frame = Frame::default();
            editor.catalogue(&mut Canvas::new(&mut frame, &input), &parts, 0.);
            assert_eq!(editor.category.name(), name);
            let title = frame.texts.iter().find(|t| t.text == name).unwrap();
            assert!(title.x + crate::platform::measure(name, title.size, BOLD) < LEFT - 65.);
            assert!(
                frame
                    .texts
                    .iter()
                    .any(|t| t.text == format!("{:02}", expected.len()))
            );
            input.pressed = false;
            for j in 0..=expected.len() {
                let b = tile(input.height, j);
                input.mx = b.cx();
                input.my = b.cy();
                assert_eq!(
                    draw_list(&mut editor, &parts, &input),
                    expected.get(j).copied()
                );
            }
        }
    }

    #[test]
    fn short_lists_use_the_scrollbar_gutter_for_drawing_and_picking() {
        let mut editor = Editor::default();
        let mut input = test_input();
        let full = Grid::new(input.height, craft::parts().len());
        let capacity = full.rows * COLUMNS;
        let wide = Grid::new(input.height, capacity).tile(COLUMNS - 1);
        let narrow = Grid::new(input.height, capacity + 1).tile(COLUMNS - 1);
        assert!(narrow.right() < LEFT - SCROLLBAR);
        assert_eq!(wide.right(), LEFT - 5.);
        input.mx = wide.right() - 2.;
        input.my = wide.cy();
        let mut parts = vec![Tank; capacity + 1];
        parts[COLUMNS - 1] = Core;
        assert_eq!(draw_list(&mut editor, &parts, &input), None);
        assert_eq!(
            draw_list(&mut editor, &parts[..capacity], &input),
            Some(Core)
        );
    }

    #[test]
    fn the_last_full_row_clears_the_controls_and_each_part_has_one_category() {
        for h in [850., 1020., 1458.] {
            let grid = Grid::new(h, craft::parts().len());
            let last = grid.tile(grid.rows * COLUMNS - 1);
            assert!(last.bottom() <= bounds(h).bottom() - 30.);
            assert!(last.right() < LEFT);
            assert!(tab(Category::TABS.len() - 1).bottom() <= bounds(h).bottom() - HELP);
        }
        for &p in craft::parts() {
            assert_eq!(
                Category::TABS[1..]
                    .iter()
                    .filter(|tab| tab.includes(p))
                    .count(),
                1
            );
        }
    }

    #[test]
    fn only_the_hovered_catalogue_tile_rotates_and_resets_on_exit() {
        use astral_explorers::render::THUMBNAIL_BYTES;
        for mut e in [Editor::default(), Editor::plane_bench()] {
            let mut frame = Frame::default();
            let mut input = test_input();
            let original = e.craft.clone();
            preview_frame(&mut e, &mut frame, &input, 0.);
            let original_pages = frame.thumbnails.pixels.clone();
            let revision = frame.thumbnails.revision;
            let first = frame.thumbnails.draws[0];
            let bytes = first.page as usize * THUMBNAIL_BYTES;
            let b = tile(input.height, 0);
            assert!(first.x >= b.x && first.x + first.size <= b.right());
            assert!(first.size >= b.w * 0.75);
            assert!(first.y >= b.y && first.y + first.size <= b.bottom() - 17.);
            input.mx = b.cx();
            input.my = b.cy();
            preview_frame(&mut e, &mut frame, &input, 1.);
            assert_eq!(frame.thumbnails.pixels, original_pages);
            assert_eq!(frame.thumbnails.revision, revision);
            preview_frame(&mut e, &mut frame, &input, 2.);
            let moving = &frame.thumbnails.pixels;
            assert_ne!(
                &moving[bytes..bytes + THUMBNAIL_BYTES],
                &original_pages[bytes..bytes + THUMBNAIL_BYTES]
            );
            assert_eq!(&moving[..bytes], &original_pages[..bytes]);
            assert_eq!(
                &moving[bytes + THUMBNAIL_BYTES..],
                &original_pages[bytes + THUMBNAIL_BYTES..]
            );
            let revision = frame.thumbnails.revision;
            preview_frame(&mut e, &mut frame, &input, 2.01);
            assert_eq!(frame.thumbnails.revision, revision);
            input.mx = 0.;
            input.my = 0.;
            preview_frame(&mut e, &mut frame, &input, 2.1);
            assert_eq!(frame.thumbnails.pixels, original_pages);
            assert_eq!(e.craft, original);
        }
    }

    #[test]
    #[ignore = "CPU timing diagnostic; run in isolation"]
    fn catalogue_preview_cpu_cost() {
        use std::time::Instant;
        let mut e = Editor::default();
        let mut f = Frame::default();
        let mut i = test_input();
        let start = Instant::now();
        preview_frame(&mut e, &mut f, &i, 0.);
        eprintln!(
            "cold catalogue {:?}, {} pages",
            start.elapsed(),
            f.thumbnails.draws.len()
        );
        for hovered in [false, true] {
            if hovered {
                let b = tile(i.height, 0);
                i.mx = b.cx();
                i.my = b.cy();
                preview_frame(&mut e, &mut f, &i, 10.);
            }
            let mut times = vec![];
            for k in 1..=60 {
                let start = Instant::now();
                preview_frame(&mut e, &mut f, &i, 10. + k as f32 * 0.051);
                times.push(start.elapsed().as_micros());
            }
            times.sort_unstable();
            eprintln!("hover={hovered}: p50={}us p95={}us", times[30], times[56]);
        }
    }
}

#[cfg(test)]
mod filter_cache_tests {
    use super::*;
    use astral_explorers::craft::stock::{Core, Tank};

    pub(super) fn reference(parts: &[Part], category: Category, query: &str) -> Vec<Part> {
        let query = NameQuery::new(query);
        parts
            .iter()
            .copied()
            .filter(|&p| category.includes(p) && matches_name(p, &query))
            .collect()
    }

    #[test]
    fn air_hardware_family_search_keeps_only_compatible_ducts() {
        let parts = craft::parts();
        let index = SearchIndex::build(parts, SEARCH_INDEX_BUDGET).unwrap();
        for class in [craft::AirClass::Ramjet, craft::AirClass::Scramjet] {
            let query = class.label();
            let expected = reference(parts, Category::All, query);
            assert_eq!(expected.len(), 4);
            assert!(expected.iter().all(|p| p.spec().air_class() == Some(class)));
            let mut actual = vec![];
            index.append_matches(parts, Category::All, &NameQuery::new(query), &mut actual);
            assert_eq!(actual, expected);
            for noun in ["intake", "inlet"] {
                let q = format!("{query} {noun}");
                assert_eq!(reference(parts, Category::All, &q).len(), 2);
            }
        }
    }

    #[test]
    fn retained_queries_preserve_order_case_and_category_and_rebuild_only_when_needed() {
        let full = craft::parts();
        let mut cache = FilterCache::default();
        for category in Category::TABS {
            for query in ["", "TaNk", "SURVEY CELL", "not present", "a", "  "] {
                let expected = reference(full, category, query);
                assert_eq!(cache.select(full, category, query), expected);
                let rebuilds = cache.rebuilds;
                assert_eq!(cache.select(full, category, query), expected);
                assert_eq!(cache.rebuilds, rebuilds);
            }
        }
        let rebuilds = cache.rebuilds;
        let all = cache.select(full, Category::All, "");
        assert!(std::ptr::eq(all, full));
        assert_eq!(cache.rebuilds, rebuilds);
        // A noncanonical slice can be modified in place, retaining its same
        // address and length. It must not use the immutable snapshot cache.
        let mut subset = [Tank, Core, Tank];
        for i in 0..3 {
            let expected = reference(&subset, Category::Group(FuelTanks), "TANK");
            assert_eq!(
                cache.select(&subset, Category::Group(FuelTanks), "TANK"),
                expected
            );
            subset[i] = Core;
        }
        let expected = reference(full, Category::All, "tank");
        assert_eq!(cache.select(full, Category::All, "tank"), expected);
    }

    #[test]
    fn tab_availability_matches_original_predicate_for_snapshot_and_changing_slices() {
        let full = craft::parts();
        let check = |parts: &[Part]| {
            let expected: Vec<_> = Category::TABS
                .into_iter()
                .filter(|&c| c == Category::All || parts.iter().any(|&p| c.includes(p)))
                .collect();
            assert!(Category::tabs(parts).eq(expected));
        };
        check(full);
        check(full);
        check(&[]);
        let mut subset = [Core, Tank];
        check(&subset);
        subset[1] = Core;
        check(&subset);
        check(full);
    }
}

#[cfg(test)]
mod filter_performance {
    use super::chrome_tests::draw as render;
    use super::*;
    use crate::{
        Game, Screen,
        platform::{Frame, test_input},
        thread_clock::thread_ns,
        ui_scale::UiScale,
    };
    use std::{
        hash::{Hash, Hasher},
        hint::black_box,
        time::Instant,
    };

    fn run(case: &str, profile: bool) {
        let mut game = Game {
            ui_scale: UiScale::MAX,
            ..Game::default()
        };
        let mut frame = Frame::default();
        let mut input = test_input();
        input.dt = 1. / 60.;
        if case == "category-deep" {
            game.editor.capture_category("Fuel Tanks").unwrap();
        } else if case == "tank-query" {
            game.editor.filter_parts("TaNk").unwrap();
        } else if case == "survey-deep" {
            game.editor.filter_parts("SURVEY CELL").unwrap();
        } else if case == "no-match" {
            game.editor
                .filter_parts("unmatched catalogue phrase")
                .unwrap();
        }
        let original = game.editor.craft.encode();
        render(&mut game, &mut frame, &input);
        if matches!(case, "all-deep" | "category-deep" | "survey-deep") {
            // A real wheel scroll over the catalogue area, to the last page.
            input.mx = 5.;
            input.my = TOP + 100.;
            input.scroll = -10_000.;
            render(&mut game, &mut frame, &input);
            input.mx = 0.;
            input.my = 0.;
            input.scroll = 0.;
        }
        for _ in 0..24 {
            render(&mut game, &mut frame, &input);
        }
        let n = if profile { 4000 } else { 360 };
        let mut digest = std::collections::hash_map::DefaultHasher::new();
        let mut changed = 0;
        frame.thumbnails.pixels.hash(&mut digest);
        for i in 0..n {
            let rev = frame.thumbnails.revision;
            let wall = Instant::now();
            let start = thread_ns();
            render(&mut game, &mut frame, &input);
            black_box(&frame);
            let c = thread_ns() - start;
            let w = wall.elapsed().as_nanos() as u64;
            if !profile {
                frame.scene.map(f32::to_bits).hash(&mut digest);
                for v in &frame.vertices {
                    [v.x.to_bits(), v.y.to_bits(), v.color].hash(&mut digest);
                }
                for t in &frame.texts[..frame.active_labels] {
                    [
                        t.x.to_bits(),
                        t.y.to_bits(),
                        t.size.to_bits(),
                        t.color,
                        t.font,
                    ]
                    .hash(&mut digest);
                    t.text.hash(&mut digest);
                }
                for t in &frame.thumbnails.draws {
                    [
                        t.x.to_bits(),
                        t.y.to_bits(),
                        t.size.to_bits(),
                        t.before,
                        t.page,
                    ]
                    .hash(&mut digest);
                }
                frame.thumbnails.revision.hash(&mut digest);
                frame.model.revision.hash(&mut digest);
                if frame.thumbnails.revision != rev {
                    changed += 1;
                    frame.thumbnails.pixels.hash(&mut digest);
                }
                println!("filter,{case},{i},{c},{w}");
            }
        }
        assert_eq!(game.editor.craft.encode(), original);
        assert!(matches!(game.screen, Screen::Bay));
        println!(
            "filter-end,{case},{},{n},{changed},{:016x}",
            craft::parts().len(),
            digest.finish()
        );
    }

    #[test]
    #[ignore = "release catalogue filtering CPU diagnostic; run in isolation"]
    fn civilian_catalogue_filter_frames() {
        let only = std::env::var("ASTRAL_EDITOR_FILTER_CASE").ok();
        let profile = std::env::var_os("ASTRAL_EDITOR_FILTER_PROFILE").is_some();
        for case in [
            "all",
            "all-deep",
            "category-deep",
            "tank-query",
            "survey-deep",
            "no-match",
        ] {
            if only.as_deref().is_none_or(|s| s == case) {
                run(case, profile);
            }
        }
    }
}

#[cfg(test)]
mod chrome_tests {
    use super::*;
    use crate::{
        Game, Screen,
        platform::{Frame, Input, test_input},
        thread_clock::thread_ns,
        ui_scale::UiScale,
    };

    pub(super) fn draw(game: &mut Game, frame: &mut Frame, input: &Input) {
        frame.vertices.clear();
        frame.thumbnails.begin();
        game.render(input, frame);
        frame.thumbnails.finish();
    }

    pub(super) fn exact(a: &Frame, b: &Frame) {
        assert_eq!(a.scene.map(f32::to_bits), b.scene.map(f32::to_bits));
        assert_eq!(a.vertices.len(), b.vertices.len());
        for (x, y) in a.vertices.iter().zip(&b.vertices) {
            assert_eq!(
                [x.x.to_bits(), x.y.to_bits(), x.color],
                [y.x.to_bits(), y.y.to_bits(), y.color]
            );
        }
        assert_eq!(a.active_labels, b.active_labels);
        for (x, y) in a.texts[..a.active_labels]
            .iter()
            .zip(&b.texts[..b.active_labels])
        {
            assert_eq!(
                [
                    x.x.to_bits(),
                    x.y.to_bits(),
                    x.size.to_bits(),
                    x.color,
                    x.font
                ],
                [
                    y.x.to_bits(),
                    y.y.to_bits(),
                    y.size.to_bits(),
                    y.color,
                    y.font
                ]
            );
            assert_eq!(x.text, y.text);
        }
        assert_eq!(a.thumbnails.draws.len(), b.thumbnails.draws.len());
        for (x, y) in a.thumbnails.draws.iter().zip(&b.thumbnails.draws) {
            assert_eq!(
                [
                    x.x.to_bits(),
                    x.y.to_bits(),
                    x.size.to_bits(),
                    x.before,
                    x.page
                ],
                [
                    y.x.to_bits(),
                    y.y.to_bits(),
                    y.size.to_bits(),
                    y.before,
                    y.page
                ]
            );
        }
        assert_eq!(a.thumbnails.revision, b.thumbnails.revision);
        assert_eq!(a.thumbnails.pixels, b.thumbnails.pixels);
        assert_eq!(a.model.revision, b.model.revision);
    }

    fn game(hangar: bool, fresh: bool) -> Game {
        let mut game = Game {
            ui_scale: UiScale::MAX,
            ..Game::default()
        };
        if hangar {
            game.open_bench(true);
        }
        game.editor.filter_parts("cabin").unwrap();
        game.editor.catalogue_chrome.force_fresh = fresh;
        game
    }

    #[test]
    fn catalogue_chrome_exact_on_real_callbacks() {
        for hangar in [false, true] {
            let (mut a, mut b) = (game(hangar, true), game(hangar, false));
            let (mut fa, mut fb) = (Frame::default(), Frame::default());
            for i in 0..48 {
                let mut input = test_input();
                if i >= 24 {
                    input.width = 1600.;
                    input.height = 900.;
                    a.ui_scale = UiScale::MIN;
                    b.ui_scale = UiScale::MIN;
                }
                let scale = Canvas::scaled(&mut Frame::default(), &input, a.ui_scale).scale;
                let r = tile(input.height / scale, i % 3);
                if i % 8 < 4 {
                    (input.mx, input.my) = (r.cx() * scale, r.cy() * scale);
                } else if i % 8 == 4 {
                    // Hover and change category, keeping search semantics.
                    let r = tab(0);
                    (input.mx, input.my) = (r.cx() * scale, r.cy() * scale);
                    input.pressed = true;
                    input.released = true;
                }
                if i == 14 || i == 15 {
                    input.scroll = if i == 14 { -30. } else { 30. };
                }
                if i == 18 {
                    a.editor.filter_parts("passenger").unwrap();
                    b.editor.filter_parts("passenger").unwrap();
                }
                draw(&mut a, &mut fa, &input);
                draw(&mut b, &mut fb, &input);
                exact(&fa, &fb);
                assert_eq!(a.editor.craft.encode(), b.editor.craft.encode());
                assert_eq!(a.editor.category, b.editor.category);
                assert_eq!(a.editor.part_query, b.editor.part_query);
                assert!(matches!(a.screen, Screen::Bay));
                assert!(matches!(b.screen, Screen::Bay));
            }
            assert!(b.editor.catalogue_chrome.hits > 0);
            assert_eq!(a.editor.catalogue_chrome.hits, 0);
        }
    }

    #[test]
    #[ignore = "paired release callback benchmark"]
    fn catalogue_chrome_paired() {
        use std::{hint::black_box, time::Instant};
        for (name, hangar, query, hover) in [
            ("vab-cabin", false, "cabin", false),
            ("hangar-cabin", true, "cabin", false),
            ("vab-cabin-hover", false, "cabin", true),
            ("vab-empty", false, "unmatched catalogue phrase", false),
        ] {
            for block in 0..5 {
                let (mut a, mut b) = (game(hangar, true), game(hangar, false));
                a.editor.filter_parts(query).unwrap();
                b.editor.filter_parts(query).unwrap();
                let (mut fa, mut fb) = (Frame::default(), Frame::default());
                for i in 0..240 {
                    let mut input = test_input();
                    if hover && i % 12 < 8 {
                        let r = tile(input.height, i / 12 % 3);
                        (input.mx, input.my) = (r.cx(), r.cy());
                    }
                    let measure = |g: &mut Game, f: &mut Frame| {
                        let wall = Instant::now();
                        let start = thread_ns();
                        draw(g, f, &input);
                        black_box(&f);
                        (thread_ns() - start, wall.elapsed().as_nanos())
                    };
                    let (ta, tb) = if (i + block) % 2 == 0 {
                        (measure(&mut a, &mut fa), measure(&mut b, &mut fb))
                    } else {
                        let tb = measure(&mut b, &mut fb);
                        let ta = measure(&mut a, &mut fa);
                        (ta, tb)
                    };
                    if i >= 24 {
                        println!(
                            "chrome,{name},{block},{i},{},{},{},{}",
                            ta.0, tb.0, ta.1, tb.1
                        );
                    }
                    exact(&fa, &fb);
                }
            }
        }
    }
}

#[cfg(test)]
mod search_index_tests {
    use super::chrome_tests::{draw as render, exact};
    use super::filter_cache_tests::reference;
    use super::*;
    use crate::{
        Game, Screen,
        platform::{Frame, test_input},
        thread_clock::thread_ns,
        ui_scale::UiScale,
    };

    #[test]
    fn packed_index_matches_original_field_boundaries_and_order() {
        let parts = craft::parts();
        let index = SearchIndex::build(parts, SEARCH_INDEX_BUDGET).unwrap();
        assert!(SearchIndex::build(parts, 0).is_none());
        let mut actual = Vec::new();
        // "A", "XY" and "B" share storage. A boundary must still block
        // matches when punctuation or a printed separator disappears.
        let synthetic = SearchIndex {
            text: "axyb".into(),
            entries: vec![SearchEntry {
                category: Utility,
                offsets: [0, 1, 3, 4, 4],
            }],
        };
        let only = [craft::Part::Cabin];
        for (query, matches) in [
            ("", true),
            ("×", false),
            ("A", true),
            ("x·Y", true),
            ("a-x", false),
            ("yb", false),
            ("b", true),
        ] {
            actual.clear();
            synthetic.append_matches(&only, Category::All, &NameQuery::new(query), &mut actual);
            assert_eq!(!actual.is_empty(), matches);
        }
        let mut queries = vec![
            "".to_owned(),
            "a".into(),
            "TaNk".into(),
            "parachutes".into(),
            "cabin".into(),
            "nose tractor".into(),
            "aft pusher".into(),
            "propeller".into(),
            "×".into(),
            "Å".into(),
            "5 × F-1".into(),
            "5xF1".into(),
            "F-1 x5".into(),
            "Mar-Co".into(),
            "Dove · cabin".into(),
            "a".repeat(files::MAX_NAME_CHARS + 1),
            "unmatched needle".into(),
            "survey cell".into(),
            " ".into(),
        ];
        // Exercise real field substrings and a query spanning adjacent fields.
        for &part in parts.iter().take(24) {
            let fields = SearchIndex::fields(part);
            let [title, label, ..] = fields;
            for s in fields {
                queries.push(s.to_ascii_uppercase());
                queries.push(s.chars().take(4).collect());
            }
            let last = title.chars().last().unwrap_or(' ');
            let first = label.chars().next().unwrap_or(' ');
            queries.push(format!("{last}{first}"));
        }
        for category in Category::TABS {
            for query in &queries {
                actual.clear();
                index.append_matches(parts, category, &NameQuery::new(query), &mut actual);
                assert_eq!(
                    actual,
                    reference(parts, category, query),
                    "{category:?} {query:?}"
                );
            }
        }
        // No global index may be used for alternate slices, even if mutable
        // content occupies the same address and the same length.
        let mut cache = FilterCache::default();
        let mut subset = [craft::Part::Cabin, craft::Part::Battery, craft::Part::Cabin];
        for i in 0..3 {
            assert_eq!(
                cache.select(&subset, Category::All, "cabin"),
                reference(&subset, Category::All, "cabin")
            );
            subset[i] = craft::Part::Battery;
        }
        assert_eq!(cache.indexed_rebuilds, 0);
    }

    fn game(hangar: bool, fresh: bool) -> Game {
        let mut game = Game {
            ui_scale: UiScale::MAX,
            ..Game::default()
        };
        if hangar {
            game.open_bench(true);
        }
        game.editor.catalogue_filter.force_original = fresh;
        game
    }

    // Changed accepted queries, exact same repeated query, and category
    // changes take the ordinary editor entry point, not a synthetic scan.
    fn set_case(game: &mut Game, name: &str, i: usize) {
        match name {
            "switch" => {
                let queries = [
                    "cabin",
                    "CABIN",
                    "passenger",
                    "unmatched phrase",
                    "Cargo Container 00001",
                    "survey cell 00000",
                    "service housing 00003",
                    "missing catalogue title",
                ];
                game.editor
                    .filter_parts(queries[i % queries.len()])
                    .unwrap();
            }
            "changed" => {
                // New accepted strings with the same results isolate the
                // search cost rather than retiring and recreating art pages.
                let queries = ["cabin", "CABIN", "CaBiN", "CabiN"];
                game.editor
                    .filter_parts(queries[i % queries.len()])
                    .unwrap();
            }
            "miss" => {
                let queries = [
                    "absent parcel alpha",
                    "absent parcel beta",
                    "absent parcel gamma",
                    "absent parcel delta",
                ];
                game.editor
                    .filter_parts(queries[i % queries.len()])
                    .unwrap();
            }
            "repeat" => {
                game.editor.filter_parts("cabin").unwrap();
            }
            "category" => {
                game.editor.filter_parts("absent cabin title").unwrap();
                if i.is_multiple_of(2) {
                    game.editor.capture_category("Utility").unwrap();
                }
            }
            _ => unreachable!(),
        }
    }

    fn run(name: &str, hangar: bool, blocks: usize, n: usize, timed: bool) {
        use std::{hint::black_box, time::Instant};
        let parts = craft::parts();
        for block in 0..blocks {
            let (mut a, mut b) = (game(hangar, true), game(hangar, false));
            let (mut fa, mut fb) = (Frame::default(), Frame::default());
            let original = a.editor.craft.encode();
            for i in 0..n {
                set_case(&mut a, name, i);
                set_case(&mut b, name, i);
                let input = test_input();
                let measure = |g: &mut Game, f: &mut Frame| {
                    let wall = Instant::now();
                    let start = thread_ns();
                    render(g, f, &input);
                    black_box(&f);
                    (thread_ns() - start, wall.elapsed().as_nanos())
                };
                let (ta, tb) = if (i + block) % 2 == 0 {
                    (measure(&mut a, &mut fa), measure(&mut b, &mut fb))
                } else {
                    let tb = measure(&mut b, &mut fb);
                    let ta = measure(&mut a, &mut fa);
                    (ta, tb)
                };
                if timed && i >= 24 {
                    println!(
                        "search,{},{name},{hangar},{block},{i},{},{},{},{}",
                        parts.len(),
                        ta.0,
                        tb.0,
                        ta.1,
                        tb.1
                    );
                }
                exact(&fa, &fb);
                assert_eq!(a.editor.category, b.editor.category);
                assert_eq!(a.editor.part_query, b.editor.part_query);
                assert_eq!(
                    a.editor.catalogue_filter.matches,
                    b.editor.catalogue_filter.matches
                );
                assert_eq!(a.editor.craft.encode(), original);
                assert_eq!(b.editor.craft.encode(), original);
                assert!(matches!(a.screen, Screen::Bay));
                assert!(matches!(b.screen, Screen::Bay));
            }
            assert_eq!(a.editor.catalogue_filter.indexed_rebuilds, 0);
            if parts.len() >= SEARCH_INDEX_MIN && SearchIndex::canonical(parts).is_some() {
                assert!(b.editor.catalogue_filter.indexed_rebuilds > 0);
            } else {
                assert_eq!(b.editor.catalogue_filter.indexed_rebuilds, 0);
            }
        }
    }

    #[test]
    fn accepted_query_changes_match_exact_real_callbacks() {
        for hangar in [false, true] {
            // Exercise each query sequence twice, including the wrap to its first input.
            for (name, period) in [
                ("switch", 8),
                ("changed", 4),
                ("miss", 4),
                ("repeat", 1),
                ("category", 2),
            ] {
                run(name, hangar, 1, 2 * period, false);
            }
        }
    }

    #[test]
    #[ignore = "paired release accepted-query callback benchmark"]
    fn accepted_query_index_paired() {
        // Separately disclose index construction cost and retained byte
        // capacity (without arming the process-global cache).
        let parts = craft::parts();
        if parts.len() >= SEARCH_INDEX_MIN {
            for _ in 0..5 {
                let start = thread_ns();
                let index = SearchIndex::build(parts, SEARCH_INDEX_BUDGET).unwrap();
                let elapsed = thread_ns() - start;
                println!(
                    "search-build,{},{},{}",
                    parts.len(),
                    index.text.capacity()
                        + index.entries.capacity() * std::mem::size_of::<SearchEntry>(),
                    elapsed
                );
                std::hint::black_box(index);
            }
        }
        for hangar in [false, true] {
            for name in ["changed", "miss", "repeat", "category"] {
                run(name, hangar, 5, 144, true);
            }
        }
    }
}

#[cfg(test)]
mod catalogue_keyboard_tests {
    use super::chrome_tests::{draw as render, exact};
    use super::*;
    use crate::{
        Game, Screen,
        platform::{
            CONTROL, DOWN, Frame, Input, LEFT as KEY_LEFT, RIGHT as KEY_RIGHT, SHIFT, UP,
            test_input,
        },
        ui_scale::UiScale,
    };

    fn arrow(key: usize) -> Input {
        let mut input = test_input();
        input.keys[CONTROL] = 1;
        input.keys[SHIFT] = 1;
        input.hits[key] = 1;
        input
    }

    fn list(e: &mut Editor, parts: &[Part], input: &Input) -> Frame {
        let mut frame = Frame::default();
        e.catalogue(&mut Canvas::new(&mut frame, input), parts, 0.);
        frame
    }

    #[test]
    fn idle_catalogue_keyboard_pages_ends_and_input_guards() {
        let parts = [craft::Part::Cabin; 100];
        for horizontal in [false, true] {
            let mut e = Editor::with_design(Craft::default(), "Test", horizontal);
            let before = e.craft.encode();
            let undo = e.undo.len();
            let grid = Grid::new(test_input().height, parts.len());
            let end = parts.len().div_ceil(COLUMNS) - grid.rows;
            list(&mut e, &parts, &arrow(DOWN));
            assert_eq!(e.catalogue_scroll.row, grid.rows as f32);
            list(&mut e, &parts, &arrow(UP));
            assert_eq!(e.catalogue_scroll.row, 0.);
            list(&mut e, &parts, &arrow(KEY_RIGHT));
            assert_eq!(e.catalogue_scroll.row, end as f32);
            list(&mut e, &parts, &arrow(DOWN));
            assert_eq!(e.catalogue_scroll.row, end as f32);
            list(&mut e, &parts, &arrow(KEY_LEFT));
            assert_eq!(e.catalogue_scroll.row, 0.);

            // Without both modifiers this is not a catalogue command.
            let mut input = arrow(DOWN);
            input.keys[SHIFT] = 0;
            list(&mut e, &parts, &input);
            assert_eq!(e.catalogue_scroll.row, 0.);
            input = arrow(DOWN);
            input.keys[CONTROL] = 0;
            list(&mut e, &parts, &input);
            assert_eq!(e.catalogue_scroll.row, 0.);

            // A selected part, dialog or mouse gesture disables the
            // catalogue shortcut without touching the existing edit path.
            // Exercise this guard at the catalogue boundary only.
            e.selected = Some(0);
            list(&mut e, &parts, &arrow(DOWN));
            assert_eq!(e.catalogue_scroll.row, 0.);
            assert_eq!(e.selected, Some(0));
            e.selected = None;
            e.find_parts();
            list(&mut e, &parts, &arrow(DOWN));
            assert_eq!(e.catalogue_scroll.row, 0.);
            e.dialog = None;
            input = arrow(DOWN);
            input.down = true;
            list(&mut e, &parts, &input);
            assert_eq!(e.catalogue_scroll.row, 0.);
            input = arrow(DOWN);
            input.right_down = true;
            list(&mut e, &parts, &input);
            assert_eq!(e.catalogue_scroll.row, 0.);

            // Wheel input wins over a simultaneous shortcut.
            input = arrow(DOWN);
            input.mx = LEFT * 0.5;
            input.my = bounds(input.height).bottom() - 5.;
            input.scroll = -1.;
            list(&mut e, &parts, &input);
            assert_eq!(e.catalogue_scroll.row, 1.);
            // A scrollbar grab remains owned by the pointer.
            let bar = grid.scrollbar();
            input = arrow(KEY_RIGHT);
            input.mx = bar.cx();
            input.my = bar.y + 2.;
            input.pressed = true;
            input.down = true;
            list(&mut e, &parts, &input);
            assert!(e.catalogue_scroll.grab.is_some());
            input.pressed = false;
            let row = e.catalogue_scroll.row;
            list(&mut e, &parts, &input);
            assert_eq!(e.catalogue_scroll.row, row);
            input.down = false;
            input.released = true;
            list(&mut e, &parts, &input);
            assert!(e.catalogue_scroll.grab.is_none());

            // Hint exists only with a scrollable idle grid.
            input = test_input();
            input.mx = bar.cx();
            input.my = bar.cy();
            let frame = list(&mut e, &parts, &input);
            assert!(
                frame
                    .texts
                    .iter()
                    .any(|t| t.text == "Ctrl+Shift+arrows: pages / ends")
            );
            list(&mut e, &[], &arrow(KEY_RIGHT));
            assert_eq!(e.catalogue_scroll.row, 0.);
            list(&mut e, &parts[..2], &arrow(DOWN));
            assert_eq!(e.catalogue_scroll.row, 0.);
            list(&mut e, &parts, &arrow(KEY_RIGHT));
            input = test_input();
            input.height = 1560.;
            list(&mut e, &parts, &input);
            let resized = Grid::new(input.height, parts.len());
            assert_eq!(
                e.catalogue_scroll
                    .first_row(parts.len().div_ceil(COLUMNS), resized.rows),
                parts.len().div_ceil(COLUMNS).saturating_sub(resized.rows)
            );
            assert_eq!(e.craft.encode(), before);
            assert_eq!(e.undo.len(), undo);
            assert!(e.grip.is_none() && e.selected.is_none());
        }
    }

    #[test]
    fn keyboard_catalogue_matches_wheel_in_actual_neutral_callbacks() {
        // The existing synthetic local catalogue has interleaved cargo
        // parcel metadata. With stock, this is also an empty-search control.
        let query = "Cargo Container";
        let needle = NameQuery::new(query);
        let count = craft::parts()
            .iter()
            .filter(|&&p| matches_name(p, &needle))
            .count();
        for horizontal in [false, true] {
            for ui in [UiScale::MIN, UiScale::MAX] {
                let make = || {
                    let mut g = Game {
                        ui_scale: ui,
                        ..Game::default()
                    };
                    if horizontal {
                        g.open_bench(true);
                    }
                    g.editor.filter_parts(query).unwrap();
                    g
                };
                let (mut a, mut b) = (make(), make());
                let (mut fa, mut fb) = (Frame::default(), Frame::default());
                let original = a.editor.craft.encode();
                let undo = a.editor.undo.len();
                let input = test_input();
                let scale = Canvas::scaled(&mut Frame::default(), &input, ui).scale;
                let h = input.height / scale;
                let grid = Grid::new(h, count);
                let limit = count.div_ceil(COLUMNS).saturating_sub(grid.rows);
                // Pointer on the help strip, outside every tile. It supplies
                // the wheel control only; the keyboard does not need it.
                let (mx, my) = (LEFT * 0.5 * scale, (bounds(h).bottom() - 5.) * scale);
                for (key, target) in [
                    (DOWN, grid.rows.min(limit)),
                    (KEY_RIGHT, limit),
                    (DOWN, limit),
                    (UP, limit.saturating_sub(grid.rows)),
                    (KEY_LEFT, 0),
                    (UP, 0),
                ] {
                    let mut key_input = arrow(key);
                    (key_input.mx, key_input.my) = (mx, my);
                    let mut wheel = Input {
                        mx,
                        my,
                        ..test_input()
                    };
                    wheel.scroll = b.editor.catalogue_scroll.row - target as f32;
                    render(&mut a, &mut fa, &key_input);
                    render(&mut b, &mut fb, &wheel);
                    assert_eq!(a.editor.catalogue_scroll.row, target as f32);
                    assert_eq!(a.editor.catalogue_scroll.row, b.editor.catalogue_scroll.row);
                    exact(&fa, &fb);
                    assert!(matches!(a.screen, Screen::Bay));
                    assert!(matches!(b.screen, Screen::Bay));
                    assert_eq!(a.editor.craft.encode(), original);
                    assert_eq!(b.editor.craft.encode(), original);
                    assert_eq!(a.editor.undo.len(), undo);
                    assert_eq!(b.editor.undo.len(), undo);
                    assert!(a.editor.grip.is_none() && a.editor.selected.is_none());
                }
            }
        }
    }
}

#[cfg(test)]
mod caption_tests {
    use super::chrome_tests::{draw, exact};
    use super::*;
    use crate::{
        Game, Screen,
        platform::{Frame, test_input},
        thread_clock::thread_ns,
        ui_scale::UiScale,
    };

    #[test]
    fn caption_layout_matches_original_and_rebuilds_only_for_changed_keys() {
        let _ = test_input();
        for label in [
            "Cabin",
            "Cargo Container × 3",
            "Wider decorative cabin",
            "a very long caption without engineered detail",
            "",
            " A",
            "é × b",
        ] {
            for width in [4., 56., 128., 196.] {
                let actual = Caption::new(label, width);
                let old = if label.contains('×') {
                    label.replace('×', "x")
                } else {
                    label.to_owned()
                };
                let measure = |s: &str| crate::platform::measure(s, 11., BOLD);
                let split = if measure(&old) > width {
                    old.split_once(' ')
                } else {
                    None
                };
                let fit = |s: &str| 11. * (width / measure(s)).min(1.);
                assert_eq!(&*actual.label, old);
                if let Some((a, b)) = split {
                    assert_eq!(actual.split, Some(a.len()));
                    assert_eq!(
                        actual.sizes.map(f32::to_bits),
                        [fit(a), fit(b)].map(f32::to_bits)
                    );
                    assert_eq!(actual.height(), 27.);
                } else {
                    assert_eq!(actual.split, None);
                    assert_eq!(actual.sizes[0].to_bits(), fit(&old).to_bits());
                    assert_eq!(actual.height(), 17.);
                }
            }
        }
        let mut cache = Captions::default();
        let p = craft::Part::Cabin;
        for (part, width, scale) in [
            (p, 100., 1.),
            (p, 100., 1.),
            (p, 98., 1.),
            (p, 98., 0.7),
            (craft::Part::Battery, 98., 0.7),
        ] {
            cache.paint(0, part, width, scale, |caption| {
                let original = Caption::new(&part.spec().label, width);
                assert_eq!(&*caption.label, &*original.label);
                assert_eq!(
                    caption.sizes.map(f32::to_bits),
                    original.sizes.map(f32::to_bits)
                );
                assert_eq!(caption.split, original.split);
            });
        }
        assert_eq!(cache.builds, 4);
        assert_eq!(cache.hits, 1);
        assert_eq!(cache.slots.len(), CAPTION_SLOTS);
        cache.paint(CAPTION_SLOTS, p, 99., 1., |_| {});
        assert_eq!(cache.builds, 5);
        assert_eq!(cache.slots.len(), CAPTION_SLOTS);
    }

    fn game(hangar: bool, fresh: bool, query: &str) -> Game {
        let mut game = Game {
            ui_scale: UiScale::MAX,
            ..Game::default()
        };
        if hangar {
            game.open_bench(true);
        }
        game.editor.filter_parts(query).unwrap();
        game.editor.catalogue_captions.force_fresh = fresh;
        game
    }

    fn cargo_available() -> bool {
        let query = NameQuery::new("Cargo Container");
        craft::parts().iter().any(|&p| matches_name(p, &query))
    }

    #[test]
    fn captions_match_fresh_layout_on_actual_query_scroll_and_resize() {
        let query = if cargo_available() {
            "Cargo Container"
        } else {
            "cabin"
        };
        for hangar in [false, true] {
            let (mut a, mut b) = (game(hangar, true, query), game(hangar, false, query));
            let (mut fa, mut fb) = (Frame::default(), Frame::default());
            let original = a.editor.craft.encode();
            for i in 0..36 {
                let mut input = test_input();
                if i >= 18 {
                    a.ui_scale = UiScale::MIN;
                    b.ui_scale = UiScale::MIN;
                    input.width = 1600.;
                    input.height = 900.;
                }
                if i == 12 || i == 15 {
                    let q = if i == 12 {
                        "no matching caption"
                    } else {
                        query
                    };
                    a.editor.filter_parts(q).unwrap();
                    b.editor.filter_parts(q).unwrap();
                }
                let scale = Canvas::scaled(&mut Frame::default(), &input, a.ui_scale).scale;
                if i % 4 == 1 {
                    input.mx = LEFT * 0.5 * scale;
                    input.my = (bounds(input.height / scale).bottom() - 5.) * scale;
                    input.scroll = if i % 8 == 1 { -1. } else { 1. };
                } else if i % 4 == 2 {
                    let r = Grid::new(input.height / scale, craft::parts().len()).tile(0);
                    (input.mx, input.my) = (r.cx() * scale, r.cy() * scale);
                }
                draw(&mut a, &mut fa, &input);
                draw(&mut b, &mut fb, &input);
                exact(&fa, &fb);
                assert_eq!(a.editor.craft.encode(), original);
                assert_eq!(b.editor.craft.encode(), original);
                assert!(matches!(a.screen, Screen::Bay));
                assert!(matches!(b.screen, Screen::Bay));
            }
            assert!(b.editor.catalogue_captions.hits > 0);
            assert!(a.editor.catalogue_captions.builds > b.editor.catalogue_captions.builds);
        }
    }

    #[test]
    #[ignore = "paired release caption-layout callback benchmark"]
    fn caption_layout_paired() {
        use std::{hint::black_box, time::Instant};
        for hangar in [false, true] {
            for (name, query, scroll) in [
                ("cabin", "cabin", false),
                ("cargo", "Cargo Container", false),
                ("cargo-scroll", "Cargo Container", true),
                ("empty", "no matching caption", false),
            ] {
                if query == "Cargo Container" && !cargo_available() {
                    continue;
                }
                for block in 0..5 {
                    let (mut a, mut b) = (game(hangar, true, query), game(hangar, false, query));
                    let (mut fa, mut fb) = (Frame::default(), Frame::default());
                    let original = a.editor.craft.encode();
                    let counts = |g: &Game| {
                        let c = &g.editor.catalogue_captions;
                        [c.builds, c.normalized_allocations, c.hits]
                    };
                    let (mut start_a, mut start_b) = ([0; 3], [0; 3]);
                    for i in 0..144 {
                        if i == 24 {
                            start_a = counts(&a);
                            start_b = counts(&b);
                        }
                        let mut input = test_input();
                        if scroll {
                            input.mx = LEFT * 0.5;
                            input.my = bounds(input.height).bottom() - 5.;
                            if i % 24 == 0 {
                                input.scroll = if i % 48 == 0 { -1. } else { 1. };
                            }
                        }
                        let measure = |g: &mut Game, f: &mut Frame| {
                            let wall = Instant::now();
                            let start = thread_ns();
                            draw(g, f, &input);
                            black_box(&f);
                            (thread_ns() - start, wall.elapsed().as_nanos())
                        };
                        let (ta, tb) = if (i + block) % 2 == 0 {
                            (measure(&mut a, &mut fa), measure(&mut b, &mut fb))
                        } else {
                            let tb = measure(&mut b, &mut fb);
                            let ta = measure(&mut a, &mut fa);
                            (ta, tb)
                        };
                        if i >= 24 {
                            println!(
                                "caption,{},{name},{hangar},{block},{i},{},{},{},{},{}",
                                craft::parts().len(),
                                input.scroll != 0.,
                                ta.0,
                                tb.0,
                                ta.1,
                                tb.1
                            );
                        }
                        exact(&fa, &fb);
                    }
                    let ca = counts(&a);
                    let cb = counts(&b);
                    println!(
                        "caption-count,{},{name},{hangar},{block},{},{},{},{},{}",
                        craft::parts().len(),
                        ca[0] - start_a[0],
                        cb[0] - start_b[0],
                        ca[1] - start_a[1],
                        cb[1] - start_b[1],
                        cb[2] - start_b[2]
                    );
                    assert_eq!(a.editor.craft.encode(), original);
                    assert_eq!(b.editor.craft.encode(), original);
                }
            }
        }
    }
}
