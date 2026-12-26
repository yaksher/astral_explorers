//! VAB titles are filenames. Changing a design's title in the bay never
//! moves a file. Only an explicit rename in the load list does that.
use super::*;
use crate::platform::{DOUBLE_CLICK, DOWN, LEFT, RIGHT, SHIFT, UP, measure};
use files::SaveError;
#[path = "builtins.rs"]
mod builtins;
use builtins::EXAMPLES;

#[derive(Clone)]
pub(super) struct Title {
    pub text: String,
    // An unsaved title must never silently overwrite an existing design.
    saved: bool,
}

impl Title {
    pub(super) fn new(text: &str) -> Self {
        Self {
            text: text.into(),
            saved: false,
        }
    }

    fn renamed(&mut self, old: &str, new: &str) {
        if self.saved && self.text == old {
            self.text = new.into();
        }
    }
}

pub(super) enum Dialog {
    Edit(Field<Purpose>),
    Browse(Box<Browser>),
    Replace(String),
}

pub(super) enum Purpose {
    FindParts,
    Title,
    SaveAs,
    Rename(Box<Browser>),
}

pub(crate) struct Field<P> {
    purpose: P,
    pub(crate) text: String,
    cursor: usize,
    selected: bool,
    pub(crate) error: Option<&'static str>,
}

// The two views can contain the same name. Keep independent selection,
// type-ahead and scroll state, and never pass a built-in to a file operation.
pub(super) struct Browser {
    saved: List,
    examples: List,
    show_examples: bool,
}

struct List {
    names: Vec<String>,
    prefix: String,
    scroll: catalogue::Scroll,
    selected: usize,
    error: Option<&'static str>,
}

const ROWS: usize = 8;

impl Editor {
    fn set_title(&mut self, name: &str, saved: bool) {
        if name != self.title.text {
            self.remember(self.craft.clone());
            self.title.text = name.into();
        }
        self.title.saved = saved;
    }

    pub(super) fn find_parts(&mut self) {
        self.dialog = Some(Dialog::Edit(Field::new(
            Purpose::FindParts,
            &self.part_query,
        )));
    }

    pub(super) fn edit_title(&mut self, save_as: bool) {
        let purpose = if save_as {
            Purpose::SaveAs
        } else {
            Purpose::Title
        };
        self.dialog = Some(Dialog::Edit(Field::new(purpose, &self.title.text)));
    }

    pub(super) fn browse(&mut self) {
        self.open_library(false);
    }

    pub(crate) fn browse_examples(&mut self) {
        self.open_library(true);
    }

    fn open_library(&mut self, show_examples: bool) {
        let preferred = &self.title.text;
        let saved = List::new(self.library.names(), preferred);
        // First-time players can load a craft immediately. Keep any folder
        // error visible when opening the personal library.
        let show_examples = show_examples || (saved.names.is_empty() && saved.error.is_none());
        let examples = List::new(
            Ok(EXAMPLES.iter().map(|e| e.name.to_owned()).collect()),
            preferred,
        );
        self.dialog = Some(Dialog::Browse(Box::new(Browser {
            saved,
            examples,
            show_examples,
        })));
    }

    pub(super) fn persist(&mut self) {
        let name = self.title.text.clone();
        self.write_design(&name, self.title.saved);
    }

    fn write_design(&mut self, name: &str, replace: bool) {
        match self.library.save(name, &self.craft, replace) {
            Ok(()) => {
                self.set_title(name, true);
                self.notify("Design saved");
            }
            Err(SaveError::Exists) => self.dialog = Some(Dialog::Replace(name.into())),
            Err(SaveError::Other(reason)) => {
                let mut field = Field::new(Purpose::SaveAs, name);
                field.error = Some(reason);
                self.dialog = Some(Dialog::Edit(field));
            }
        }
    }

