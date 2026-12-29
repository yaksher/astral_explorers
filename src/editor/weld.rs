//! A weld preview owns input until Apply or Cancel. Camera motion is
//! independent of the frozen assembly. No scene mutation during hover.
use super::*;
use astral_explorers::craft::{Instance, WeldSite};
use astral_explorers::flight::Vec3;
use std::collections::BTreeSet;

const WIDTH: f32 = 270.;
const PAGE: usize = 10;

struct Row {
    site: WeldSite,
    selected: bool,
}

impl Row {
    fn color(&self) -> Color {
        if self.site.blocked {
            RED
        } else if !self.selected {
            if self.site.installed { AMBER } else { STEEL }
        } else if self.site.installed {
            MINT
        } else {
            BLUE
        }
    }

    fn status(&self) -> &'static str {
        match (self.site.blocked, self.site.installed, self.selected) {
            (true, _, _) => "BLOCKED",
            (_, true, true) => "KEEP",
            (_, true, false) => "REMOVE",
            (_, false, true) => "ADD",
            _ => "SKIP",
        }
    }
}

pub(super) struct Preview {
    revision: u64,
    rows: Vec<Row>,
    page: usize,
    scope: link_scope::Scope,
    problem: Option<&'static str>,
}

fn project(c: &spatial::Camera, p: Vec3) -> (f32, f32) {
    c.project(p.x as f32, -p.y as f32, p.z as f32)
}

/// Copper centre with a dark heat-affected edge. Keep the complete seam
/// readable through either tank, including the hidden side of the joint.
pub(super) fn tanks(
    g: &mut Canvas,
    camera: &spatial::Camera,
    report: &Report,
    work: Rect,
    selected: Option<usize>,
) {
    let mut usable: Option<f64> = None;
    for weld in &report.tank_welds {
        for &[a, b] in &weld.seams {
            let (a, b) = (project(camera, a), project(camera, b));
            if work.has(a.0, a.1) && work.has(b.0, b.1) {
                g.line(a, b, 4., 0x451f19d0);
                g.line(a, b, 2., 0xffb874ff);
            }
        }
        if selected == Some(report.instances()[weld.slot].index) {
            usable = Some(usable.map_or(weld.usable, |u| u.min(weld.usable)));
        }
    }
    if let Some(fraction) = usable {
        let y = work.y + 114.;
        g.rounded(rect(work.cx() - 130., y - 12., 260., 24.), 6., 0x251d1af5);
        g.center(
            work.cx(),
            y - 8.,
            13.,
            0xffbf81ff,
            BOLD,
            format_args!("Tank weld   {:.1}% capacity", 100. * fraction),
        );
    }
}

impl Preview {
    fn new(c: &Craft, parts: &[Instance], revision: u64) -> Self {
        let first = c.welds().is_empty();
        let mut sites = c.weld_sites();
        // A removed mounting weld is normally hidden until Find contacts.
        // Show it beside its still-installed sibling so it can be restored.
        let mut missing = BTreeSet::new();
        for &pair in c.welds() {
            if let Ok(pairs) = c.link_copies(parts, pair) {
                missing.extend(
                    pairs
                        .into_iter()
                        .filter(|pair| sites.binary_search_by_key(pair, |s| s.slots).is_err()),
                );
            }
        }
        if !missing.is_empty() {
            sites.extend(
                c.contact_sites()
                    .into_iter()
                    .filter(|s| missing.contains(&s.slots)),
            );
            sites.sort_unstable_by_key(|s| s.slots);
        }
        let rows = sites
            .into_iter()
            .map(|site| Row {
                selected: !site.blocked && (site.installed || first),
                site,
            })
            .collect();
        Self {
            revision,
            rows,
            page: 0,
            scope: link_scope::Scope::default(),
            problem: None,
        }
    }

