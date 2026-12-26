//! Row zero is at the top. Each additional strip of four icons belongs to
//! the same row, so even a crowded stage can be reached with the wheel.
use super::*;
use std::sync::Arc;

const ROW: f32 = 74.;
const WRAP: f32 = 43.;
const HEADER: f32 = 44.;
const FOOTER: f32 = 29.;
const COLUMNS: usize = 4;

// Only fixed visible stage tiles use these spans. Imported thumbnails,
// catalogue previews and the moving dragged icon still use model::icon.
const ICON_SLOTS: usize = 64;
const ICON_VERTEX_LIMIT: usize = 2048;
#[derive(Clone, Copy, PartialEq, Eq)]
struct IconKey {
    part: Part,
    geometry: [u32; 4],
    transform: [u32; 4],
}
#[derive(Default)]
struct IconEntry {
    key: Option<IconKey>,
    vertices: Vec<crate::platform::Vertex>,
}
#[derive(Default)]
pub(super) struct Icons {
    slots: Vec<IconEntry>,
    #[cfg(test)]
    builds: usize,
    #[cfg(test)]
    hits: usize,
    #[cfg(test)]
    force_fresh: bool,
}
impl Icons {
    fn draw(&mut self, g: &mut Canvas, part: Part, x: f32, y: f32, size: f32) {
        #[cfg(test)]
        if self.force_fresh {
            model::icon(g, part, x, y, size);
            return;
        }
        let spec = part.spec();
        // Only conventional civilian fixed vector artwork. Never bypass
        // the thumbnail stream or a dynamic-size icon.
        if crate::part_preview::engine_preview(part)
            || !spec.model.is_empty()
            || crate::visual_art::model(part).is_some()
            || spec.ejection_energy != 0.
            || spec.beam_energy != 0.
            || spec.burst_energy != 0.
            || ![24., 29.].contains(&size)
        {
            model::icon(g, part, x, y, size);
            return;
        }
        let geometry = [x, y, size, g.scale].map(f32::to_bits);
        let transform = g.tr.bits();
        let key = IconKey {
            part,
            geometry,
            transform,
        };
        let hash = geometry
            .into_iter()
            .chain(transform)
            .fold(u64::from(spec.code), |h, v| {
                (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
            });
        let slot = ((hash ^ (hash >> 32)) as usize) & (ICON_SLOTS - 1);
        if self.slots.is_empty() {
            self.slots.resize_with(ICON_SLOTS, IconEntry::default);
        }
        let entry = &mut self.slots[slot];
        if entry.key == Some(key) {
            g.f.vertices.extend_from_slice(&entry.vertices);
            #[cfg(test)]
            {
                self.hits += 1;
            }
            // The stock vector icon always ends by restoring identity.
            g.tr = Transform::ID;
        } else {
            let begin = g.f.vertices.len();
            model::icon(g, part, x, y, size);
            let visible = &g.f.vertices[begin..];
            entry.vertices.clear();
            entry.key = None;
            if visible.len() <= ICON_VERTEX_LIMIT {
                entry.vertices.reserve_exact(visible.len());
                entry.vertices.extend_from_slice(visible);
                entry.key = Some(key);
                #[cfg(test)]
                {
                    self.builds += 1;
                }
            }
        }
    }
}

// Craft::check builds a fresh immutable group list after each edit.
// Holding the source Arc also lets a free-moving preview reuse the same
// prediction as its lifted assembly, without changing the launch report.
#[derive(Default)]
pub(super) struct Estimates {
    pub sea_level: bool,
    sea: Option<(Arc<Vec<craft::Group>>, Box<Report>)>,
}

impl Estimates {
    pub(super) fn pressure_atm(&self) -> f64 {
        if self.sea_level { 1. } else { 0. }
    }