    fn rename_file(&mut self, old: &str, name: &str) -> Result<(), &'static str> {
        self.library
            .rename(old, name)
            .map_err(|error| match error {
                SaveError::Exists => "That name is already taken",
                SaveError::Other(reason) => reason,
            })?;
        self.title.renamed(old, name);
        for (_, _, title) in self.undo.iter_mut().chain(&mut self.redo) {
            title.renamed(old, name);
        }
        self.rendezvous.target_title.renamed(old, name);
        self.browse();
        if let Some(Dialog::Browse(browser)) = &mut self.dialog
            && let Some(i) = browser.saved.names.iter().position(|n| n == name)
        {
            browser.saved.select(i);
        }
        Ok(())
    }

    fn cancel_field(&mut self, f: Field<Purpose>) {
        if let Purpose::Rename(list) = f.purpose {
            self.dialog = Some(Dialog::Browse(list));
        }
    }

    fn load_choice(&mut self, craft: Craft, title: Title) -> Result<(), &'static str> {
        let pair = self.rendezvous.open();
        self.replace(craft);
        self.title = title;
        if pair && let Err(error) = self.open_rendezvous() {
            self.history(true);
            return Err(error);
        }
        Ok(())
    }

    pub(crate) fn picking_craft(&self) -> bool {
        self.dialog.is_some()
    }

    // Scenario and multiplayer setup use a private design and a read-only
    // browser. The last active workbench is also a valid source for a copy.
    pub(crate) fn draw_dialog(&mut self, g: &mut Canvas, time: f32, bench: Option<&Editor>) {
        let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
        g.scene(0, bay, time);
        self.view
            .draw_assembly(g, bay, &self.orbit, &self.craft, &self.report);
        g.fill(bay, 0x02080e90);
        rails(g);
        g.txt(
            26.,
            20.,
            17.,
            WHITE,
            BOLD,
            if bench.is_some() {
                "SELECT CRAFT"
            } else if self.is_hangar() {
                "PLANE HANGAR"
            } else {
                "VEHICLE ASSEMBLY"
            },
        );
        g.right(g.w - 26., 22., 14., STEEL, BOLD, &self.title.text);
        if let Some(editor) = bench {
            g.center(
                g.w * 0.5,
                g.h - 30.,
                13.,
                STEEL,
                MONO,
                format_args!("Current workbench   /   {}", editor.design_name()),
            );
        } else {
            g.center(g.w * 0.5, g.h - 30., 12., STEEL, MONO, "ESC   Cancel");
        }
        // Dispatch before the bay shortcuts. A click or Enter used to finish
        // editing must never also pick a part, stage, or launch the craft.
        let dialog = self.dialog.take().unwrap();
        if g.hit(27) {
            if let Dialog::Edit(f) = dialog {
                self.cancel_field(f);
            }
            return;
        }
        match dialog {
            Dialog::Edit(mut f) => {
                let (heading, action, hint) = match f.purpose {
                    Purpose::FindParts => (
                        "Find parts",
                        "Find",
                        "Search all categories by full or short part name.",
                    ),
                    Purpose::Title => (
                        "Craft name",
                        "Apply",
                        "Change the title in the bay. Saved copies keep their names.",
                    ),
                    Purpose::SaveAs => (
                        "Save craft as",
                        "Save",
                        "Save a separate copy and keep editing it.",
                    ),
                    Purpose::Rename(_) => (
                        "Rename saved craft",
                        "Rename",
                        "Change the name of the saved file.",
                    ),
                };
                let r = window(g, heading, 218.);
                let input = rect(r.x + 20., r.y + 66., r.w - 40., 44.);
                f.input(g, input);
                let name = f.text.trim();
                let error = f.error.or_else(|| {
                    if matches!(f.purpose, Purpose::FindParts) {
                        None
                    } else {
                        files::validate(name).err()
                    }
                });
                g.txt(
                    input.x,
                    input.bottom() + 10.,
                    13.,
                    if error.is_some() { AMBER } else { STEEL },
                    NORMAL,
                    error.unwrap_or(hint),
                );
                if key(g, button(r, 1), "Cancel", false) {
                    self.cancel_field(f);
                    return;
                }
                if matches!(f.purpose, Purpose::FindParts) && key(g, button(r, 2), "Clear", false) {
                    self.filter_parts("").expect("empty search");
                    return;
                }
                let accept = key(g, button(r, 0), action, error.is_none());
                if (accept || g.hit(13)) && error.is_none() {
                    match &f.purpose {
                        Purpose::FindParts => {
                            if let Err(reason) = self.filter_parts(name) {
                                f.error = Some(reason);
                                self.dialog = Some(Dialog::Edit(f));
                            }
                        }
                        Purpose::Title => {
                            if name != self.title.text {
                                self.set_title(name, false);
                            }
                        }
                        Purpose::SaveAs => self.write_design(name, false),
                        Purpose::Rename(browser) => {
                            let list = &browser.saved;
                            if let Err(reason) = self.rename_file(&list.names[list.selected], name)
                            {
                                f.error = Some(reason);
                                self.dialog = Some(Dialog::Edit(f));
                            }
                        }
                    }
                } else {
                    self.dialog = Some(Dialog::Edit(f));
                }
            }
            Dialog::Replace(name) => {
                let r = window(g, "Replace saved craft?", 210.);
                filename(g, r.x + 20., r.y + 70., r.right() - 20., 16., WHITE, &name);
                g.txt(
                    r.x + 20.,
                    r.y + 105.,
                    13.,
                    AMBER,
                    NORMAL,
                    "Replacing this file will overwrite the saved design.",
                );
                if key(g, button(r, 0), "Replace", false) {
                    self.write_design(&name, true);
                } else if key(g, button(r, 1), "Save As", false) {
                    self.dialog = Some(Dialog::Edit(Field::new(Purpose::SaveAs, &name)));
                } else if !key(g, button(r, 2), "Cancel", false) {
                    self.dialog = Some(Dialog::Replace(name));
                }
            }
            Dialog::Browse(mut browser) => {
                let r = window(g, "Load craft", 506.);
                let tab = |x| rect(r.x + x, r.y + 10., 100., 34.);
                if g.hit(b'\t') {
                    browser.show_examples = !browser.show_examples;
                }
                if key(g, tab(193.), "Saved", !browser.show_examples) {
                    browser.show_examples = false;
                }
                if key(g, tab(297.), "Examples", browser.show_examples) {
                    browser.show_examples = true;
                }
                let examples = browser.show_examples;
                let list = if examples {
                    &mut browser.examples
                } else {
                    &mut browser.saved
                };
                let double_click = list.draw(g, r, examples);
                if key(g, button(r, 2), "Cancel", false) {
                    return;
                }
                if let Some(editor) = bench
                    && key(g, button(r, 1), "Use workbench", false)
                {
                    if let Err(why) = editor.report.stages() {
                        list.error = Some(why);
                        self.dialog = Some(Dialog::Browse(browser));
                    } else if let Err(error) =
                        self.load_choice(editor.craft.clone(), Title::new(editor.design_name()))
                    {
                        list.error = Some(error);
                        self.dialog = Some(Dialog::Browse(browser));
                    }
                    return;
                }
                if let Some(name) = list
                    .names
                    .get(list.selected)
                    .filter(|name| list.matches(name))
                {
                    if bench.is_none() && !examples && key(g, button(r, 1), "Rename", false) {
                        let name = name.clone();
                        self.dialog =
                            Some(Dialog::Edit(Field::new(Purpose::Rename(browser), &name)));
                        return;
                    }
                    if key(g, button(r, 0), "Load", true) || g.hit(13) || double_click {
                        let result = if examples {
                            Craft::decode(EXAMPLES[list.selected].design)
                        } else {
                            self.library.load(name)
                        };
                        match result {
                            Ok(craft) => {
                                if bench.is_some()
                                    && let Err(error) = craft.check().stages()
                                {
                                    list.error = Some(error);
                                    self.dialog = Some(Dialog::Browse(browser));
                                    return;
                                }
                                let title = Title {
                                    text: name.clone(),
                                    saved: !examples,
                                };
                                if let Err(error) = self.load_choice(craft, title) {
                                    list.error = Some(error);
                                    self.dialog = Some(Dialog::Browse(browser));
                                    return;
                                }
                                self.notify(if examples {
                                    "Example loaded"
                                } else {
                                    "Design loaded"
                                });
                                return;
                            }
                            Err(reason) => list.error = Some(reason),
                        }
                    }
                }
                self.dialog = Some(Dialog::Browse(browser));
            }
        }
    }
}