    fn targets(
        &self,
        editor: &Editor,
        i: usize,
        grouped: bool,
    ) -> Result<Vec<usize>, &'static str> {
        if self.rows[i].site.blocked {
            return Err("Blocked by a separator");
        }
        if !grouped {
            return Ok(vec![i]);
        }
        editor
            .craft
            .link_copies(editor.report.instances(), self.rows[i].site.slots)?
            .into_iter()
            .map(|pair| {
                let j = self
                    .rows
                    .iter()
                    .position(|r| r.site.slots == pair)
                    .ok_or("No matching seam. Try Single copy")?;
                if self.rows[j].site.blocked {
                    return Err("Copy blocked by a separator");
                }
                Ok(j)
            })
            .collect()
    }

    fn pending(&self) -> (usize, usize) {
        self.rows.iter().fold((0, 0), |(add, remove), row| {
            (
                add + usize::from(row.selected && !row.site.installed),
                remove + usize::from(!row.selected && row.site.installed),
            )
        })
    }

    fn reset(&mut self) {
        for row in &mut self.rows {
            row.selected = row.site.installed && !row.site.blocked;
        }
    }

    fn edit(self, c: &Craft, revision: u64) -> Result<Craft, &'static str> {
        if self.revision != revision {
            return Err("Weld preview expired");
        }
        c.with_welds(
            self.rows
                .iter()
                .filter(|row| row.selected)
                .map(|row| row.site.slots)
                .collect(),
        )
    }

    fn marker_hit(&self, g: &Canvas, c: &spatial::Camera) -> Option<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| {
                let (x, y) = project(c, row.site.socket);
                let d2 = (x - g.mx).powi(2) + (y - g.my).powi(2);
                (d2 <= 16. * 16.).then_some((i, d2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|v| v.0)
    }

    fn markers(&self, g: &mut Canvas, c: &spatial::Camera, targets: &[usize], work: Rect) {
        for (i, row) in self.rows.iter().enumerate() {
            let p = row.site.socket;
            let (x, y) = project(c, p);
            if !work.inset(16.).has(x, y) || c.view_point(p).z < 0.1 {
                continue;
            }
            let active = targets.contains(&i);
            let color = if active { WHITE } else { row.color() };
            let arm = row.site.normal * 0.68;
            let a = project(c, p - arm);
            let b = project(c, p + arm);
            g.line(a, b, 7., BLACK);
            g.line(a, b, 3., color);
            for (xx, yy) in [a, b] {
                g.circle(xx, yy, 5., BLACK);
                g.circle(xx, yy, 3., color);
            }
            g.circle(x, y, 13., INK);
            g.ring(x, y, 10.5, 2.5, color);
            if active {
                g.ring(x, y, 16., 1.6, AMBER);
            }
            if row.site.blocked {
                for s in [-1., 1.] {
                    g.line((x - 4., y + s * 4.), (x + 4., y - s * 4.), 2., RED);
                }
            } else {
                g.center(x, y - 7., 12., color, MONO, format_args!("{:02}", i + 1));
            }
        }
    }

    fn panel(&mut self, g: &mut Canvas, c: &spatial::Camera, work: Rect, editor: &Editor) {
        let x = g.w - WIDTH - 12.;
        let y = TOP + 14.;
        let count = self.rows.len();
        let pages = count.div_ceil(PAGE).max(1);
        let h = if count == 0 {
            204.
        } else {
            190. + count.min(PAGE) as f32 * 39.
        };
        let r = rect(x, y, WIDTH, h);
        panel(g, r);
        let over_marker = if g.over(work) {
            self.marker_hit(g, c)
        } else {
            None
        };
        if g.over(r) && g.i.scroll != 0. {
            self.page =
                (self.page as i32 - g.i.scroll.signum() as i32).clamp(0, pages as i32 - 1) as usize;
        }
        if let Some(i) = over_marker {
            self.page = i / PAGE;
        }
        lamp(g, x + 18., y + 21., BLUE);
        g.txt(x + 31., y + 12., 14., WHITE, BOLD, "WELDS");
        if pages > 1 {
            if key(g, rect(x + 154., y + 7., 27., 27.), "<", false) {
                self.page = (self.page + pages - 1) % pages;
            }
            if key(g, rect(x + 231., y + 7., 27., 27.), ">", false) {
                self.page = (self.page + 1) % pages;
            }
            g.center(
                x + 206.,
                y + 14.,
                12.,
                STEEL,
                MONO,
                format_args!("{}/{}", self.page + 1, pages),
            );
        }
        if count == 0 {
            well(g, rect(x + 10., y + 42., WIDTH - 20., h - 54.));
            g.txt(x + 23., y + 55., 14., GOLD, BOLD, "No active seams");
            for (i, line) in [
                "Place solid parts in contact",
                "to join them automatically.",
                "Choose Find contacts to show",
                "other touching faces.",
            ]
            .iter()
            .enumerate()
            {
                g.txt(x + 23., y + 82. + i as f32 * 20., 13., WHITE, NORMAL, line);
            }
            return;
        }
        if key(g, rect(x + 11., y + 42., 81., 32.), "Select all", false) {
            for row in &mut self.rows {
                row.selected = !row.site.blocked;
            }
        }
        if key(g, rect(x + 95., y + 42., 80., 32.), "Clear all", false) {
            for row in &mut self.rows {
                row.selected = false;
            }
        }
        if key(g, rect(x + 178., y + 42., 81., 32.), "Reset", false) {
            self.reset();
        }
        let blocked = self.rows.iter().filter(|r| r.site.blocked).count();
        let start = self.page * PAGE;
        let tile_at = |i: usize| {
            rect(
                x + 11.,
                y + 131. + (i - start) as f32 * 39.,
                WIDTH - 22.,
                36.,
            )
        };
        let focus = over_marker
            .or_else(|| (start..(start + PAGE).min(count)).find(|&i| g.over(tile_at(i))));
        if g.i.pressed {
            self.problem = None;
        }
        let mut targets = Vec::new();
        if let Some(i) = focus {
            match self.targets(editor, i, self.scope.grouped(g)) {
                Ok(indices) => {
                    self.problem = None;
                    // A mixed group takes the clicked row's new value.
                    // Resolve all pages before drawing any updated row.
                    if g.i.pressed {
                        let selected = !self.rows[i].selected;
                        for &j in &indices {
                            self.rows[j].selected = selected;
                        }
                    }
                    targets = indices;
                }
                Err(why) => self.problem = Some(why),
            }
        }
        g.center(x + 29., y + 111., 11., STEEL, MONO, "ID");
        g.center(x + 91., y + 111., 11., STEEL, MONO, "PARTS");
        g.right(r.right() - 26., y + 111., 11., STEEL, MONO, "ACTION");
        for (i, row) in self.rows.iter().enumerate().skip(start).take(PAGE) {
            let tile = tile_at(i);
            let color = row.color();
            if targets.contains(&i) {
                bevel(g, tile, 4., AMBER, AMBER);
                well(g, tile.inset(1.));
            } else {
                well(g, tile);
            }
            let [a, b] = row.site.slots;
            g.center(
                x + 29.,
                tile.cy() - 8.,
                13.,
                color,
                MONO,
                format_args!("{:02}", i + 1),
            );
            g.txt(
                x + 65.,
                tile.cy() - 8.,
                13.,
                WHITE,
                MONO,
                format_args!("{:02} + {:02}", a + 1, b + 1),
            );
            g.right(
                r.right() - 26.,
                tile.cy() - 8.,
                13.,
                color,
                MONO,
                row.status(),
            );
        }
        let (add, remove) = self.pending();
        g.center(
            r.cx(),
            y + 83.,
            12.,
            WHITE,
            MONO,
            format_args!("Pending: +{add}  -{remove}"),
        );
        self.markers(g, c, &targets, work);
        let line = r.bottom() - 45.;
        if blocked > 0 {
            g.center(
                r.cx(),
                line,
                12.,
                RED,
                BOLD,
                "Blocked pairs cross a separator",
            );
        } else {
            g.center(
                r.cx(),
                line,
                12.,
                STEEL,
                NORMAL,
                "Click a row or a numbered seam",
            );
        }
        if let Some(why) = self.problem {
            g.center(r.cx(), line + 19., 12., RED, BOLD, why);
        } else if targets.len() > 1 {
            g.center(
                r.cx(),
                line + 19.,
                12.,
                MINT,
                BOLD,
                format_args!("{} matching seams", targets.len()),
            );
        } else {
            g.center(
                r.cx(),
                line + 19.,
                12.,
                STEEL,
                NORMAL,
                "Reset restores installed welds",
            );
        }
    }
}

