//! Front door for the game. Browsing or failing to open another world never
//! replaces the live one. The title scene is a private, stationary preview.
use super::{Game, Screen, draw::*, editor, graphics, mission::World, platform, spatial};
use astral_explorers::{craft::Craft, flight::Flight};

mod multiplayer;
pub(crate) use multiplayer::Connection;
mod scenarios;
use scenarios::Scenario;

const WIDTH: f32 = 456.;
const ROWS: usize = 7;

#[derive(Default)]
pub(crate) struct Menu {
    page: Page,
    root_focus: usize,
    scenario_focus: usize,
    pointer: Option<(f32, f32)>,
    solo: bool,
    notice: Option<&'static str>,
    pending: Option<World>,
    scene: Option<Box<Flight>>,
    lobby: Option<Box<multiplayer::Lobby>>,
}

#[derive(Default)]
enum Page {
    #[default]
    Main,
    New(editor::TextField<()>, Vec<String>),
    Load(Vec<String>, editor::Scroll, usize),
    Multiplayer,
    Disconnect,
    Scenarios,
    Prepare(Scenario, Box<editor::Editor>),
    MoonLanding(Box<Flight>),
    Strike {
        focus: usize,
        preview: scenarios::ImpactPreview,
    },
    Settings,
}

#[derive(Clone, Copy)]
enum Choice {
    Resume,
    New,
    Load,
    Multiplayer,
    Disconnect,
    Scenarios,
    Settings,
}

impl Menu {
    fn show(&mut self, page: Page) {
        self.page = page;
        self.pointer = None;
        self.notice = None;
    }

    pub fn settings(&mut self) {
        self.show(Page::Settings);
    }

    pub fn notify(&mut self, message: &'static str) {
        self.notice = Some(message);
    }

    fn backdrop(&mut self, g: &mut Canvas, elapsed: f32) {
        let ship = self.scene.get_or_insert_with(|| {
            let mut ship = Flight::try_new(&Craft::rcs_trainer()).expect("stock orbital craft");
            ship.orbit_test();
            Box::new(ship)
        });
        let mut camera = spatial::FlightCamera::default();
        camera.set_view("auto", 1.4).unwrap();
        g.scene(1, rect(0., 0., g.w, g.h), elapsed);
        let area = rect(g.w * 0.4, 0., g.w * 0.6, g.h);
        spatial::pilot(g, area, &mut camera, ship.display_group(), ship);
        let end = (g.w * 0.63).max(WIDTH + 215.);
        g.quad(
            [(0., 0.), (end, 0.), (end, g.h), (0., g.h)],
            [0x030811f2, 0x03081100, 0x03081100, 0x030811f2],
        );
    }

    fn root(&mut self, g: &mut Canvas, x: f32, current: &str, online: bool) -> Option<Choice> {
        use Choice::*;
        let choices: &[Choice] = if online {
            &[Resume, Settings, Disconnect]
        } else if self.solo {
            &[Resume, New, Load, Multiplayer, Scenarios, Settings]
        } else {
            &[New, Load, Multiplayer, Scenarios, Settings]
        };
        let y = (g.h - 186. - 72. * choices.len() as f32) * 0.49;
        title(g, x, y);
        if g.hit(27) {
            return (self.solo || online).then_some(Resume);
        }
        navigate(g, &mut self.root_focus, choices.len());
        let moved = pointer_moved(&mut self.pointer, g);
        let button = |i: usize| rect(x, y + 186. + i as f32 * 72., WIDTH, 62.);
        if moved && let Some(i) = (0..choices.len()).find(|&i| g.over(button(i))) {
            self.root_focus = i;
        }
        let mut action = None;
        for (i, &choice) in choices.iter().enumerate() {
            let r = button(i);
            let (label, detail) = match choice {
                Resume if online => ("Resume", "Multiplayer session"),
                Resume => ("Resume", current),
                New => ("New World", "Start a space program"),
                Load => ("Load World", "Open a saved fleet"),
                Multiplayer => ("Multiplayer", "Join or host a LAN game"),
                Disconnect => ("Disconnect", "Leave the current session"),
                Scenarios => ("Scenarios", "Practice flights, docking and rover driving"),
                Settings => ("Settings", "Graphics and interface"),
            };
            let active = i == self.root_focus;
            let ink = plate(g, r, active);
            icon(
                g,
                choice,
                r.x + 35.,
                r.cy(),
                if active { INK } else { GOLD },
            );
            g.txt(r.x + 69., r.y + 8., 20., ink, BOLD, label);
            g.txt(
                r.x + 69.,
                r.y + 34.,
                15.,
                if active { 0x433419ff } else { MUTED },
                NORMAL,
                crate::center::fit(detail, r.w - 114., 15., NORMAL),
            );
            if g.clicked(r) || active && g.hit(13) {
                self.root_focus = i;
                action = Some(choice);
            }
        }
        action
    }
}