    pub(super) fn report<'a>(&'a mut self, vacuum: &'a Report) -> &'a Report {
        if !self.sea_level {
            return vacuum;
        }
        if self
            .sea
            .as_ref()
            .is_none_or(|(source, _)| !Arc::ptr_eq(source, &vacuum.groups))
        {
            self.sea = Some((vacuum.groups.clone(), Box::new(vacuum.at_pressure(1.))));
        }
        &self.sea.as_ref().unwrap().1
    }
}

#[derive(Clone, Copy)]
pub(super) struct Drag {
    row: usize,
    action: Option<usize>,
}

impl Editor {
    pub(super) fn stages(&mut self, g: &mut Canvas, preview: Option<&Candidate>) {
        let preview = preview.or_else(|| self.grip.as_ref().map(|grip| grip.lifted.as_ref()));
        let (craft, report, selected) = match preview {
            Some(edit) => (&edit.craft, &edit.report, Some(edit.index)),
            None => (&self.craft, &self.report, self.selected),
        };
        let groups = &self.estimates.report(report).groups;
        if groups.is_empty() {
            return;
        }
        let enabled = preview.is_none() && self.grip.is_none();
        let lines = groups
            .iter()
            .map(|group| group.actions.len().div_ceil(COLUMNS).max(1));
        let total: usize = lines.clone().sum();
        let clearance = if selected.is_some() { 211. } else { 0. };
        let available = g.h - TOP - FOOT - 28. - clearance - HEADER - FOOTER;
        let n = ((available / ROW) as usize).max(1).min(total);
        let max_scroll = total - n;
        // Offset from the bottom keeps ignition visible when adding stages.
        let mut scroll = self.stage_scroll.min(max_scroll);
        let window = |scroll: usize| {
            let start = max_scroll - scroll;
            let mut offset = 0;
            lines.clone().enumerate().filter_map(move |(row, count)| {
                let first = start.saturating_sub(offset);
                let end = (start + n).saturating_sub(offset).min(count);
                offset += count;
                (first < end).then_some((row, first, end))
            })
        };
        // One card per stage even when the top or bottom strip is clipped.
        let bounds = |scroll| {
            let cards = window(scroll).count();
            let h = HEADER + ROW * cards as f32 + WRAP * (n - cards) as f32 + FOOTER;
            rect(g.w - RIGHT + 6., g.h - FOOT - 8. - h, RIGHT - 6., h)
        };
        let mut rack = bounds(scroll);
        if enabled && g.over(rack) && g.i.scroll != 0. {
            scroll =
                (scroll as i32 + g.i.scroll.signum() as i32).clamp(0, max_scroll as i32) as usize;
            rack = bounds(scroll);
        }
        let visible = window(scroll);
        panel(g, rect(rack.x, rack.y, rack.w, rack.h + 8.));
        g.gradient(
            rect(rack.x + 2., rack.y + 2., rack.w - 4., HEADER - 5.),
            0x485158ff,
            0x30373cff,
        );
        g.txt(rack.x + 13., rack.y + 12., 14., WHITE, BOLD, "STAGING");
        let mut edit = None;
        let mut inspect = None;
        if key(
            g,
            rect(rack.right() - 127., rack.y + 7., 77., 29.),
            if craft.custom_staging() {
                "Reset"
            } else {
                "Auto"
            },
            !craft.custom_staging(),
        ) && enabled
            && craft.custom_staging()
        {
            edit = Some(Ok(craft.auto_staging()));
            scroll = 0;
        }
        if key(
            g,
            rect(rack.right() - 47., rack.y + 7., 38., 29.),
            "+",
            false,
        ) && enabled
        {
            edit = Some(craft.insert_stage(0));
            scroll = max_scroll + 1;
        }

        let mut hover = None;
        let mut target = None;
        let mut hint = if max_scroll > 0 {
            "Scroll for more stages"
        } else {
            "Drag parts or stage numbers"
        };
        let drag = self.stage_drag;
        let (drop_x, drop_y) = g.pointer.drop_position(g);
        let mut top_y = rack.y + HEADER;
        for (row, first, end) in visible {
            let group = &groups[row];
            let y = top_y;
            let height = ROW + WRAP * (end - first - 1) as f32;
            top_y += height;
            let r = rect(rack.x + 8., y, rack.w - 16., height - 4.);
            if enabled && rect(r.x, y - 2., r.w, height).has(drop_x, drop_y) {
                target = Some(row);
            }
            let receiving = drag.is_some_and(|d| d.row != row) && target == Some(row);
            let c = if row + 1 == groups.len() { AMBER } else { MINT };
            let active = selected.is_some_and(|i| group.actions.contains(&i));
            if receiving || active {
                let edge = if receiving { MINT } else { AMBER };
                bevel(g, r, 4., edge, edge);
                let top = if receiving { 0x335343ff } else { 0x494031ff };
                bevel(g, r.inset(1.), 3., top, 0x1c2226ff);
            } else {
                well(g, r);
            }
            let badge = rect(r.x + 6., y + 6., 32., 36.);
            let tint = if g.over(badge) { GOLD } else { 0xe39a39ff };
            bevel(g, badge, 4., tint, mix(tint, BLACK, 0.24));
            g.center(
                badge.cx(),
                badge.y + 7.,
                16.,
                BLACK,
                MONO,
                format_args!("{row:02}"),
            );
            if enabled && g.clicked(badge) {
                self.stage_drag = Some(Drag { row, action: None });
            }
            if g.over(badge) {
                hint = "Drag number to swap stages";
            }
            let plus = rect(r.right() - 34., y + 5., 29., 29.);
            let minus = rect(plus.x, y + 36., 29., 29.);
            if key(g, plus, "+", false) && enabled {
                edit = Some(craft.insert_stage(row + 1));
            }
            if key(g, minus, "-", false) && enabled {
                edit = Some(craft.remove_stage(row));
            }
            if g.over(plus) {
                hint = "Add a stage below";
            }
            if g.over(minus) {
                hint = "Merge with adjacent stage";
            }
            if group.actions.is_empty() {
                g.center(r.cx(), y + 17., 12., STEEL, BOLD, "Drop here");
            }
            for (k, &i) in group
                .actions
                .iter()
                .take(end * COLUMNS)
                .skip(first * COLUMNS)
                .enumerate()
            {
                let tile = rect(
                    r.x + 42. + 34. * (k % COLUMNS) as f32,
                    y + 5. + WRAP * (k / COLUMNS) as f32,
                    32.,
                    39.,
                );
                let hot = enabled && g.over(tile);
                let p = craft.part(i).unwrap();
                let linked = craft.ring_number(i);
                if hot || drag.is_some_and(|d| d.action == Some(i)) {
                    bevel(g, tile, 3., BLUE, BLUE);
                    bevel(g, tile.inset(1.), 2., 0x154673ff, BLACK);
                } else if selected == Some(i) {
                    bevel(g, tile, 3., AMBER, AMBER);
                    bevel(g, tile.inset(1.), 2., 0x5b4b30ff, BLACK);
                } else {
                    bevel(g, tile, 3., 0x31393fff, 0x232b30ff);
                }
                if linked.is_some() {
                    self.stage_icons.draw(g, p, tile.cx(), tile.y + 14., 24.);
                } else {
                    self.stage_icons.draw(g, p, tile.cx(), tile.cy(), 29.);
                }
                if let Some(number) = linked {
                    let copies = craft.copies(i);
                    g.center(
                        tile.cx(),
                        tile.y + 26.,
                        10.,
                        MINT,
                        MONO,
                        format_args!("{number} {copies}x"),
                    );
                }
                if hot {
                    hover = Some(i);
                    hint = config::fitted_title(p, craft.config(i).unwrap(), r.w, 12., NORMAL);
                    if g.i.right_pressed
                        || g.pointer.quick_tap()
                            && (g.i.pressed || drag.is_some_and(|d| d.action == Some(i)))
                    {
                        inspect = Some(i);
                    }
                    if g.clicked(tile) {
                        self.stage_drag = Some(Drag {
                            row,
                            action: Some(i),
                        });
                    }
                }
            }
            g.txt(
                r.x + 7.,
                r.bottom() - 22.,
                12.,
                c,
                MONO,
                format_args!("{:.0} m/s", group.dv),
            );
            g.right(
                plus.x - 7.,
                r.bottom() - 22.,
                12.,
                STEEL,
                MONO,
                format_args!("{}", ThrustReading(group.stage.thrust)),
            );
        }
        let mut selection = self.selected;
        if let Some(d) = self.stage_drag {
            if let Some(i) = d.action {
                hover = Some(i);
                if g.i.down {
                    let (x, y) = (g.mx - 21., g.my - 21.);
                    g.rounded(rect(x - 17., y - 17., 34., 34.), 5., 0x09141cdd);
                    model::icon(g, craft.part(i).unwrap(), x, y, 30.);
                }
            }
            hint = if d.action.is_some() {
                "Release over a stage"
            } else {
                "Release to swap stages"
            };
            if g.i.released {
                self.stage_drag = None;
                if let Some(to) = target {
                    if let Some(i) = d.action {
                        selection = Some(i);
                    }
                    if d.row != to {
                        edit = Some(match d.action {
                            Some(i) => craft.assign_stage(i, to),
                            None => craft.swap_stages(d.row, to),
                        });
                    }
                }
            }
        }
        g.center(
            rack.cx(),
            rack.bottom() - 23.,
            12.,
            if hover.is_some() { BLUE } else { STEEL },
            NORMAL,
            hint,
        );
        if let Some(index) = hover {
            spatial::stage_hover(g, index);
        }
        self.selected = selection;
        if let Some(i) = inspect {
            self.open_part(g, i);
        }
        match edit {
            Some(Ok(next)) => {
                let report = next.check();
                self.commit(next, report, selection);
            }
            Some(Err(e)) => self.notify(e),
            None => {}
        }
        if enabled {
            self.stage_scroll = scroll;
        }
    }
}

#[test]
fn stage_hover_tracks_the_icon_and_clears_without_editing_the_vehicle() {
    use crate::platform::{Frame, test_input};
    let mut e = Editor {
        selected: Some(9),
        ..Editor::default()
    };
    assert_eq!(e.craft.copies(9), 2);
    let mut frame = Frame::default();
    let mut input = test_input();
    e.draw(&mut Canvas::new(&mut frame, &input), 0.);
    let revision = frame.model.revision;
    // Linked boosters, their rails, the stack separator, then away from the rack.
    for (mx, my, index) in [
        (1196., 713., Some(9)),
        (1162., 639., Some(8)),
        (1196., 565., Some(4)),
        (300., 350., None),
    ] {
        input.mx = mx;
        input.my = my;
        e.draw(&mut Canvas::new(&mut frame, &input), 0.);
        assert_eq!(frame.scene[74], index.map_or(0., |i| (i + 1) as f32));
        assert_eq!(frame.scene[69], if index == Some(9) { -1. } else { 9. });
        assert_eq!(frame.model.revision, revision);
        assert_eq!(e.selected, Some(9));
        assert!(e.undo.is_empty());
    }
}

#[test]
fn wrapped_stage_shows_one_total_and_keeps_draggable_icons() {
    use crate::platform::{Frame, test_input};
    let mut e = Editor::default();
    e.load_jets();
    let group = &e.report.groups[0];
    let expected = group.actions[COLUMNS];
    let dv = format!("{:.0} m/s", group.dv);
    let mut frame = Frame::default();
    let mut click = test_input();
    click.pressed = true;
    click.down = true;
    click.mx = 1162.;
    click.my = 713.;
    e.stages(&mut Canvas::new(&mut frame, &click), None);
    let labels = &frame.texts;
    assert_eq!(labels.iter().filter(|t| t.text == "00").count(), 1);
    assert_eq!(labels.iter().filter(|t| t.text == dv).count(), 1);
    assert_eq!(frame.scene[74], (expected + 1) as f32);
    assert!(matches!(e.stage_drag, Some(Drag {row:0, action:Some(id)}) if id==expected));
    click.down = false;
    click.pressed = false;
    click.released = true;
    e.stages(&mut Canvas::new(&mut frame, &click), None);
    assert_eq!(e.selected, Some(expected));
    assert_eq!(e.report.groups.len(), 1);
}

#[cfg(test)]
mod stage_icon_tests {
    use super::*;
    use crate::platform::{Frame, test_input};
    fn bits(v: &crate::platform::Vertex) -> [u32; 3] {
        [v.x.to_bits(), v.y.to_bits(), v.color]
    }

