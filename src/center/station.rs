//! The sidebar and orbital map use one visibility decision per frame.
use super::*;

const SIDEBAR: f32 = 380.;
const TOP: f32 = 75.;
const ROW: f32 = 62.;
const LIST_Y: f32 = 203.;
const FOOTER: f32 = 58.;
const DETAILS: f32 = 274.;
const CLEANUP: f32 = 384.;

pub(crate) struct Clock {
    pub mode: WarpMode,
    pub rate: Option<f64>,
    pub limit: (f64, &'static str),
    pub locked: Option<&'static str>,
}

#[derive(Clone, Copy)]
enum Filter {
    Craft,
    Debris,
    Status(Option<Situation>),
}

impl Filters {
    fn buttons() -> [(Rect, &'static str, Filter); 6] {
        [
            (rect(14., 118., 173., 36.), "Craft", Filter::Craft),
            (rect(193., 118., 173., 36.), "Debris", Filter::Debris),
            (rect(14., 160., 85., 30.), "All", Filter::Status(None)),
            (
                rect(103., 160., 85., 30.),
                "Landed",
                Filter::Status(Some(Situation::Landed)),
            ),
            (
                rect(192., 160., 85., 30.),
                "In space",
                Filter::Status(Some(Situation::Space)),
            ),
            (
                rect(281., 160., 85., 30.),
                "Active",
                Filter::Status(Some(Situation::Active)),
            ),
        ]
    }

    // Apply clicks before the map can draw or pick a filtered-out object.
    fn input(&mut self, g: &Canvas) -> bool {
        let Some((_, _, filter)) = Self::buttons().into_iter().find(|(r, _, _)| g.clicked(*r))
        else {
            return false;
        };
        match filter {
            Filter::Craft => self.hide_craft = !self.hide_craft,
            Filter::Debris => self.debris = !self.debris,
            Filter::Status(s) => self.situation = s,
        }
        true
    }

    fn draw(&self, g: &mut Canvas) {
        for (r, label, filter) in Self::buttons() {
            let on = match filter {
                Filter::Craft => !self.hide_craft,
                Filter::Debris => self.debris,
                Filter::Status(s) => self.situation == s,
            };
            key(g, r, label, on);
            if !matches!(filter, Filter::Status(_)) {
                let icon = if matches!(filter, Filter::Craft) {
                    Kind::Rocket
                } else {
                    Kind::Debris
                };
                icon.draw(
                    g,
                    (r.x + 23., r.cy()),
                    if on { GREEN } else { MUTED },
                    false,
                );
                lamp(g, r.right() - 15., r.cy(), if on { GREEN } else { DIM });
            }
        }
    }
}

fn capacity(h: f32, drawer: f32) -> usize {
    ((h - LIST_Y - FOOTER - drawer) / ROW).floor().max(1.) as usize
}

impl Center {
    pub(super) fn station_map_area(w: f32, h: f32) -> Rect {
        rect(SIDEBAR, TOP, w - SIDEBAR, h - TOP)
    }

    fn list_area(&self, height: f32) -> (Rect, usize) {
        let drawer = if self.cleanup {
            CLEANUP
        } else if self.selected.is_some() {
            DETAILS
        } else {
            0.
        };
        let count = capacity(height, drawer);
        (rect(12., LIST_Y, SIDEBAR - 39., ROW * count as f32), count)
    }

    fn select(&mut self, row: &Row, index: usize, height: f32) {
        self.selected = Some(row.id);
        self.cleanup = false;
        self.confirm = None;
        self.scroll.show_row(index, capacity(height, DETAILS));
    }