fn title(g: &mut Canvas, x: f32, y: f32) {
    g.triangle((x, y + 74.), (x + 36., y + 8.), (x + 30., y + 54.), GOLD);
    g.triangle(
        (x + 36., y + 8.),
        (x + 68., y + 74.),
        (x + 40., y + 56.),
        GOLD,
    );
    g.line((x + 7., y + 62.), (x + 60., y + 28.), 4., GOLD);
    for (label, left, top, size) in [
        ("ASTRAL", x + 87., y - 2., 76.),
        ("EXPLORERS", x + 3., y + 84., 41.),
    ] {
        let width = platform::measure(label, size * g.scale, BOLD) / g.scale;
        let gap = (x + WIDTH - 5. - left - width) / (label.len() - 1) as f32;
        let mut pen = left;
        for i in 0..label.len() {
            let glyph = &label[i..i + 1];
            g.txt(pen, top, size, WHITE, BOLD, glyph);
            pen += gap + platform::measure(glyph, size * g.scale, BOLD) / g.scale;
        }
    }
}

fn icon(g: &mut Canvas, item: Choice, x: f32, y: f32, c: Color) {
    match item {
        Choice::Resume => g.triangle((x - 7., y - 11.), (x + 11., y), (x - 7., y + 11.), c),
        Choice::New => {
            g.ring(x, y, 12., 1.8, c);
            g.line((x - 6., y), (x + 6., y), 2., c);
            g.line((x, y - 6.), (x, y + 6.), 2., c);
        }
        Choice::Load => {
            for (a, b) in [
                ((-12., 9.), (-12., -10.)),
                ((-12., -10.), (-4., -10.)),
                ((-4., -10.), (0., -6.)),
                ((0., -6.), (10., -6.)),
                ((10., -6.), (10., -2.)),
                ((-12., 9.), (-9., -2.)),
                ((-9., -2.), (13., -2.)),
                ((13., -2.), (10., 9.)),
                ((10., 9.), (-12., 9.)),
            ] {
                g.line((x + a.0, y + a.1), (x + b.0, y + b.1), 2., c);
            }
        }
        Choice::Multiplayer => {
            for (dx, dy) in [(-5., 0.), (7., -2.)] {
                g.ring(x + dx, y - 5. + dy, 4., 1.9, c);
                g.arc(
                    (x + dx, y + 10. + dy),
                    7.,
                    std::f32::consts::PI,
                    std::f32::consts::TAU,
                    2.,
                    c,
                );
            }
        }
        Choice::Disconnect => {
            g.line((x - 10., y - 10.), (x + 10., y + 10.), 2., c);
            g.line((x - 10., y + 10.), (x + 10., y - 10.), 2., c);
        }
        Choice::Scenarios => {
            g.line((x - 8., y + 12.), (x - 8., y - 12.), 2., c);
            g.triangle((x - 7., y - 12.), (x + 12., y - 6.), (x - 7., y + 1.), c);
            g.line((x - 13., y + 12.), (x - 3., y + 12.), 2., c);
        }
        Choice::Settings => {
            for (dx, dy) in [(-5., -9.), (5., 0.), (-3., 9.)] {
                g.line((x - 12., y + dy), (x + 12., y + dy), 1.7, c);
                g.circle(x + dx, y + dy, 3.5, c);
            }
        }
    }
}