fn window(g: &mut Canvas, heading: &str, height: f32) -> Rect {
    let r = rect((g.w - 560.) * 0.5, (g.h - height) * 0.5, 560., height);
    panel(g, r);
    lamp(g, r.x + 25., r.y + 28., AMBER);
    g.txt(r.x + 43., r.y + 15., 20., WHITE, BOLD, heading);
    g.fill(rect(r.x + 2., r.y + 53., r.w - 4., 1.), BLACK);
    r
}

/// Full saved names must fit even with a wide user-supplied font atlas.
/// Keep the ordinary size if it fits; shrink the display only, not the
/// filename or the row's hit box. Measure the actual scaled font size.
fn filename(g: &mut Canvas, x: f32, y: f32, right: f32, size: f32, color: Color, name: &str) {
    fitted_label(g, (x, y), right, size, color, MONO, name);
}

fn button(r: Rect, index: usize) -> Rect {
    rect(
        r.right() - 136. - index as f32 * 124.,
        r.bottom() - 54.,
        116.,
        36.,
    )
}

const FIELD_FONT: f32 = 16.;

// The MONO atlas can be overridden by a different font. Use the actual
// measured prefix positions instead of assuming every glyph is as wide
// as M. A field accepts at most MAX_NAME_CHARS, so even pointer clicks
// need only a short bounded scan and no temporary allocation.
struct FieldLayout {
    size: f32,
    width: f32,
}