impl Editor {
    pub(crate) fn open_welds(&mut self) {
        self.part_window = None;
        self.right_click = None;
        self.welding = Some(Preview::new(
            &self.craft,
            self.report.instances(),
            self.revision,
        ));
    }

    pub(super) fn draw_welds(&mut self, g: &mut Canvas, time: f32, already_open: bool) {
        let mut plan = self.welding.take().unwrap();
        let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
        let work = rect(0., TOP, g.w - WIDTH - 24., bay.h);
        if g.hit(b'C') {
            self.reset_view();
        }
        self.orbit.update_bay(g, work, false);
        g.scene(0, bay, time);
        let camera = self
            .view
            .draw_assembly(g, bay, &self.orbit, &self.craft, &self.report);
        spatial::highlight(g, None, None);
        plan.panel(g, &camera, work, self);
        let selected = plan.rows.iter().filter(|r| r.selected).count();
        let changed = plan.rows.iter().any(|r| r.selected != r.site.installed);

        rails(g);
        for dx in [26., 53.] {
            bevel(g, rect(dx, 13., 22., 36.), 3., 0x93a4afff, 0x384654ff);
            well(g, rect(dx + 3., 17., 16., 28.));
        }
        g.line((36., 31.), (64., 31.), 4., BLUE);
        g.circle(50., 31., 6., WHITE);
        g.txt(90., 11., 18., WHITE, BOLD, "WELD");
        g.txt(91., 34., 12., STEEL, MONO, "ASSEMBLY");
        well(g, rect(208., 11., 185., 40.));
        g.txt(222., 23., 13., STEEL, MONO, "SEAMS SELECTED");
        g.right(379., 21., 16., MINT, MONO, format_args!("{selected:02}"));
        if key(g, rect(405., 11., 148., 40.), "Find contacts", false) {
            for site in self.craft.contact_sites() {
                if !plan.rows.iter().any(|r| r.site.slots == site.slots) {
                    plan.rows.push(Row {
                        site,
                        selected: false,
                    });
                }
            }
        }
        if g.w >= 1200. {
            g.txt(
                568.,
                23.,
                13.,
                STEEL,
                NORMAL,
                "Welds carry loads and heat. Fuel routing stays the same.",
            );
        }
        let cancel = key(g, rect(g.w - 289., 11., 120., 40.), "Esc   Cancel", false);
        let apply = key(
            g,
            rect(g.w - 163., 11., 150., 40.),
            "Enter   Apply",
            changed,
        );
        let y = g.h - FOOT;
        plan.scope.draw(g);
        for (i, (color, label)) in [
            (BLUE, "New weld"),
            (MINT, "Installed"),
            (STEEL, "Skipped"),
            (AMBER, "Remove"),
            (RED, "Blocked"),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 23. + i as f32 * 126.;
            lamp(g, x, y + 22., color);
            g.txt(x + 15., y + 14., 13., WHITE, BOLD, label);
        }
        g.right(
            g.w - 22.,
            y + 14.,
            13.,
            WHITE,
            NORMAL,
            "Right-drag to orbit     Scroll to zoom     C to reset",
        );
        if cancel || g.hit(27) || (already_open && g.hit(b'V')) {
            return;
        }
        if apply || g.hit(13) {
            if changed {
                match plan.edit(&self.craft, self.revision) {
                    Ok(craft) => {
                        let report = craft.check();
                        self.commit(craft, report, self.selected);
                        self.notify("Welds updated");
                    }
                    Err(problem) => self.notify(problem),
                }
            }
        } else {
            self.welding = Some(plan);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};

    fn draw(e: &mut Editor, input: Input) -> Frame {
        let mut f = Frame::default();
        assert!(e.draw(&mut Canvas::new(&mut f, &input), 0.).is_none());
        f
    }

    fn click(e: &mut Editor, label: &str) -> Frame {
        let f = draw(e, test_input());
        let t = f.texts.iter().find(|t| t.text == label).unwrap();
        draw(
            e,
            Input {
                mx: t.x + 3.,
                my: t.y + 3.,
                pressed: true,
                ..test_input()
            },
        )
    }

    fn hit(e: &mut Editor, key: u8) {
        let mut input = test_input();
        input.hits[key as usize] = 1;
        draw(e, input);
    }

    #[test]
    fn sticky_mount_can_be_removed_and_rediscovered_with_find_contacts() {
        let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
        craft.weld_placement(&craft::Slots::one(1));
        let mut e = Editor::with_design(craft, "Contact", false);
        e.open_welds();
        assert_eq!(e.welding.as_ref().unwrap().rows.len(), 1);
        click(&mut e, "Clear all");
        hit(&mut e, 13);
        assert!(e.craft.welds().is_empty());
        e.open_welds();
        click(&mut e, "Find contacts");
        click(&mut e, "Select all");
        hit(&mut e, 13);
        assert_eq!(e.craft.welds(), [[0, 1]]);
        e.history(true);
        assert!(e.craft.welds().is_empty());
    }

    #[test]
    fn tapered_seams_select_and_apply_as_one_undoable_edit() {
        let craft = Craft::decode(include_str!("../../examples/tapered-weld.craft")).unwrap();
        for horizontal in [false, true] {
            let mut editor = Editor::with_design(craft.clone(), "Opposite tapers", horizontal);
            let history = editor.undo.len();
            editor.open_welds();
            let plan = editor.welding.as_ref().unwrap();
            assert_eq!(
                plan.rows.iter().map(|r| r.site.slots).collect::<Vec<_>>(),
                [[1, 4], [1, 6]]
            );
            assert!(
                plan.rows
                    .iter()
                    .all(|r| !r.site.blocked && !r.site.installed)
            );
            for (label, remaining) in [("01", 0), ("02", 2)] {
                let mut input = test_input();
                // Alt pressed after plain mouse-down must keep the pair.
                input.keys[crate::platform::ALT] = u8::from(label == "01");
                let f = draw(&mut editor, test_input());
                let marker = f
                    .texts
                    .iter()
                    .find(|t| t.text == label && t.x < input.width - WIDTH - 24. && t.y >= TOP)
                    .expect("seam marker inside the work area");
                draw(
                    &mut editor,
                    Input {
                        mx: marker.x + 6.,
                        my: marker.y + 7.,
                        pressed: true,
                        ..input
                    },
                );
                assert_eq!(editor.welding.as_ref().unwrap().pending(), (remaining, 0));
            }
            let selected = click(&mut editor, "Select all");
            assert!(selected.texts.iter().any(|t| t.text == "Pending: +2  -0"));
            assert_eq!(selected.texts.iter().filter(|t| t.text == "ADD").count(), 2);
            assert_eq!(editor.craft, craft);
            hit(&mut editor, 13);
            assert!(editor.welding.is_none());
            let welded = editor.craft.clone();
            assert_eq!(welded.welds(), [[1, 4], [1, 6]]);
            assert_eq!(editor.undo.len(), history + 1);
            editor.open_welds();
            let installed = draw(&mut editor, test_input());
            assert_eq!(
                installed.texts.iter().filter(|t| t.text == "KEEP").count(),
                2
            );
            hit(&mut editor, 27);
            hit(&mut editor, b'Z');
            assert_eq!(editor.craft, craft);
            hit(&mut editor, b'Y');
            assert_eq!(editor.craft, welded);
        }
    }

    #[test]
    fn physical_seam_toggle_batch_undo_and_stale_generation() {
        let mut editor = Editor::default();
        editor.replace(Craft::decode(include_str!("../../examples/weld-yard.craft")).unwrap());
        let before = editor.craft.clone();
        let live = Preview::new(&before, editor.report.instances(), editor.revision);
        let index = live.rows[0].site.slots;
        let mut frame = Frame::default();
        let mut draw = |e: &mut Editor, input: Input| {
            assert!(e.draw(&mut Canvas::new(&mut frame, &input), 0.).is_none());
        };
        let hit = |key: u8| {
            let mut input = test_input();
            input.hits[key as usize] = 1;
            input
        };
        draw(&mut editor, hit(b'V'));
        let mut input = test_input();
        input.hits[crate::platform::OPTION_CLICK] = 1;
        input.released = true;
        let camera = editor.view.camera(
            rect(0., TOP, input.width, input.height - TOP - FOOT),
            &editor.orbit,
        );
        let (mx, my) = project(&camera, live.rows[0].site.socket);
        draw(
            &mut editor,
            Input {
                mx,
                my,
                pressed: true,
                ..input
            },
        );
        assert_eq!(editor.craft, before);
        draw(&mut editor, hit(13));
        let welded = editor.craft.clone();
        assert_eq!(welded.welds().len(), 3);
        assert!(!welded.welds().contains(&index));
        draw(&mut editor, hit(b'Z'));
        assert_eq!(editor.craft, before);
        assert_eq!(
            live.edit(&editor.craft, editor.revision),
            Err("Weld preview expired")
        );
        draw(&mut editor, hit(b'Y'));
        draw(&mut editor, hit(b'V'));
        draw(&mut editor, hit(27));
        assert_eq!(editor.craft, welded);
    }
    #[test]
    fn reset_pending_welds_on_every_page_and_never_adds_history() {
        let tanks = "Ba".repeat(8);
        let base = Craft::decode(&format!("KSP7 0 {tanks}Da 0,90,0,2,0,0,{tanks}")).unwrap();
        let sites = base.weld_sites();
        assert!(sites.len() > PAGE);
        for craft in [base.clone(), base.with_welds(vec![sites[0].slots]).unwrap()] {
            let mut editor = Editor::default();
            editor.replace(craft.clone());
            let history = editor.undo.len();
            let assert_pending = |e: &mut Editor, add, remove| {
                assert_eq!(e.welding.as_ref().unwrap().pending(), (add, remove));
                assert!(
                    draw(e, test_input())
                        .texts
                        .iter()
                        .any(|t| t.text == format!("Pending: +{add}  -{remove}"))
                );
            };
            editor.open_welds();
            click(&mut editor, "Symmetry on");
            click(&mut editor, "Reset");
            let row = click(&mut editor, "01");
            let expected = if craft.welds().is_empty() {
                "Pending: +1  -0"
            } else {
                "Pending: +0  -1"
            };
            assert!(row.texts.iter().any(|t| t.text == expected));
            click(&mut editor, "Reset");
            click(&mut editor, ">");
            assert_eq!(editor.welding.as_ref().unwrap().page, 1);
            click(&mut editor, "Select all");
            assert_pending(
                &mut editor,
                sites.iter().filter(|s| !s.blocked).count() - craft.welds().len(),
                0,
            );
            click(&mut editor, "Reset");
            assert_pending(&mut editor, 0, 0);
            assert_eq!(editor.welding.as_ref().unwrap().page, 1);
            click(&mut editor, "Clear all");
            assert_pending(&mut editor, 0, craft.welds().len());
            click(&mut editor, "Reset");
            assert_pending(&mut editor, 0, 0);
            let mut input = test_input();
            input.hits[13] = 1;
            draw(&mut editor, input);
            assert!(editor.welding.is_none());
            assert_eq!(editor.craft, craft);
            assert_eq!(editor.undo.len(), history);
        }

        let mut editor = Editor::default();
        editor.replace(Craft::decode("KSP7 0 BaEaBaDa 0,90,0,1,0,0,BaBa").unwrap());
        editor.open_welds();
        let mut f = Frame::default();
        for (x, y) in [
            (test_input().width - WIDTH - 12. + 50., TOP + 14. + 58.), // Select all
            (test_input().width - WIDTH - 12. + 60., TOP + 14. + 145.), // blocked row
            (test_input().width - WIDTH - 12. + 220., TOP + 14. + 58.), // Reset
        ] {
            let input = Input {
                mx: x,
                my: y,
                pressed: true,
                ..test_input()
            };
            assert!(editor.draw(&mut Canvas::new(&mut f, &input), 0.).is_none());
            let preview = editor.welding.as_ref().unwrap();
            assert!(preview.rows.iter().all(|r| r.site.blocked && !r.selected));
            assert_eq!(preview.pending(), (0, 0));
        }
    }

    #[test]
    fn partial_mirror_contacts_restore_remove_and_undo_without_changing_other_seams() {
        let empty = Craft::decode("KSP8 0 BaBa 0,90,0,m2,0,0,Ba").unwrap();
        let partial = empty.with_welds(vec![[0, 1], [0, 2]]).unwrap();
        let mut e = Editor::with_design(partial.clone(), "Mirrored contacts", true);
        e.open_welds();
        assert_eq!(e.welding.as_ref().unwrap().rows.len(), 3);
        let f = click(&mut e, "03");
        assert!(f.texts.iter().any(|t| t.text == "2 matching seams"));
        assert_eq!(e.welding.as_ref().unwrap().pending(), (1, 0));
        click(&mut e, "Reset");
        assert_eq!(e.welding.as_ref().unwrap().pending(), (0, 0));
        click(&mut e, "02");
        assert_eq!(e.welding.as_ref().unwrap().pending(), (0, 1));
        click(&mut e, "03");
        hit(&mut e, 13);
        assert_eq!(e.craft.welds(), [[0, 1], [0, 2], [0, 3]]);
        let restored = e.craft.clone();
        assert_eq!(Craft::decode(&restored.encode()).unwrap(), restored);
        hit(&mut e, b'Z');
        assert_eq!(e.craft, partial);
        hit(&mut e, b'Y');
        assert_eq!(e.craft, restored);
        e.open_welds();
        click(&mut e, "02");
        hit(&mut e, 13);
        assert_eq!(e.craft.welds(), [[0, 1]]);
        e.open_welds();
        click(&mut e, "Find contacts");
        click(&mut e, "03");
        hit(&mut e, 13);
        assert_eq!(e.craft, restored);
    }

    #[test]
    fn seam_groups_cross_pages_and_reject_missing_or_blocked_members() {
        let tanks = "Ba".repeat(5);
        let craft = Craft::decode(&format!("KSP7 0 {tanks} 0,90,0,6,0,0,{tanks}")).unwrap();
        let mut e = Editor::with_design(craft, "Six columns", false);
        e.open_welds();
        click(&mut e, "Reset");
        let plan = e.welding.as_ref().unwrap();
        let i = (0..PAGE)
            .find(|&i| {
                plan.targets(&e, i, true)
                    .is_ok_and(|v| v.len() == 6 && v.iter().any(|&j| j >= PAGE))
            })
            .unwrap();
        let label = format!("{:02}", i + 1);
        let group = plan.targets(&e, i, true).unwrap();
        click(&mut e, &label);
        assert_eq!(e.welding.as_ref().unwrap().pending(), (6, 0));
        click(&mut e, &label);
        assert_eq!(e.welding.as_ref().unwrap().pending(), (0, 0));
        let last = *group.iter().max().unwrap();
        e.welding.as_mut().unwrap().rows[last].site.blocked = true;
        let f = click(&mut e, &label);
        assert!(
            f.texts
                .iter()
                .any(|t| t.text == "Copy blocked by a separator")
        );
        assert_eq!(e.welding.as_ref().unwrap().pending(), (0, 0));
        e.welding.as_mut().unwrap().rows.remove(last);
        let f = click(&mut e, &label);
        assert!(f.texts.iter().any(|t| t.text.contains("No matching seam")));
        assert_eq!(e.welding.as_ref().unwrap().pending(), (0, 0));
        click(&mut e, "Symmetry on");
        click(&mut e, &label);
        assert_eq!(e.welding.as_ref().unwrap().pending(), (1, 0));
    }
}