    #[test]
    fn exact_stage_icons_match_original_vertices_and_transform() {
        let mut icons = Icons::default();
        let input = test_input();
        let mut a = Frame::default();
        let mut b = Frame::default();
        let mut hits = 0;
        for (i, &part) in craft::parts().iter().enumerate() {
            let spec = part.spec();
            if crate::part_preview::engine_preview(part)
                || !spec.model.is_empty()
                || crate::visual_art::model(part).is_some()
                || spec.ejection_energy != 0.
                || spec.beam_energy != 0.
                || spec.burst_energy != 0.
            {
                continue;
            }
            for (x, y, size, scale) in [
                (-0., 0., 24., 1.2),
                (61.25, -17.5, 29., 1.),
                (1011.7, 726.25, 24., 1.7),
                (i as f32 * 19. + 0.7, 74., 29., 0.37),
            ] {
                a.vertices.clear();
                b.vertices.clear();
                let mut fresh = Canvas::new(&mut a, &input);
                let mut retained = Canvas::new(&mut b, &input);
                for g in [&mut fresh, &mut retained] {
                    g.scale = scale;
                    g.tr = Transform::new(-0., 3., -0.25, 0.85);
                }
                model::icon(&mut fresh, part, x, y, size);
                for pass in 0..3 {
                    retained.f.vertices.clear();
                    retained.tr = Transform::new(-0., 3., -0.25, 0.85);
                    let old = icons.builds;
                    icons.draw(&mut retained, part, x, y, size);
                    assert!(
                        fresh
                            .f
                            .vertices
                            .iter()
                            .map(bits)
                            .eq(retained.f.vertices.iter().map(bits))
                    );
                    assert_eq!(retained.tr.bits(), fresh.tr.bits());
                    assert_eq!(
                        retained.f.thumbnails.draws.len(),
                        fresh.f.thumbnails.draws.len()
                    );
                    if pass > 0 && fresh.f.vertices.len() <= ICON_VERTEX_LIMIT {
                        assert_eq!(icons.builds, old);
                        hits += 1;
                    }
                }
            }
        }
        assert!(hits > ICON_SLOTS);
        assert_eq!(icons.slots.len(), ICON_SLOTS);
        assert!(
            icons
                .slots
                .iter()
                .all(|slot| slot.vertices.len() <= ICON_VERTEX_LIMIT)
        );
        // Moving-size drag icon remains exactly the original path.
        a.vertices.clear();
        b.vertices.clear();
        let mut fresh = Canvas::new(&mut a, &input);
        let mut retained = Canvas::new(&mut b, &input);
        model::icon(&mut fresh, Part::Tank, 25., 37., 48.);
        let old = icons.builds;
        icons.draw(&mut retained, Part::Tank, 25., 37., 48.);
        assert!(
            fresh
                .f
                .vertices
                .iter()
                .map(bits)
                .eq(retained.f.vertices.iter().map(bits))
        );
        assert_eq!(icons.builds, old);
    }

