//! Navigation and selection only. The writer validates all fleet changes.
use crate::chart::{Kind, StationMap};
use crate::{draw::*, editor::Scroll, platform::measure};
use astral_explorers::{
    flight::{Body, Flight, Sample, Status},
    pilot::WarpMode,
};

mod campus;
mod station;
pub(crate) use station::Clock;

const GREEN: Color = 0xa3f0b8ff;

#[derive(Clone, Copy)]
pub(crate) struct LanSeat {
    pub pilot: usize,
    pub hosting: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Id {
    Ship(usize),
    Debris(usize),
}

pub struct Row {
    pub id: Id,
    pub sample: Sample,
    pub icon: Kind,
    pub name: String,
    pub status: Status,
    pub grounded: bool,
    pub body: Body,
    pub altitude: f64,
    pub parts: usize,
    pub debris_mass: Option<f64>,
    pub age: f64,
    pub pilot_access: bool,
    pub delete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Bay,
    Hangar,
    Launch,
    Leave,
    CloseTracking,
    Warp(Option<(WarpMode, usize)>),
    Pilot(usize),
    Delete(Id),
    Cull { keep: usize, smallest: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Situation {
    Landed,
    Space,
    Active,
}

impl Row {
    fn situation(&self) -> Situation {
        // A wreck can stay in orbit or fall for a long time after losing control.
        if self.grounded {
            Situation::Landed
        } else if self.altitude >= self.body.atmosphere() {
            Situation::Space
        } else {
            Situation::Active
        }
    }

    fn label(&self) -> (&'static str, Color) {
        match (self.status, self.situation()) {
            (Status::Crashed, Situation::Landed) => ("Landed wreck", RED),
            (Status::Crashed, Situation::Space) => ("Wreck in space", RED),
            (Status::Crashed, Situation::Active) => ("Airborne wreck", RED),
            (Status::Landed, _) => ("Landed", GREEN),
            (_, Situation::Landed) => ("On pad", GOLD),
            (_, Situation::Space) => ("In space", BLUE),
            (_, Situation::Active) => ("Active", GOLD),
        }
    }
}

#[derive(Default)]
struct Filters {
    hide_craft: bool,
    debris: bool,
    situation: Option<Situation>,
}

impl Filters {
    fn matches(&self, row: &Row) -> bool {
        let kind = match row.id {
            Id::Ship(_) => !self.hide_craft,
            Id::Debris(_) => self.debris,
        };
        kind && self.situation.is_none_or(|s| s == row.situation())
    }
}

#[derive(Default)]
pub struct Center {
    pub pause: Option<crate::pause::Tab>,
    pub tracking: bool,
    camera: crate::spatial::SpaceportCamera,
    pub(crate) free_cam: crate::free_cam::FreeCam,
    map: Option<Box<StationMap>>,
    filters: Filters,
    cleanup: bool,
    selected: Option<Id>,
    scroll: Scroll,
    keep: usize,
    oldest: bool,
    confirm: Option<Action>,
    notice: Option<(&'static str, f32)>,
}

impl Center {
    pub(crate) fn touch_camera_enabled(&self) -> bool {
        self.confirm.is_none() && self.pause.is_none() && !self.free_cam.enabled()
    }
    pub(crate) fn touch_scene_contains(&self, w: f32, h: f32, x: f32, y: f32) -> bool {
        self.touch_camera_enabled()
            && if self.tracking {
                StationMap::touch_scene_contains(Self::station_map_area(w, h), x, y)
            } else {
                rect(0., 75., w, h - 75. - 90.).has(x, y)
            }
    }
    pub(crate) fn touch_camera(&mut self, delta: crate::touch_gesture::Delta) {
        if self.tracking {
            if delta != crate::touch_gesture::Delta::default() {
                self.map
                    .get_or_insert_with(Default::default)
                    .touch_camera(delta);
            }
        } else {
            self.camera.touch_camera(delta);
        }
    }
    #[cfg(test)]
    pub(crate) fn touch_camera_values(&self) -> (f64, f64, f32) {
        self.camera.touch_camera_values()
    }
    #[cfg(test)]
    pub(crate) fn station_touch_camera_values(&self) -> Option<(f64, f64, f64)> {
        self.map.as_ref().map(|map| map.touch_camera_values())
    }

    pub fn home(&mut self) {
        self.pause = None;
        self.free_cam = Default::default();
        self.tracking = false;
        self.map = None;
        self.clear_selection();
        self.notice = None;
    }

    pub fn open_tracking(&mut self) {
        self.tracking = true;
        self.map = None;
        self.cleanup = false;
        self.clear_selection();
    }

    fn clear_selection(&mut self) {
        self.scroll = Scroll::default();
        self.selected = None;
        self.confirm = None;
    }

    pub fn notify(&mut self, message: &'static str) {
        self.notice = Some((message, 4.));
    }

    pub fn draw(
        &mut self,
        g: &mut Canvas,
        design: &str,
        rows: &[Row],
        lan: Option<LanSeat>,
        world: Option<(&Flight, usize)>,
        clock: Option<Clock>,
    ) -> Option<Action> {
        let action = if self.tracking {
            self.station(
                g,
                rows,
                lan.map(|seat| seat.pilot),
                world.map(|(f, _)| f),
                clock,
            )
        } else {
            self.overview(g, design, world, lan)
        };
        if let Some((message, time)) = self.notice {
            let r = rect(g.w * 0.5 - 300., g.h - 50., 600., 40.);
            well(g, r);
            g.center(r.cx(), r.y + 10., 15., GOLD, BOLD, message);
            self.notice = (time > g.i.dt).then_some((message, time - g.i.dt));
        }
        action
    }

    fn overview(
        &mut self,
        g: &mut Canvas,
        design: &str,
        world: Option<(&Flight, usize)>,
        lan: Option<LanSeat>,
    ) -> Option<Action> {
        let confirming = self.confirm == Some(Action::Leave);
        let ships = world.map_or(0, |(_, count)| count);
        if self.free_cam.enabled() {
            if self.pause.is_some() && g.hit(27) {
                self.pause = None;
            } else if self.pause.is_none() && self.free_cam.menu_requested(g) {
                self.pause = Some(crate::pause::Tab::default());
            }
            self.free_cam.draw(
                g,
                world.map(|(f, _)| f),
                ships > 0,
                self.pause.is_some(),
                None,
            );
            return None;
        }
        let x = if lan.is_some() {
            g.w - 344.
        } else {
            g.w - 180.
        };
        let menu = rect(x, 19., 152., 36.);
        if !confirming && (g.hit(27) || self.pause.is_none() && g.clicked(menu)) {
            self.pause = self.pause.is_none().then_some(crate::pause::Tab::default());
        }
        let cam = self.camera.draw(
            g,
            world.map(|(f, _)| f),
            ships > 0,
            self.touch_camera_enabled(),
        );
        let time = world.map_or(0., |(f, _)| f.time);
        let pose = cam.center_pose(time);
        self.free_cam.remember(
            g,
            pose,
            cam.center_range() * f64::from(g.h) / pose.focal,
            time,
            false,
        );
        if self.pause.is_some() {
            return None;
        }
        header(g, "SPACE CENTER", lan.map(|seat| seat.pilot));
        g.gradient(rect(0., g.h - 90., g.w, 90.), 0x0a131d00, 0x0a131de9);
        g.txt(
            30.,
            g.h - 39.,
            15.,
            WHITE,
            BOLD,
            format_args!("Launch Pad    /    {}", fit(design, 310., 15., BOLD)),
        );
        g.right(
            g.w - 30.,
            g.h - 39.,
            15.,
            WHITE,
            BOLD,
            format_args!("{ships} craft on record"),
        );
        if self.notice.is_none() {
            g.center(
                g.w * 0.5,
                g.h - 39.,
                14.,
                WHITE,
                NORMAL,
                if g.pointer.touch() {
                    "Drag to orbit     /     Slide two fingers up or down to zoom"
                } else {
                    "Drag to orbit     /     Scroll to zoom     /     C to reset view"
                },
            );
        }
        if let Some(seat) = lan {
            let leave = if seat.hosting {
                "End session"
            } else {
                "Leave session"
            };
            if confirming {
                let prompt = if seat.hosting {
                    "End this session for everyone?"
                } else {
                    "Leave this session?"
                };
                g.right(g.w - 315., 28., 14., GOLD, BOLD, prompt);
                if key(g, rect(g.w - 292., 19., 105., 36.), "Cancel", false) || g.hit(27) {
                    self.confirm = None;
                } else if key(g, rect(g.w - 180., 19., 152., 36.), "Confirm", true) {
                    self.confirm = None;
                    return Some(Action::Leave);
                }
            } else if key(g, rect(g.w - 180., 19., 152., 36.), leave, false) {
                self.confirm = Some(Action::Leave);
            }
        }
        if confirming {
            return None;
        }
        key(g, menu, "Menu   Esc", false);
        let selection = campus::select(g, &cam);
        if g.hit(27) {
            return None;
        }
        match selection {
            Some(0) => Some(Action::Bay),
            Some(3) => Some(Action::Hangar),
            Some(1) => Some(Action::Launch),
            Some(2) => {
                self.open_tracking();
                None
            }
            _ => None,
        }
    }
}

fn title_bar(g: &mut Canvas, title: &str) {
    g.gradient(rect(0., 0., g.w, 74.), 0x293641ff, 0x151f29ff);
    g.fill(rect(0., 74., g.w, 1.), 0x617680ff);
    g.triangle((28., 53.), (47., 20.), (44., 43.), GOLD);
    g.triangle((47., 20.), (63., 53.), (49., 44.), GOLD);
    g.line((32., 47.), (58., 30.), 2., GOLD);
    g.txt(80., 23., 20., WHITE, BOLD, title);
}

fn header(g: &mut Canvas, title: &str, lan: Option<usize>) {
    title_bar(g, title);
    if let Some(id) = lan {
        lamp(g, 347., 37., GREEN);
        g.txt(
            362.,
            28.,
            14.,
            GREEN,
            MONO,
            format_args!("LAN   /   P{}", id + 1),
        );
    } else {
        g.txt(340., 28., 14., MUTED, MONO, "EARTH   /   SOLO");
    }
}

pub(crate) fn fit(text: &str, width: f32, size: f32, font: u32) -> std::borrow::Cow<'_, str> {
    if measure(text, size, font) <= width {
        return text.into();
    }
    let mut out = text.to_owned();
    let limit = width - measure("...", size, font);
    while measure(&out, size, font) > limit && !out.is_empty() {
        out.pop();
    }
    out.push_str("...");
    out.into()
}

impl Center {
    fn details(&mut self, g: &mut Canvas, area: Rect, row: &Row) -> Option<Action> {
        panel(g, area);
        let r = area.inset(20.);
        g.txt(r.x, r.y, 13., BLUE, BOLD, "SELECTED OBJECT");
        g.right(
            r.right(),
            r.y,
            13.,
            MUTED,
            MONO,
            format_args!("{} parts", row.parts),
        );
        g.txt(
            r.x,
            r.y + 32.,
            18.,
            WHITE,
            BOLD,
            fit(&row.name, r.w, 18., BOLD),
        );
        let (state, color) = row.label();
        g.txt(r.x, r.y + 64., 14., color, BOLD, state);
        g.right(r.right(), r.y + 64., 14., WHITE, BOLD, row.body.name());
        let age = row.age.max(0.) as u64;
        let age_label = if matches!(row.id, Id::Ship(_)) {
            "Since launch"
        } else {
            "Since release"
        };
        if row.age.is_finite() && row.age >= 0. {
            g.txt(r.x, r.y + 96., 14., MUTED, NORMAL, age_label);
            g.right(
                r.right(),
                r.y + 96.,
                14.,
                WHITE,
                MONO,
                format_args!("{}h {:02}m {:02}s", age / 3600, age / 60 % 60, age % 60),
            );
        }
        if let Some(mass) = row.debris_mass {
            g.txt(r.x, r.y + 123., 14., MUTED, NORMAL, "Mass");
            g.right(
                r.right(),
                r.y + 123.,
                14.,
                WHITE,
                MONO,
                format_args!("{mass:.1} kg"),
            );
        }
        let action = Action::Delete(row.id);
        let first = rect(r.x, r.bottom() - 42., 164., 42.);
        let second = rect(first.right() + 12., first.y, 164., 42.);
        if self.confirm == Some(action) && row.delete {
            g.txt(
                r.x,
                r.y + 149.,
                14.,
                RED,
                BOLD,
                "Permanently delete this object?",
            );
            if key(g, first, "Cancel", false) {
                self.confirm = None;
            }
            if key(g, second, "Confirm delete", false) {
                self.clear_selection();
                return Some(action);
            }
        } else {
            if let Id::Ship(id) = row.id {
                if row.pilot_access && row.status != Status::Crashed {
                    if key(g, first, "Pilot", true) {
                        self.clear_selection();
                        return Some(Action::Pilot(id));
                    }
                } else {
                    g.txt(r.x, r.y + 149., 14., MUTED, NORMAL, "Piloting unavailable");
                }
            }
            if row.delete && key(g, second, "Delete", false) {
                self.confirm = Some(action);
            }
        }
        None
    }

    fn cull(&mut self, g: &mut Canvas, area: Rect, count: usize, allowed: bool) -> Option<Action> {
        panel(g, area);
        let r = area.inset(20.);
        g.txt(r.x, r.y, 13., BLUE, BOLD, "DEBRIS CLEANUP");
        g.right(
            r.right(),
            r.y,
            13.,
            MUTED,
            MONO,
            format_args!("{count} TOTAL"),
        );
        if !allowed {
            g.txt(
                r.x,
                r.y + 44.,
                14.,
                MUTED,
                NORMAL,
                "Only P1 can cull shared debris.",
            );
            return None;
        }
        g.txt(
            r.x,
            r.y + 37.,
            14.,
            WHITE,
            NORMAL,
            "Keep this many across all bodies",
        );
        self.keep = self.keep.min(count);
        let field = rect(r.x + 90., r.y + 68., 160., 38.);
        well(g, field);
        for (offset, label, step) in [
            (0., "-10", -10),
            (43., "-", -1),
            (259., "+", 1),
            (302., "+10", 10),
        ] {
            if key(g, rect(r.x + offset, field.y, 38., 38.), label, false) {
                self.keep = self.keep.saturating_add_signed(step).min(count);
                self.confirm = None;
            }
        }
        g.center(field.cx(), field.cy() - 10., 16., WHITE, MONO, self.keep);
        g.txt(r.x, r.y + 136., 14., WHITE, NORMAL, "Remove first");
        for (i, label) in ["Smallest", "Oldest"].into_iter().enumerate() {
            let button = rect(r.x + i as f32 * 176., r.y + 165., 164., 38.);
            if key(g, button, label, self.oldest == (i == 1)) {
                self.oldest = i == 1;
                self.confirm = None;
            }
        }
        let explanation = if self.oldest {
            "Age ties go to the piece with fewer parts."
        } else {
            "Size is part count. Older pieces break ties."
        };
        g.txt(r.x, r.y + 215., 14., MUTED, NORMAL, explanation);
        let n = count - self.keep;
        let action = Action::Cull {
            keep: self.keep,
            smallest: !self.oldest,
        };
        let y = r.bottom() - 42.;
        if n == 0 {
            g.center(r.cx(), y + 12., 14., MUTED, BOLD, "No debris to remove");
        } else if self.confirm == Some(action) {
            g.txt(
                r.x,
                y - 34.,
                14.,
                RED,
                BOLD,
                format_args!("Remove {n} of {count}, including hidden debris?"),
            );
            if key(g, rect(r.x, y, 164., 42.), "Cancel", false) {
                self.confirm = None;
            }
            if key(g, rect(r.x + 176., y, 164., 42.), "Confirm cull", false) {
                self.clear_selection();
                return Some(action);
            }
        } else if key(
            g,
            rect(r.x, y, r.w, 42.),
            format_args!("Cull debris to {}", self.keep),
            false,
        ) {
            self.confirm = Some(action);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        editor::{Destination, Editor},
        platform::{Frame, Input, test_input},
        ui_scale::UiScale,
    };

    fn fleet() -> [Row; 5] {
        let row = |id, status, altitude, name: &str| Row {
            id,
            sample: Sample {
                time: 210.,
                body: Body::Earth,
                pos: Body::Earth.position(210.)
                    + astral_explorers::flight::Vec3::X * (Body::Earth.radius() + altitude),
                vel: Body::Earth.velocity(210.),
            },
            icon: if matches!(id, Id::Ship(_)) {
                Kind::Rocket
            } else {
                Kind::Debris
            },
            status,
            grounded: matches!(status, Status::Pad | Status::Landed),
            altitude,
            body: Body::Earth,
            name: name.to_owned(),
            age: 210.,
            parts: 2,
            debris_mass: matches!(id, Id::Debris(_)).then_some(100.),
            pilot_access: matches!(id, Id::Ship(_)),
            delete: true,
        };
        [
            row(Id::Ship(0), Status::Pad, 0., "Lander"),
            row(
                Id::Ship(1),
                Status::Flying,
                Body::Earth.atmosphere(),
                "Orbiter",
            ),
            row(Id::Ship(2), Status::Flying, 900., "Flyer"),
            row(Id::Debris(0), Status::Landed, 0., "Spent booster"),
            row(
                Id::Debris(1),
                Status::Flying,
                Body::Earth.test_altitude(),
                "Vacuum stage",
            ),
        ]
    }

    fn render(
        center: &mut Center,
        rows: &[Row],
        input: &Input,
        scale: UiScale,
        lan: Option<LanSeat>,
    ) -> (Option<Action>, Frame) {
        let mut frame = Frame::default();
        let mut g = Canvas::scaled(&mut frame, input, scale);
        let action = center.draw(&mut g, "Kestrel", rows, lan, None, None);
        (action, frame)
    }

    fn click_label(frame: &Frame, text: &str) -> Input {
        let label = frame
            .texts
            .iter()
            .find(|t| t.text == text)
            .unwrap_or_else(|| panic!("Missing {text}"));
        assert!(
            label.y >= 0. && label.y + label.size <= test_input().height,
            "{text}"
        );
        Input {
            pressed: true,
            mx: label.x + measure(&label.text, label.size, label.font) * 0.5,
            my: label.y + label.size * 0.5,
            ..test_input()
        }
    }

    fn click(center: &mut Center, label: &str) -> Option<Action> {
        let (_, frame) = render(center, &fleet(), &test_input(), UiScale::MAX, None);
        let input = click_label(&frame, label);
        render(center, &fleet(), &input, UiScale::MAX, None).0
    }

    #[test]
    fn tracking_bottom_row_opens_details_without_also_pressing_pilot_or_delete() {
        let rows: Vec<_> = (0..10)
            .map(|i| Row {
                id: Id::Ship(i),
                name: format!("Orbiter {i}"),
                ..fleet().into_iter().nth(1).unwrap()
            })
            .collect();
        for mx in [110., 250.] {
            let mut center = Center::default();
            center.open_tracking();
            let press = Input {
                mx,
                my: 742.,
                pressed: true,
                ..test_input()
            };
            let (action, frame) = render(&mut center, &rows, &press, UiScale::MAX, None);
            assert_eq!(action, None);
            assert_eq!(center.selected, Some(Id::Ship(8)));
            assert_eq!(center.confirm, None);
            assert_eq!(
                frame
                    .texts
                    .iter()
                    .filter(|t| t.x < 380. && t.text == "Orbiter 8")
                    .count(),
                2
            );
        }
    }

    #[test]
    fn tracking_filters_cross_kind_and_status_and_keep_selection_visible() {
        let mut center = Center::default();
        click(&mut center, "Tracking Station");
        let visible = |center: &Center| {
            fleet()
                .iter()
                .filter(|r| center.filters.matches(r))
                .map(|r| r.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(visible(&center), [Id::Ship(0), Id::Ship(1), Id::Ship(2)]);
        click(&mut center, "Debris");
        click(&mut center, "In space");
        assert_eq!(visible(&center), [Id::Ship(1), Id::Debris(1)]);
        click(&mut center, "Orbiter");
        assert_eq!(click(&mut center, "Pilot"), Some(Action::Pilot(1)));
        click(&mut center, "Active");
        assert_eq!(visible(&center), [Id::Ship(2)]);
        click(&mut center, "Flyer");
        click(&mut center, "Landed");
        assert!(center.selected.is_none());
        assert_eq!(visible(&center), [Id::Ship(0), Id::Debris(0)]);
        click(&mut center, "Craft");
        assert_eq!(visible(&center), [Id::Debris(0)]);
        click(&mut center, "Spent booster");
        let (_, frame) = render(&mut center, &fleet(), &test_input(), UiScale::MAX, None);
        assert!(!frame.texts.iter().any(|t| t.text == "Pilot"));
        assert_eq!(click(&mut center, "Delete"), None);
        assert_eq!(
            click(&mut center, "Confirm delete"),
            Some(Action::Delete(Id::Debris(0)))
        );
    }

    #[test]
    fn wrecks_follow_their_physical_situation_without_regaining_control() {
        let mut rows = fleet();
        let mut center = Center::default();
        center.open_tracking();
        for (row, situation, label) in [
            (0, Situation::Landed, "Landed wreck"),
            (1, Situation::Space, "Wreck in space"),
            (2, Situation::Active, "Airborne wreck"),
        ] {
            rows[row].status = Status::Crashed;
            center.filters.situation = Some(situation);
            center.selected = Some(rows[row].id);
            let (_, frame) = render(&mut center, &rows, &test_input(), UiScale::MAX, None);
            let shown = |text| frame.texts.iter().any(|t| t.text == text);
            assert!(shown("SHOWING 1 / 5"));
            assert!(shown(label));
            assert!(!shown("Pilot"));
            assert!(shown("Delete"));
        }
    }

    #[test]
    fn tracking_cleanup_and_deletion_require_confirmation() {
        let mut center = Center::default();
        center.open_tracking();
        click(&mut center, "Lander");
        assert_eq!(click(&mut center, "Delete"), None);
        assert_eq!(click(&mut center, "Cancel"), None);
        assert_eq!(click(&mut center, "Delete"), None);
        assert_eq!(
            click(&mut center, "Confirm delete"),
            Some(Action::Delete(Id::Ship(0)))
        );
        assert_eq!(click(&mut center, "Debris cleanup"), None);
        assert_eq!(click(&mut center, "Cull debris to 0"), None);
        assert_eq!(
            click(&mut center, "Confirm cull"),
            Some(Action::Cull {
                keep: 0,
                smallest: true
            })
        );
        click(&mut center, "+");
        click(&mut center, "Oldest");
        assert_eq!(click(&mut center, "Cull debris to 1"), None);
        assert_eq!(
            click(&mut center, "Confirm cull"),
            Some(Action::Cull {
                keep: 1,
                smallest: false
            })
        );
        let (_, guest) = render(
            &mut center,
            &fleet(),
            &test_input(),
            UiScale::MAX,
            Some(LanSeat {
                pilot: 1,
                hosting: false,
            }),
        );
        assert!(
            !guest
                .texts
                .iter()
                .any(|t| t.text.starts_with("Cull debris"))
        );
    }

    #[test]
    fn space_center_leaving_requires_an_explicit_second_click() {
        for (pilot, hosting, label) in [
            (0, true, "End session"),
            (0, false, "Leave session"),
            (1, false, "Leave session"),
        ] {
            let mut center = Center::default();
            let seat = LanSeat { pilot, hosting };
            let mut draw =
                |input: &Input| render(&mut center, &fleet(), input, UiScale::MAX, Some(seat));
            let (_, first) = draw(&test_input());
            let (action, _) = draw(&click_label(&first, label));
            assert_eq!(action, None);
            let mut escape = test_input();
            escape.hits[27] = 1;
            assert_eq!(draw(&escape).0, None);
            let (_, second) = draw(&test_input());
            assert_eq!(draw(&click_label(&second, label)).0, None);
            let (_, confirm) = draw(&test_input());
            let prompt = if hosting {
                "End this session for everyone?"
            } else {
                "Leave this session?"
            };
            assert!(confirm.texts.iter().any(|t| t.text == prompt));
            assert_eq!(
                draw(&click_label(&confirm, "Confirm")).0,
                Some(Action::Leave)
            );
        }
    }

    #[test]
    fn space_center_controls_work_at_both_ui_scale_limits_and_keep_the_bay_design() {
        let mut editor = Editor::default();
        editor.load_jets();
        let craft = editor.craft.encode();
        let mut center = Center::default();
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut bay = Frame::default();
            editor.draw(&mut Canvas::scaled(&mut bay, &test_input(), scale), 0.);
            let input = click_label(&bay, "Space Center");
            let destination = editor.draw(
                &mut Canvas::scaled(&mut Frame::default(), &input, scale),
                0.,
            );
            assert!(matches!(destination, Some(Destination::Center)));
            for (name, action) in [
                ("VAB", Some(Action::Bay)),
                ("Plane Hangar", Some(Action::Hangar)),
                ("Launch Pad", Some(Action::Launch)),
                ("Tracking Station", None),
            ] {
                let (_, frame) = render(&mut center, &[], &test_input(), scale, None);
                let input = click_label(&frame, name);
                assert_eq!(render(&mut center, &[], &input, scale, None).0, action);
            }
            assert!(center.tracking);
            assert_eq!(
                click(&mut center, "Space Center    Esc"),
                Some(Action::CloseTracking)
            );
            center.home();
            assert!(!center.tracking);
            assert_eq!(editor.craft.encode(), craft);
        }
        editor.connected = true;
        let mut input = test_input();
        input.hits[b'/' as usize] = 1;
        assert!(
            editor
                .draw(&mut Canvas::new(&mut Frame::default(), &input), 0.)
                .is_none()
        );
    }
}