    pub(super) fn station(
        &mut self,
        g: &mut Canvas,
        rows: &[Row],
        lan: Option<usize>,
        flight: Option<&Flight>,
        clock: Option<Clock>,
    ) -> Option<Action> {
        if self.filters.input(g) {
            self.scroll = Scroll::default();
            self.confirm = None;
        }
        let visible: Vec<_> = rows.iter().filter(|r| self.filters.matches(r)).collect();
        if self.selected.is_some() && !visible.iter().any(|r| Some(r.id) == self.selected) {
            self.clear_selection();
        }
        // Hit-test the old layout before opening a drawer changes the list height.
        let (list, count) = self.list_area(g.h);
        let offset = g.my - list.y;
        let mut picked_row = false;
        if g.clicked(list) && offset % ROW < ROW - 4. {
            let i = self.scroll.first_row(visible.len(), count) + (offset / ROW) as usize;
            if let Some(row) = visible.get(i) {
                self.select(row, i, g.h);
                self.map
                    .get_or_insert_with(Default::default)
                    .focus_object(row.id);
                picked_row = true;
            }
        }
        let time = flight.map_or(0., |f| f.time);
        g.scene(2, rect(0., 0., g.w, g.h), time as f32);
        let area = Self::station_map_area(g.w, g.h);
        let map = self.map.get_or_insert_with(Default::default);
        if let Some(id) = map.draw(g, area, flight, &visible, self.selected)
            && let Some(i) = visible.iter().position(|r| r.id == id)
        {
            self.select(visible[i], i, g.h);
        }
        let hint = rect(area.x + 14., g.h - 42., 485., 30.);
        g.rounded(hint, 4., 0x071019db);
        g.center(
            hint.cx(),
            hint.y + 7.,
            12.,
            MUTED,
            NORMAL,
            if g.pointer.touch() {
                "Drag to orbit     /     Pinch or spread two fingers to zoom"
            } else {
                "Drag to orbit     Scroll to zoom     Double-click a world to focus     C to reset"
            },
        );

        title_bar(g, "TRACKING STATION");
        if key(
            g,
            rect(g.w - 203., 18., 185., 38.),
            "Space Center    Esc",
            false,
        ) {
            return Some(Action::CloseTracking);
        }
        if g.hit(27) {
            if self.confirm.is_some() {
                self.confirm = None;
            } else if self.cleanup {
                self.cleanup = false;
            } else {
                return Some(Action::CloseTracking);
            }
        }
        let warp = clock_strip(g, time, lan, clock);

        g.gradient(rect(0., TOP, SIDEBAR, g.h - TOP), 0x1e2a35ff, 0x101921ff);
        g.fill(rect(SIDEBAR - 1., TOP, 1., g.h - TOP), 0x536572ff);
        g.txt(16., 88., 13., BLUE, BOLD, "OBJECTS");
        g.right(
            SIDEBAR - 16.,
            88.,
            13.,
            MUTED,
            MONO,
            format_args!("SHOWING {} / {}", visible.len(), rows.len()),
        );
        self.filters.draw(g);
        let debris = rows
            .iter()
            .filter(|r| matches!(r.id, Id::Debris(_)))
            .count();
        let button = rect(14., g.h - FOOTER + 10., SIDEBAR - 28., 38.);
        if key(g, button, "Debris cleanup", self.cleanup) {
            self.cleanup = !self.cleanup;
            self.confirm = None;
        }
        g.right(
            button.right() - 14.,
            button.cy() - 7.,
            12.,
            MUTED,
            MONO,
            format_args!("{debris} total"),
        );
        // Consume the click so it cannot activate a newly exposed drawer button.
        let mx = g.mx;
        if picked_row {
            g.mx = -1.;
        }
        self.list(g, &visible, rows.is_empty());
        let footer = g.h - FOOTER;
        let action = if self.cleanup {
            self.cull(
                g,
                rect(0., footer - CLEANUP, SIDEBAR, CLEANUP),
                debris,
                lan.is_none_or(|id| id == 0),
            )
        } else if let Some(row) = visible
            .into_iter()
            .find(|row| Some(row.id) == self.selected)
        {
            self.details(g, rect(0., footer - DETAILS, SIDEBAR, DETAILS), row)
        } else {
            None
        };
        g.mx = mx;
        action.or(warp)
    }

