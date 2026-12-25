//! The category rail and scrollable three-column parts picker.
use super::*;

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
        Self::TABS.into_iter().filter(move |&category| {
            category == All || parts.iter().any(|&part| category.includes(part))
        })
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

fn tab(i: usize) -> Rect {
    rect(4., TOP + 49. + i as f32 * 49., 39., 45.)
}

fn bounds(h: f32) -> Rect {
    rect(0., TOP, LEFT, balance::Balance::bounds(h).y - TOP)
}

const COLUMNS: usize = 3;
const TOP_INSET: f32 = 49.;
const HELP: f32 = 30.;

fn rows(h: f32) -> usize {
    ((bounds(h).h - TOP_INSET - HELP) / 70.).floor().max(1.) as usize
}

pub(super) fn tile(h: f32, j: usize) -> Rect {
    let available = bounds(h).h - TOP_INSET - HELP;
    let pitch = (available / rows(h) as f32).min(77.);
    let width = (LEFT - 61.) / COLUMNS as f32;
    rect(
        50. + width * (j % COLUMNS) as f32,
        TOP + TOP_INSET + pitch * (j / COLUMNS) as f32,
        width - 4.,
        pitch - 4.,
    )
}

#[derive(Default)]
pub(crate) struct Scroll {
    // Accumulate small trackpad deltas, but always show complete rows.
    row: f32,
    grab: Option<f32>,
}

impl Scroll {
    fn update(&mut self, g: &mut Canvas, count: usize) -> usize {
        let visible = rows(g.h);
        let total = count.div_ceil(COLUMNS);
        let top = tile(g.h, 0).y;
        let bottom = tile(g.h, visible * COLUMNS - 1).bottom();
        let track = rect(LEFT - 14., top, 13., bottom - top);
        self.scroll_rows(g, bounds(g.h), track, total, visible) * COLUMNS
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
        let row = (index / COLUMNS + 1).saturating_sub(rows(h));
        self.row = row as f32;
        tile(h, index - row * COLUMNS)
    }
}

// Wrap longer names at a space when possible. The tooltip still shows
// the full part title, including for imported hardware.
fn part_icon(g: &mut Canvas, b: Rect, p: Part, color: Color, hot: bool, time: f32) {
    let label: &str = &p.spec().label;
    let width = b.w - 5.;
    let measure = |s: &str| crate::platform::measure(s, 11., BOLD);
    let split = if measure(label) > width {
        label.split_once(' ')
    } else {
        None
    };
    let caption = if split.is_some() { 27. } else { 17. };
    let space = b.h - caption;
    // Imported icons already have transparent margins.
    let size = if p.spec().model.is_empty() {
        space - 9.
    } else {
        space - 2.
    };
    let size = size.min(b.w - 18.);
    let x = b.cx();
    let y = b.y + space * 0.5 + 2.;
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
    let mut line = |s: &str, y| {
        let size = 11. * (width / measure(s)).min(1.);
        g.center(b.cx(), y - size * 0.6, size, color, BOLD, s);
    };
    if let Some((a, z)) = split {
        line(a, b.bottom() - 20.);
        line(z, b.bottom() - 9.);
    } else {
        line(label, b.bottom() - 10.);
    }
}

fn matches_name(part: Part, query: &str) -> bool {
    let matches = |name: &str| {
        name.as_bytes()
            .windows(query.len())
            .any(|s| s.eq_ignore_ascii_case(query.as_bytes()))
    };
    query.is_empty() || matches(&part.spec().title) || matches(&part.spec().label)
}