fn plate(g: &mut Canvas, r: Rect, active: bool) -> Color {
    let (top, bottom, ink) = if active {
        (0xffd474ff, 0xf6b443ff, INK)
    } else {
        (0x223244e8, 0x142232ed, WHITE)
    };
    bevel(g, r, 5., top, bottom);
    let (x, y) = (r.right() - 25., r.cy());
    g.line((x - 3., y - 6.), (x + 3., y), 2., ink);
    g.line((x + 3., y), (x - 3., y + 6.), 2., ink);
    ink
}

// Opening a submenu should not move the highlight under a stationary mouse.
// A click is always honored, including on the first frame.
fn pointer_moved(previous: &mut Option<(f32, f32)>, g: &Canvas) -> bool {
    let pointer = (g.mx, g.my);
    previous.replace(pointer).is_some_and(|p| p != pointer)
}

fn navigate(g: &Canvas, focus: &mut usize, count: usize) {
    if g.i.hits[platform::UP] != 0 {
        *focus = (*focus + count - 1) % count;
    } else if g.i.hits[platform::DOWN] != 0 {
        *focus = (*focus + 1) % count;
    }
}

fn heading(g: &mut Canvas, x: f32, y: f32, text: &str) {
    g.txt(x, y, 15., GOLD, BOLD, "ASTRAL EXPLORERS");
    g.txt(x, y + 29., 38., WHITE, BOLD, text);
}

fn back(g: &mut Canvas, x: f32, y: f32) -> bool {
    key(g, rect(x, y, 132., 44.), "Back   Esc", false) || g.hit(27)
}

impl Game {
    pub(super) fn main_menu(&mut self) {
        if matches!(self.screen, Screen::Center) && self.lan.is_none() {
            self.menu.solo = true;
        }
        // A fresh trip from the game focuses Resume when available. Back
        // within the title screen keeps each list's previous selection.
        self.menu.root_focus = 0;
        self.menu.show(Page::Main);
        self.screen = Screen::Menu;
    }

    fn world_page(&mut self, new: bool) {
        let names = match self.world.names() {
            Ok(names) => names,
            Err(error) => return self.menu.notify(error),
        };
        if new {
            let suggestion = (1..)
                .map(|n| {
                    if n == 1 {
                        "Home".to_owned()
                    } else {
                        format!("World {n}")
                    }
                })
                .find(|s| !names.iter().any(|name| name.eq_ignore_ascii_case(s)))
                .unwrap();
            self.menu
                .show(Page::New(editor::TextField::new((), &suggestion), names));
        } else {
            self.menu
                .show(Page::Load(names, editor::Scroll::default(), 0));
        }
    }