    fn list(&mut self, g: &mut Canvas, visible: &[&Row], empty: bool) {
        let (list, count) = self.list_area(g.h);
        let track = rect(list.right() + 4., list.y, 13., list.h);
        let top = self
            .scroll
            .scroll_rows(g, list, track, visible.len(), count);
        for (i, row) in visible.iter().enumerate().skip(top).take(count) {
            let r = rect(list.x, list.y + (i - top) as f32 * ROW, list.w, ROW - 4.);
            let picked = Some(row.id) == self.selected;
            let color = if picked {
                0x304d62ff
            } else if g.over(r) {
                0x34424aff
            } else {
                0x111a23ff
            };
            bevel(g, r, 4., color, color);
            if picked {
                g.fill(rect(r.x, r.y + 2., 3., r.h - 4.), GOLD);
            }
            let (state, ink) = row.label();
            row.icon.draw(
                g,
                (r.x + 24., r.cy()),
                if picked { GOLD } else { WHITE },
                row.grounded,
            );
            let x = r.x + 46.;
            g.txt(
                x,
                r.y + 8.,
                15.,
                WHITE,
                BOLD,
                fit(&row.name, r.w - 152., 15., BOLD),
            );
            g.txt(x, r.y + 33., 13., ink, NORMAL, state);
            g.right(
                r.right() - 12.,
                r.y + 33.,
                13.,
                MUTED,
                NORMAL,
                row.body.name(),
            );
            if row.altitude.abs() >= 1000. {
                g.right(
                    r.right() - 12.,
                    r.y + 9.,
                    13.,
                    WHITE,
                    MONO,
                    format_args!("{:.1} km", row.altitude / 1000.),
                );
            } else {
                g.right(
                    r.right() - 12.,
                    r.y + 9.,
                    13.,
                    WHITE,
                    MONO,
                    format_args!("{:.0} m", row.altitude),
                );
            }
        }
        if visible.is_empty() {
            let message = if empty {
                "No flights yet. Launch a craft to begin."
            } else {
                "No objects match these filters."
            };
            g.center(list.cx(), list.cy() - 8., 15., MUTED, NORMAL, message);
        }
    }
}

fn clock_strip(
    g: &mut Canvas,
    time: f64,
    lan: Option<usize>,
    clock: Option<Clock>,
) -> Option<Action> {
    let x = SIDEBAR - 40.;
    let secs = time.max(0.) as u64;
    well(g, rect(x, 10., 190., 54.));
    g.txt(x + 12., 15., 11., GOLD, BOLD, "WORLD TIME");
    if let Some(id) = lan {
        g.right(
            x + 178.,
            15.,
            11.,
            GREEN,
            MONO,
            format_args!("LAN  P{}", id + 1),
        );
    }
    g.txt(
        x + 12.,
        31.,
        clock_size(secs, 166., 19.),
        GREEN,
        MONO,
        format_args!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60),
    );

    let clock = clock.unwrap_or(Clock {
        mode: WarpMode::Time,
        rate: None,
        limit: (0., ""),
        locked: Some("Launch a craft to advance time"),
    });
    let mode = clock.mode;
    let rates = mode.rates();
    let index = clock
        .rate
        .map(|rate| rates.partition_point(|&r| r <= rate).saturating_sub(1));
    let start = x + 210.;
    let width = (g.w - 225. - start).min(640.);
    let label = if mode == WarpMode::Physics {
        "PHYSICS WARP"
    } else {
        "TIME WARP"
    };
    g.txt(start, 9., 11., BLUE, BOLD, label);
    if let Some(rate) = clock.rate {
        g.txt(
            start + 109.,
            8.,
            13.,
            GREEN,
            MONO,
            format_args!("{}x", WarpLabel(rate)),
        );
    } else {
        g.txt(start + 109., 8., 13., GOLD, MONO, "PAUSED");
    }