    #[test]
    #[ignore = "native offscreen warmed stage icon capture"]
    fn civilian_stage_icons_native_capture() {
        use crate::{Game, ui_scale::UiScale};
        let path = std::env::var("ASTRAL_EDITOR_STAGE_CAPTURE").expect("PNG path");
        let fresh = std::env::var_os("ASTRAL_EDITOR_STAGE_FRESH").is_some();
        let mut game = Game {
            ui_scale: UiScale::MAX,
            ..Game::default()
        };
        if std::env::var_os("ASTRAL_EDITOR_STAGE_HANGAR").is_some() {
            game.open_bench(true);
        }
        game.editor.stage_icons.force_fresh = fresh;
        let mut warm = Frame::default();
        let mut warmed = false;
        assert!(crate::platform::screenshot(
            &path,
            1440,
            900,
            |input, frame| {
                let mut input = input.clone();
                input.dt = 1. / 60.;
                input.mx = 0.;
                input.my = 0.;
                if !warmed {
                    for _ in 0..2 {
                        warm.vertices.clear();
                        warm.thumbnails.begin();
                        game.render(&input, &mut warm);
                        warm.thumbnails.finish();
                    }
                    warmed = true;
                }
                let before = game.editor.stage_icons.builds;
                game.render(&input, frame);
                if !fresh {
                    assert!(before > 0);
                    assert_eq!(game.editor.stage_icons.builds, before);
                }
            }
        ));
        assert!(warmed);
    }
}