impl FieldLayout {
    fn new(text: &str, available: f32, measure: impl Fn(&str, f32) -> f32) -> Self {
        let full = measure(text, FIELD_FONT);
        let size = if full > available && available > 0. {
            FIELD_FONT * (available / full)
        } else {
            FIELD_FONT
        };
        Self {
            size,
            width: if size == FIELD_FONT {
                full
            } else {
                measure(text, size)
            },
        }
    }

    fn caret(&self, text: &str, cursor: usize, measure: impl Fn(&str, f32) -> f32) -> f32 {
        measure(&text[..cursor], self.size)
    }

    fn nearest(&self, text: &str, x: f32, measure: impl Fn(&str, f32) -> f32) -> usize {
        let mut previous = 0;
        let mut position = 0.;
        for end in text
            .char_indices()
            .skip(1)
            .map(|(i, _)| i)
            .chain([text.len()])
        {
            let next = measure(&text[..end], self.size);
            // Ties go to the right, as in the old round-to-nearest behavior.
            if x < (position + next) * 0.5 {
                return previous;
            }
            previous = end;
            position = next;
        }
        text.len()
    }
}

impl<P> Field<P> {
    pub(crate) fn new(purpose: P, name: &str) -> Self {
        Self {
            purpose,
            text: name.into(),
            cursor: name.len(),
            selected: true,
            error: None,
        }
    }

    fn edit(&mut self, byte: u8) {
        self.error = None;
        match byte {
            1 => {
                self.selected = true;
                return;
            }
            2 => {
                self.cursor = if self.selected {
                    0
                } else {
                    self.text.floor_char_boundary(self.cursor.saturating_sub(1))
                }
            }
            6 => {
                self.cursor = if self.selected {
                    self.text.len()
                } else {
                    self.text
                        .ceil_char_boundary((self.cursor + 1).min(self.text.len()))
                }
            }
            8 | 127 | 32..=126 => {
                if self.selected {
                    self.text.clear();
                    self.cursor = 0;
                }
                match byte {
                    8 if self.cursor > 0 => {
                        self.cursor = self.text.floor_char_boundary(self.cursor.saturating_sub(1));
                        self.text.remove(self.cursor);
                    }
                    127 if self.cursor < self.text.len() => {
                        self.text.remove(self.cursor);
                    }
                    8 | 127 => {}
                    _ if self.text.chars().count() >= files::MAX_NAME_CHARS => {
                        self.error = Some("Use 48 characters or fewer")
                    }
                    _ => {
                        self.text.insert(self.cursor, char::from(byte));
                        self.cursor += 1;
                    }
                }
            }
            128.. => {
                self.error = Some("Use letters A-Z, numbers, spaces or punctuation");
                return;
            }
            _ => return,
        }
        self.selected = false;
    }