    pub(super) fn draw_main_menu(&mut self, g: &mut Canvas) {
        if matches!(self.menu.page, Page::Multiplayer) {
            self.draw_multiplayer(g);
            return;
        }
        if matches!(self.menu.page, Page::MoonLanding(_)) {
            self.draw_moon_landing(g);
            return;
        }
        if matches!(self.menu.page, Page::Strike { .. }) {
            self.draw_strike(g);
            return;
        }
        if matches!(self.menu.page, Page::Prepare(..)) {
            self.draw_preparation(g);
            return;
        }
        self.menu.backdrop(g, self.elapsed);
        g.f.scene[18] = self.clouds as u8 as f32;
        let x = (g.w * 0.095).min(240.);
        if let Some(next) = self.menu.pending.as_mut() {
            g.txt(x, g.h * 0.5, 24., WHITE, BOLD, next.progress());
            match next.poll() {
                Err(error) => {
                    self.menu.pending = None;
                    self.menu.notify(error);
                }
                Ok(_) if !next.busy() => {
                    self.world = self.menu.pending.take().unwrap();
                    self.menu.show(Page::Main);
                    self.home();
                }
                _ => {}
            }
            return;
        }
        let mut request = None;
        match &mut self.menu.page {
            Page::Main => match self.menu.root(g, x, self.world.name(), self.lan.is_some()) {
                Some(Choice::Resume) => self.home(),
                Some(Choice::New) => self.world_page(true),
                Some(Choice::Load) => self.world_page(false),
                Some(Choice::Multiplayer) => self.menu.multiplayer(),
                Some(Choice::Disconnect) => self.menu.show(Page::Disconnect),
                Some(Choice::Scenarios) => self.scenarios(),
                Some(Choice::Settings) => self.menu.settings(),
                None => {}
            },
            Page::Scenarios => self.draw_scenarios(g, x),
            Page::Disconnect => self.confirm_disconnect(g, x),
            Page::Multiplayer | Page::Prepare(..) | Page::MoonLanding(_) | Page::Strike { .. } => {
                unreachable!()
            }
            Page::New(field, names) => {
                let y = g.h * 0.5 - 171.;
                heading(g, x, y, "New World");
                g.txt(x, y + 116., 16., WHITE, BOLD, "World name");
                field.input(g, rect(x, y + 156., WIDTH, 46.));
                if g.i.text_edits[0] != 0 {
                    self.menu.notice = None;
                }
                if let Some(error) = field.error {
                    g.txt(x, y + 220., 15., RED, BOLD, error);
                } else {
                    g.txt(
                        x,
                        y + 220.,
                        15.,
                        MUTED,
                        NORMAL,
                        "Each world keeps its own fleet and flight save.",
                    );
                }
                if back(g, x, y + 286.) {
                    self.menu.show(Page::Main);
                } else if (key(
                    g,
                    rect(x + WIDTH - 190., y + 286., 190., 44.),
                    "Create World",
                    field.error.is_none(),
                ) || g.hit(13))
                    && field.error.is_none()
                {
                    if names
                        .iter()
                        .any(|name| name.eq_ignore_ascii_case(field.text.trim()))
                    {
                        self.menu.notify("A world with that name already exists");
                    } else {
                        request = Some((field.text.clone(), true));
                    }
                }
            }
            Page::Load(names, scroll, f) => {
                let height = if names.is_empty() { 254. } else { 506. };
                let y = (g.h - height - 44.) * 0.5;
                heading(g, x, y, "Load World");
                if names.is_empty() {
                    g.txt(x, y + 103., 17., MUTED, NORMAL, "No saved worlds yet.");
                    if key(g, rect(x, y + 155., 190., 44.), "New World", true)
                        || g.hit(13) && !g.hit(27)
                    {
                        self.world_page(true);
                    }
                } else {
                    let list = rect(x, y + 105., WIDTH, ROWS as f32 * 54.);
                    let moved = pointer_moved(&mut self.menu.pointer, g);
                    let old = *f;
                    navigate(g, f, names.len());
                    if old != *f {
                        scroll.show_row(*f, ROWS);
                    }
                    let start = scroll.scroll_rows(
                        g,
                        list,
                        rect(list.right() - 14., list.y, 14., list.h - 6.),
                        names.len(),
                        ROWS,
                    );
                    *f = (*f).clamp(start, start + ROWS - 1);
                    for (i, name) in names.iter().enumerate().skip(start).take(ROWS) {
                        let r = rect(x, list.y + 54. * (i - start) as f32, WIDTH - 23., 48.);
                        if moved && g.over(r) {
                            *f = i;
                        }
                        let ink = plate(g, r, i == *f);
                        editor::fitted_label(
                            g,
                            (r.x + 18., r.y + 13.),
                            r.right() - 48.,
                            17.,
                            ink,
                            BOLD,
                            name,
                        );
                        if g.clicked(r) || i == *f && g.hit(13) {
                            request = Some((name.clone(), false));
                        }
                    }
                }
                if back(g, x, y + height) {
                    self.menu.show(Page::Main);
                    return;
                }
            }
            Page::Settings => {
                let y = g.h * 0.5 - 235.;
                heading(g, x, y, "Settings");
                graphics::settings(
                    g,
                    rect(x, y + 104., 370., graphics::HEIGHT),
                    &mut self.clouds,
                );
                if back(g, x, y + 409.) {
                    self.menu.show(Page::Main);
                }
            }
        }
        if let Some((name, new)) = request {
            match self.world.select(&name, new) {
                Ok(world) => self.menu.pending = Some(world),
                Err(error) => self.menu.notify(error),
            }
        }
        if let Some(error) = self.menu.notice {
            let left = if matches!(self.menu.page, Page::Scenarios) {
                x + 150.
            } else {
                x
            };
            editor::fitted_label(g, (left, g.h - 57.), x + WIDTH + 34., 16., RED, BOLD, error);
        }
    }
}

#[cfg(test)]
mod tests;