impl Editor {
    pub(crate) fn filter_parts(&mut self, query: &str) -> Result<(), &'static str> {
        let query = query.trim();
        if query.len() > files::MAX_NAME_CHARS || !query.bytes().all(|b| (32..=126).contains(&b)) {
            return Err("Use at most 48 printable ASCII characters for the part search");
        }
        self.part_query = query.to_owned();
        self.category = Category::All;
        self.catalogue_scroll = Scroll::default();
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
        g.fill(rect(0., r.y + 43., 47., r.h - 43.), 0x1c2126ff);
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
            category.icon(
                g,
                b,
                if g.over(b) {
                    GOLD
                } else if selected {
                    MINT
                } else {
                    WHITE
                },
            );
        }

        let category = self.category;
        let query = self.part_query.as_str();
        let parts = parts
            .iter()
            .copied()
            .filter(move |&p| category.includes(p) && matches_name(p, query));
        let count = parts.clone().count();
        let first = self.catalogue_scroll.update(g, count);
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
        let picker = rect(47., r.y, r.w - 61., r.h);
        let discard =
            holding && !g.over(find) && g.over(picker) && self.catalogue_scroll.grab.is_none();
        let mut picked = None;
        let mut tooltip = None;
        for (j, p) in parts.skip(first).take(rows(g.h) * COLUMNS).enumerate() {
            let b = tile(g.h, j);
            let hot = !holding && self.catalogue_scroll.grab.is_none() && g.over(b);
            let color = if hot { GOLD } else { WHITE };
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
            part_icon(g, b, p, color, hot, time);
            if hot && g.i.pressed {
                picked = Some(p);
            }
            if hot && picked.is_none() {
                tooltip = Some((p, b.y));
            }
        }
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
        if discard && g.i.pressed {
            self.discard_held();
        }
        if let Some(p) = picked {
            self.tools.tool = Tool::Place;
            match self.craft.loose_part(p) {
                Ok((craft, id)) => {
                    self.grip = Some(Grip::new(Source::New(p), craft, id, self.view))
                }
                Err(reason) => self.notify(reason),
            }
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
        let filter = &self.part_query;
        let label = search_hint
            .or(hint)
            .or_else(|| self.balance.hint(g, &self.report))
            .unwrap_or_else(|| match self.grip.as_ref().map(|g| g.source) {
                Some(Source::Existing(_)) => "Click here to delete",
                Some(Source::New(_)) => "Click here to cancel",
                None if !filter.is_empty() => filter,
                None => "Click to pick up",
            });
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
        assert!(matches!(e.grip.unwrap().source, Source::New(p) if p == Core));
    }

    #[test]
    fn scroll_stops_at_partial_last_row_and_clamps_after_a_resize() {
        let mut e = Editor::default();
        let mut parts = [Tank; 40];
        parts[39] = Core;
        let mut input = test_input();
        let b = tile(input.height, (rows(input.height) - 1) * COLUMNS);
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
        e.pick_up(8, false);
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
            parts.len().div_ceil(COLUMNS) - rows(input.height)
        );
        assert!(e.grip.is_some());
        assert_eq!(e.craft, craft);
        assert!(e.undo.is_empty());
    }

    #[test]
    fn filters_change_the_pickable_tiles_and_keep_the_held_part() {
        let mut e = Editor::default();
        e.replace(Craft::empty());
        e.catalogue_scroll.row = 1.;
        press(&mut e, tab(2));
        assert_eq!(e.catalogue_scroll.row, 0.);
        assert!(e.category == Group(FuelTanks));
        press(&mut e, tile(test_input().height, 1));
        press(&mut e, tab(0));
        assert!(e.category == Category::All);
        assert!(matches!(e.grip.unwrap().source, Source::New(p) if p == Core));
        assert!(e.craft.is_empty());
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
    fn the_last_full_row_clears_the_controls_and_each_part_has_one_category() {
        for h in [850., 1020., 1458.] {
            let last = tile(h, rows(h) * COLUMNS - 1);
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
    fn preview_frame(e: &mut Editor, f: &mut Frame, input: &Input, time: f32) {
        f.vertices.clear();
        f.texts.clear();
        f.thumbnails.begin();
        assert!(e.draw(&mut Canvas::new(f, input), time).is_none());
        f.thumbnails.finish();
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