    pub(crate) fn input(&mut self, g: &mut Canvas, r: Rect) {
        let x = r.x + 12.;
        let available = r.w - 24.;
        let width = |s: &str, size| measure(s, size, MONO);
        if g.clicked(r) {
            let layout = FieldLayout::new(&self.text, available, width);
            self.selected = false;
            self.cursor = layout.nearest(&self.text, g.mx - x, width);
        }
        for &byte in &g.i.text_edits {
            if matches!(byte, 0 | 13 | 27) {
                break;
            }
            self.edit(byte);
        }
        let layout = FieldLayout::new(&self.text, available, width);
        bevel(g, r, 3., AMBER, AMBER);
        well(g, r.inset(1.));
        if self.selected {
            g.fill(rect(x - 1., r.y + 9., layout.width + 2., 26.), 0x325c78ff);
        } else {
            let caret = layout.caret(&self.text, self.cursor, width);
            g.fill(rect(x + caret, r.y + 10., 1.5, 24.), MINT);
        }
        g.txt(
            x,
            r.y + 11. + (FIELD_FONT - layout.size) * 0.5,
            layout.size,
            WHITE,
            MONO,
            &self.text,
        );
        g.right(
            r.right(),
            r.y - 45.,
            12.,
            STEEL,
            MONO,
            format_args!("{} / {}", self.text.chars().count(), files::MAX_NAME_CHARS),
        );
    }
}

impl List {
    fn new(names: Result<Vec<String>, &'static str>, preferred: &str) -> Self {
        let (names, error) = match names {
            Ok(names) => (names, None),
            Err(reason) => (Vec::new(), Some(reason)),
        };
        let selected = names.iter().position(|n| n == preferred).unwrap_or(0);
        let mut scroll = catalogue::Scroll::default();
        scroll.show_row(selected, ROWS);
        Self {
            names,
            prefix: String::new(),
            scroll,
            selected,
            error,
        }
    }

    fn matches(&self, name: &str) -> bool {
        name.get(..self.prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(&self.prefix))
    }

    // `browse` snapshots freshly listed, validated ASCII names in
    // case-fold order; spelling ties are contiguous in either sort policy.
    // A lower bound finds the same first matching row as the linear scan
    // without a separate index or a cached directory listing.
    fn first_prefix_match(&self) -> Option<usize> {
        if self.names.len() < 64 {
            return self.names.iter().position(|n| self.matches(n));
        }
        // Common broad prefixes match the very first row. Keep that
        // path cheap even for a large library.
        if self.names.first().is_some_and(|n| self.matches(n)) {
            return Some(0);
        }
        let mut folded = [0_u8; files::MAX_NAME_CHARS];
        let prefix = &mut folded[..self.prefix.len()];
        prefix.copy_from_slice(self.prefix.as_bytes());
        prefix.make_ascii_lowercase();
        let i = self.names.partition_point(|name| {
            name.bytes()
                .map(|c| c.to_ascii_lowercase())
                .cmp(prefix.iter().copied())
                .is_lt()
        });
        self.names.get(i).filter(|n| self.matches(n)).map(|_| i)
    }