    let enabled = clock.locked.is_none();
    let mut request = None;
    let mut message = clock.locked.unwrap_or(", / .   Change rate");
    let mut strip = rect(start, 26., width, 39.);
    if lan.is_none() {
        let pause = rect(start, strip.y, 80., strip.h);
        let toggle = if index.is_some() {
            "Pause   P"
        } else {
            "Play   P"
        };
        if (key(g, pause, toggle, false) || g.hit(b'P')) && enabled {
            request = Some(Action::Warp(if index.is_none() {
                Some((mode, 0))
            } else {
                None
            }));
        }
        strip.x += 86.;
        strip.w -= 86.;
    } else if enabled && g.hit(b'P') {
        request = Some(Action::Warp(Some((mode, 0))));
    }
    well(g, strip);
    let cell = strip.w / rates.len() as f32;
    for (i, &rate) in rates.iter().enumerate() {
        let r = rect(strip.x + i as f32 * cell, strip.y, cell, strip.h);
        let allowed = enabled && rate <= clock.limit.0;
        let lit = index.is_some_and(|n| n >= i);
        if g.over(r) && enabled && !allowed {
            message = clock.limit.1;
        }
        if g.clicked(r) && allowed {
            request = Some(Action::Warp(Some((mode, i))));
        }
        let c = if g.over(r) && allowed {
            WHITE
        } else if lit {
            GREEN
        } else if allowed {
            MUTED
        } else {
            0x586676ff
        };
        if index == Some(i) || g.over(r) && allowed {
            g.rounded(
                r.inset(2.),
                3.,
                if index == Some(i) {
                    0x25433fff
                } else {
                    0x354752ff
                },
            );
        }
        let x = r.cx();
        let y = r.y + 12.;
        g.triangle((x - 6., y - 7.), (x + 8., y), (x - 3., y), c);
        g.triangle((x - 6., y + 7.), (x + 8., y), (x - 3., y), mix(c, INK, 0.2));
        g.center(
            x,
            r.y + 21.,
            12.,
            c,
            MONO,
            format_args!("{}x", WarpLabel(rate)),
        );
    }
    g.right(start + width, 8., 12., MUTED, NORMAL, message);
    if enabled {
        if g.hit(b'.') {
            let next = index.map_or(0, |i| i + 1);
            if rates.get(next).is_some_and(|r| *r <= clock.limit.0) {
                return Some(Action::Warp(Some((mode, next))));
            }
        }
        if g.hit(b',')
            && let Some(i) = index
        {
            let slower = if i == 0 && lan.is_none() {
                None
            } else {
                Some((mode, i.saturating_sub(1)))
            };
            return Some(Action::Warp(slower));
        }
    }
    request
}

#[test]
fn station_selects_million_warp_by_click_and_key() {
    use crate::{
        platform::{Frame, test_input},
        ui_scale::UiScale,
    };
    let mode = WarpMode::Time;
    for scale in [UiScale::MIN, UiScale::default(), UiScale::MAX] {
        for lan in [None, Some(0)] {
            for index in 0..=9 {
                let mut input = test_input();
                let factor = Canvas::layout_scale(&input, scale);
                let start = SIDEBAR - 40. + 210.;
                let left = start + if lan.is_none() { 86. } else { 0. };
                let cell = ((input.width / factor - 225.).min(start + 640.) - left) / 9.;
                if index == 9 {
                    input.hits[b'.' as usize] = 1;
                } else {
                    input.pressed = true;
                    input.mx = factor * (left + (index as f32 + 0.5) * cell);
                    input.my = factor * 43.;
                }
                let mut frame = Frame::default();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                let clock = Clock {
                    mode,
                    rate: Some(100_000.),
                    limit: (1_000_000., ""),
                    locked: None,
                };
                assert_eq!(
                    clock_strip(&mut g, 360_000_000., lan, Some(clock)),
                    Some(Action::Warp(Some((mode, index.min(8)))))
                );
                let labels = &g.f.texts[..g.text_count];
                assert!(labels.iter().any(|t| t.text == "1Mx"));
                let time = labels.iter().find(|t| t.text == "100000:00:00").unwrap();
                assert!(
                    time.x + crate::platform::measure(&time.text, time.size, time.font)
                        < factor * (start - 20.)
                );
                if index >= 8 {
                    let limited = Clock {
                        mode,
                        rate: Some(100_000.),
                        limit: (100_000., "Altitude limit"),
                        locked: None,
                    };
                    assert_eq!(clock_strip(&mut g, 0., lan, Some(limited)), None);
                }
            }
        }
    }
}