    fn type_prefix(&mut self, edits: &[u8]) {
        let mut changed = false;
        for &b in edits {
            match b {
                0 | 13 | 27 => break,
                8 => changed |= self.prefix.pop().is_some(),
                32..=126 if self.prefix.len() < files::MAX_NAME_CHARS => {
                    self.prefix.push(char::from(b));
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            self.error = None;
            if !self.prefix.is_empty()
                && let Some(i) = self.first_prefix_match()
            {
                self.selected = i;
                self.scroll.show_row(i, ROWS);
            }
        }
    }

    fn select(&mut self, i: usize) {
        self.prefix.clear();
        self.selected = i.min(self.names.len().saturating_sub(1));
        self.scroll.show_row(self.selected, ROWS);
        self.error = None;
    }

    fn draw(&mut self, g: &mut Canvas, r: Rect, examples: bool) -> bool {
        let list = rect(r.x + 20., r.y + 68., r.w - 40., 42. * ROWS as f32);
        well(g, list);
        if self.names.is_empty() {
            g.center(
                r.cx(),
                list.cy() - 24.,
                16.,
                if self.error.is_some() { AMBER } else { WHITE },
                BOLD,
                self.error.unwrap_or("No saved craft"),
            );
            g.center(
                r.cx(),
                list.cy() + 5.,
                13.,
                STEEL,
                NORMAL,
                "Press Tab for example vehicles you can edit and fly.",
            );
            return false;
        }
        let step = isize::from(g.i.hits[DOWN] != 0) - isize::from(g.i.hits[UP] != 0);
        if g.i.hits[LEFT] != 0 {
            self.select(0);
        } else if g.i.hits[RIGHT] != 0 {
            self.select(self.names.len() - 1);
        } else if step != 0 {
            if g.i.keys[SHIFT] != 0 {
                let delta = step * ROWS as isize;
                self.scroll.move_rows(delta, self.names.len(), ROWS);
                self.select(self.selected.saturating_add_signed(delta));
            } else {
                self.select(self.selected.saturating_add_signed(step));
            }
        }
        self.type_prefix(&g.i.text_edits);
        let track = rect(list.right() - 14., list.y + 3., 13., list.h - 6.);
        let first = self
            .scroll
            .scroll_rows(g, list, track, self.names.len(), ROWS);
        let visible = self.selected.clamp(first, first + ROWS - 1);
        if self.selected != visible {
            self.select(visible);
        }
        let mut activate = false;
        for row in 0..ROWS.min(self.names.len()) {
            let i = first + row;
            let slot = rect(
                list.x + 3.,
                list.y + row as f32 * 42. + 2.,
                list.w - 18.,
                38.,
            );
            if g.clicked(slot) {
                self.select(i);
                activate = g.i.hits[DOUBLE_CLICK] != 0;
            }
            let selected = i == self.selected;
            if selected || g.over(slot) {
                let c = if selected { 0x2f5449ff } else { 0x39444aff };
                bevel(g, slot, 3., c, c);
            }
            let color = if selected { MINT } else { WHITE };
            toolbar_icon(g, FileAction::New, slot.x + 19., slot.cy(), color);
            let right = if examples {
                g.right(
                    slot.right() - 12.,
                    slot.y + 11.,
                    13.,
                    if selected { WHITE } else { STEEL },
                    NORMAL,
                    EXAMPLES[i].hint,
                );
                slot.right() - 24. - measure(EXAMPLES[i].hint, 13. * g.scale, NORMAL) / g.scale
            } else {
                slot.right() - 4.
            };
            filename(
                g,
                slot.x + 40.,
                slot.y + 9.,
                right,
                15.,
                color,
                &self.names[i],
            );
        }
        g.right(
            list.right(),
            r.y + 20.,
            13.,
            STEEL,
            MONO,
            format_args!("{} / {}", self.selected + 1, self.names.len()),
        );
        let (color, hint) = match self.error {
            Some(error) => (AMBER, error),
            None => {
                g.txt(
                    list.x,
                    list.bottom() + 5.,
                    13.,
                    STEEL,
                    NORMAL,
                    "Tab switches lists    Up/Down selects    Shift jumps a page",
                );
                if self.prefix.is_empty() {
                    (STEEL, "Type a name  /  Double-click or Enter to load")
                } else {
                    let matched = self.matches(&self.names[self.selected]);
                    let hint = format!(
                        "{}{}  /  Backspace",
                        if matched { "Find: " } else { "No match: " },
                        self.prefix
                    );
                    let size = (13. * list.w / measure(&hint, 13., NORMAL)).min(13.);
                    g.txt(
                        list.x,
                        list.bottom() + 22.,
                        size,
                        if matched { MINT } else { AMBER },
                        NORMAL,
                        hint,
                    );
                    return activate;
                }
            }
        };
        g.txt(list.x, list.bottom() + 22., 13., color, NORMAL, hint);
        activate
    }
}

#[cfg(test)]
#[path = "designs_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "designs_prefix_tests.rs"]
mod prefix_tests;
