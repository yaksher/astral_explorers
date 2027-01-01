//! A local flight branches from a parked world. A LAN session keeps a
//! live worker while the player uses assembly and the tracking station.
use super::*;
use crate::{
    center::{Action as Choice, Clock, Id, LanSeat, Row},
    chart::Kind,
};
use astral_explorers::{
    flight::{Debris, Site},
    pilot::multiplayer::Input as Order,
    recording::Edit,
};

fn fragments(rows: &mut Vec<Row>, pieces: &[Debris], delete: bool) {
    rows.extend(pieces.iter().enumerate().map(|(i, d)| Row {
        id: Id::Debris(i),
        sample: d.sample(),
        icon: Kind::Debris,
        name: format!("Debris {}", i + 1),
        status: if d.parked() {
            Status::Landed
        } else {
            Status::Flying
        },
        grounded: d.parked(),
        body: d.body,
        altitude: (d.pos - d.body.position(d.time)).len() - d.body.radius(),
        parts: d.instances().len(),
        debris_mass: Some(d.mass()),
        age: d.time - d.born_at(),
        pilot_access: false,
        delete,
    }));
}

// Small flight patches use the same instrument primitives as the campus.
fn badge(g: &mut Canvas, x: f32, y: f32, mission: usize, ink: draw::Color) {
    use draw::*;
    g.circle(x, y, 34., INK);
    g.ring(x, y, 33., 1.5, ink);
    match mission {
        0 => {
            g.line((x - 20., y + 12.), (x + 19., y + 12.), 2., ink);
            g.line((x - 16., y + 6.), (x + 18., y - 10.), 4., ink);
            g.triangle((x - 4., y + 1.), (x - 15., y - 12.), (x + 6., y - 4.), ink);
            g.line((x - 16., y + 6.), (x - 21., y - 1.), 3., ink);
        }
        1 => {
            g.circle(x, y, 12., ink);
            g.ring(x, y, 22., 1.5, ink);
            g.circle(x + 15.6, y - 15.6, 4.5, GOLD);
        }
        _ => {
            g.circle(x, y, 21., ink);
            for (dx, dy, radius) in [(-8., 6., 6.), (10., 2., 4.), (0., -10., 3.)] {
                g.circle(x + dx, y + dy, radius, mix(INK, ink, 0.6));
            }
        }
    }
}

impl Game {
    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        if let Some(m) = &self.lan {
            let Some(brief) = m.brief() else { return rows };
            let own = m
                .lan_ships()
                .iter()
                .filter(|v| v.owner == brief.pilot)
                .count();
            for (v, sample, parts) in m.lan_vessels() {
                let mine = v.owner == brief.pilot && !v.active && !m.lan_pending();
                rows.push(Row {
                    id: Id::Ship(v.id),
                    sample,
                    icon: Kind::of(parts),
                    name: format!(
                        "P{}  /  Ship {}{}",
                        v.owner + 1,
                        v.id + 1,
                        if v.active { "  (piloted)" } else { "" }
                    ),
                    status: v.status,
                    grounded: v.grounded,
                    body: v.body,
                    altitude: v.altitude,
                    parts: v.parts,
                    debris_mass: None,
                    age: v.age,
                    pilot_access: mine,
                    delete: mine && own > 1,
                });
            }
            fragments(
                &mut rows,
                m.lan_debris(),
                brief.pilot == 0 && !m.lan_pending(),
            );
        } else if let Some(s) = &self.world.parked {
            let f = &s.run().sim;
            for (i, (v, ship)) in s.vessels().iter().zip(f.ships()).enumerate() {
                rows.push(Row {
                    id: Id::Ship(i),
                    sample: ship.sample(),
                    icon: Kind::of(&ship.display_group().instances),
                    name: v.name.clone(),
                    status: ship.status,
                    grounded: ship.grounded(),
                    body: ship.body,
                    altitude: ship.altitude(),
                    parts: ship.display_group().instances.len(),
                    debris_mass: None,
                    age: f.time - v.launched,
                    pilot_access: true,
                    delete: true,
                });
            }
            fragments(&mut rows, f.debris(), true);
        }
        rows
    }

    // Keep the two workbenches (including uncommitted edits and undo history)
    // independent. Both use the same named-design library for explicit transfers.
    pub(super) fn open_bench(&mut self, horizontal: bool) {
        if self.editor.is_hangar() != horizontal {
            let other = self
                .other_bench
                .get_or_insert_with(|| Box::new(Editor::plane_bench()));
            std::mem::swap(&mut self.editor, other.as_mut());
            self.editor.connected = self.lan.is_some();
        }
        self.screen = Screen::Bay;
    }

    pub(super) fn disconnect(&mut self) {
        // Return to the title without opening or changing a solo world.
        self.main_menu();
        self.lan = None;
        self.editor.connected = false;
    }

    pub(super) fn home(&mut self) {
        self.world.briefing = None;
        self.center.home();
        self.screen = Screen::Center;
    }

    pub(super) fn notify(&mut self, why: &'static str) {
        match &mut self.screen {
            Screen::Menu => self.menu.notify(why),
            Screen::Center => self.center.notify(why),
            Screen::Flight(m) => m.world_error(why),
            _ => self.editor.notify(why),
        }
    }

    pub(super) fn start_flight(&mut self, departure: Departure) {
        if let Some(m) = &mut self.lan {
            if let Err(why) = self.editor.report.stages() {
                self.notify(why);
                return;
            }
            let site = match departure {
                Departure::Orbit(Body::Earth) => Site::Orbit,
                Departure::Pad => Site::Apron,
                _ => {
                    self.notify("Choose Earth pad or orbit for LAN");
                    return;
                }
            };
            if let Err(e) = m.lan_request(Order::Launch(Box::new(self.editor.craft.clone()), site))
            {
                self.notify(e)
            }
        } else {
            let result = self.world.depart(&self.editor, departure, self.realtime);
            self.enter_flight(result);
        }
    }
    pub(super) fn return_to_center(&mut self) {
        let Screen::Flight(m) = &mut self.screen else {
            return;
        };
        if m.brief().is_some() {
            if let Err(why) = m.lan_request(Order::Return) {
                self.notify(why);
                return;
            }
            let Screen::Flight(worker) = std::mem::take(&mut self.screen) else {
                unreachable!()
            };
            self.lan = Some(worker);
            self.home();
        } else if let Err(e) = self.world.park(m) {
            self.notify(e)
        } else if !self.world.persistent {
            self.home()
        }
    }

    pub(super) fn poll_world(&mut self) {
        let completed = self.world.missions.completed();
        let attempts = self.world.missions.attempts();
        match self.world.poll() {
            Ok(true) if matches!(self.screen, Screen::Flight(_)) => {
                self.home();
                if self.world.missions.completed() > completed {
                    self.center.notify(match completed {
                        0 => "Runway climb complete. Earth orbit is available in Missions.",
                        1 => "Earth orbit complete. Moon landing is available in Missions.",
                        _ => "Moon landing complete. View all three records in Missions.",
                    });
                } else if self.world.missions.attempts() > attempts {
                    self.center
                        .notify("Goal missed. Open Missions to review the flight and retry.");
                }
            }
            Ok(true) => {
                if let Some(action) = self.after_tracking_save.take()
                    && let Err(why) = self.choose(action)
                {
                    self.notify(why);
                }
            }
            Err(e) => {
                self.after_tracking_save = None;
                if self.world.briefing.take().is_some() {
                    self.center.pause = None;
                }
                self.notify(e);
            }
            _ => {}
        }
        if let Some(m) = &mut self.lan {
            match m.background_lan() {
                Ok(true) => {
                    let mut flight = self.lan.take().unwrap();
                    flight.set_overlays(self.overlays);
                    self.screen = Screen::Flight(flight);
                    if self.frame_stats.is_some() {
                        self.frame_stats = Some(frame_stats::FrameStats::new());
                    }
                }
                Err(e) => {
                    if m.brief().is_none() {
                        self.disconnect()
                    }
                    self.notify(e);
                }
                _ => {}
            }
        }
        self.editor.connected = self.lan.is_some();
    }

    fn tracking_clock(&self) -> Option<Clock> {
        if let Some(m) = &self.lan {
            let b = m.brief()?;
            let locked = if m.lan_pending() {
                Some("Waiting for the host")
            } else if b.piloting != 0 {
                Some("Pilots control warp")
            } else if b.pilot != 0 {
                Some("P1 controls warp")
            } else {
                None
            };
            return Some(Clock {
                mode: b.selection.0,
                rate: Some(b.rate),
                limit: (b.limit.0, b.limit.1),
                locked,
            });
        }
        if self.world.parked.as_ref()?.vessels().is_empty() {
            return None;
        }
        let active = self.world.tracking_warp();
        let mode = active.map_or_else(|| self.world.tracking_mode(), |(mode, _)| mode);
        Some(Clock {
            mode,
            rate: active.map(|(mode, i)| mode.rates()[i]),
            limit: self.world.tracking_limit(mode),
            locked: None,
        })
    }

    pub(super) fn draw_center(&mut self, g: &mut Canvas) {
        if self.center.tracking
            && self.lan.is_none()
            && let Err(why) = self.world.tracking_tick(g.i.dt)
        {
            self.center.notify(why);
        }
        let rows = if self.center.tracking {
            self.rows()
        } else {
            Vec::new()
        };
        let world = if let Some(m) = &self.lan {
            Some((&m.run.sim, m.lan_ships().len()))
        } else {
            self.world
                .parked
                .as_ref()
                .map(|s| (&s.run().sim, s.vessels().len()))
        };
        let seat = self.lan.as_ref().and_then(|m| {
            Some(LanSeat {
                pilot: m.brief()?.pilot,
                hosting: m.hosting_lan(),
            })
        });
        let pad = if self.editor.is_hangar() {
            self.other_bench.as_deref().unwrap_or(&self.editor)
        } else {
            &self.editor
        };
        let clock = if self.center.tracking {
            self.tracking_clock()
        } else {
            None
        };
        let action = self
            .center
            .draw(g, pad.design_name(), &rows, seat, world, clock);
        if let Some(selected) = self.world.briefing {
            // The campus handles Esc and suppresses camera gestures and
            // underlying controls exactly as it does for the pause menu.
            if self.center.pause.is_some() {
                self.mission_board(g, selected);
            } else {
                self.world.briefing = None;
            }
        } else if self.center.pause.is_some() {
            self.center_pause(g, world.map_or(0, |(_, count)| count));
        } else if !self.center.tracking
            && !self.center.free_cam.enabled()
            && self.lan.is_none()
            && self.world.persistent
        {
            g.txt(
                492.,
                27.,
                16.,
                draw::WHITE,
                draw::BOLD,
                center::fit(self.world.name(), g.w - 1020., 16., draw::BOLD),
            );
            let log = &self.world.missions;
            g.right(
                g.w - 380.,
                28.,
                14.,
                draw::MUTED,
                draw::MONO,
                format_args!("{} / 3 complete", log.completed()),
            );
            if (draw::key(
                g,
                draw::rect(g.w - 360., 19., 168., 36.),
                "Missions   M",
                log.active(),
            ) || g.hit(b'M'))
                && action.is_none()
            {
                self.world.briefing = Some(log.completed().min(2));
                self.center.pause = Some(pause::Tab::Session);
            }
        }
        let slot = if g.f.scene[2] == 2. { 30 } else { 18 };
        g.f.scene[slot] = self.clouds as u8 as f32;
        if let Some(action) = action
            && let Err(why) = self.choose(action)
        {
            self.center.notify(why)
        }
    }

    fn mission_board(&mut self, g: &mut Canvas, selected: usize) {
        use draw::*;
        g.fill(rect(0., 0., g.w, g.h), 0x040c15a8);
        // Let the briefing use more of a small window at low HUD scales.
        // Keep pointer, glyph and geometry coordinates in the same space.
        let factor = (g.w / 1250.).min(g.h / 790.).clamp(0.75, 1.5);
        let (scale, mx, my) = (g.scale, g.mx, g.my);
        g.scale *= factor;
        g.mx /= factor;
        g.my /= factor;
        let r = rect(
            (g.w / factor - 1090.) / 2.,
            (g.h / factor - 574.) / 2.,
            1090.,
            574.,
        );
        self.briefing_panel(g, r, selected);
        (g.scale, g.mx, g.my) = (scale, mx, my);
    }

    fn briefing_panel(&mut self, g: &mut Canvas, r: draw::Rect, mut selected: usize) {
        use draw::*;
        const GREEN: Color = 0xa3f0b8ff;
        const NAMES: [&str; 3] = ["Runway climb", "Earth orbit", "Moon landing"];
        let log = &self.world.missions;
        let next = log.completed();
        panel(g, r);
        let x = r.x + 28.;
        let y = r.y + 24.;
        let right = r.right() - 28.;
        g.txt(x, y, 25., WHITE, BOLD, "MISSIONS");
        g.txt(
            x + 188.,
            y + 6.,
            16.,
            MUTED,
            BOLD,
            center::fit(self.world.name(), 440., 16., BOLD),
        );
        g.right(
            right - 222.,
            y + 6.,
            16.,
            GREEN,
            MONO,
            format_args!("{next} / 3 complete"),
        );
        if key(
            g,
            rect(right - 198., y - 5., 198., 42.),
            "Space Center    Esc",
            false,
        ) || g.hit(b'M')
        {
            self.center.pause = None;
            self.world.briefing = None;
            return;
        }

        if g.i.hits[platform::UP] != 0 {
            selected = (selected + 2) % 3;
        } else if g.i.hits[platform::DOWN] != 0 {
            selected = (selected + 1) % 3;
        }
        let row = |i: usize| rect(x, y + 62. + i as f32 * 123., 330., 112.);
        if let Some(index) = (0..NAMES.len()).find(|&i| g.hit(b'1' + i as u8) || g.clicked(row(i)))
        {
            selected = index;
        }
        for (i, name) in NAMES.iter().enumerate() {
            let area = row(i);
            let (status, ink) = if i < next {
                ("COMPLETE", GREEN)
            } else if i > next {
                ("UPCOMING", MUTED)
            } else if log.active() {
                ("ACTIVE", GOLD)
            } else {
                ("AVAILABLE", BLUE)
            };
            let rim = if selected == i {
                GOLD
            } else if g.over(area) {
                WHITE
            } else {
                INK
            };
            bevel(g, area, 5., rim, rim);
            let fill = if selected == i {
                0x2b404fff
            } else {
                0x18242dff
            };
            bevel(g, area.inset(2.), 4., fill, 0x121c24ff);
            badge(g, area.x + 51., area.cy(), i, ink);
            g.txt(area.x + 104., area.y + 26., 21., WHITE, BOLD, name);
            g.txt(
                area.x + 105.,
                area.y + 64.,
                15.,
                ink,
                MONO,
                format_args!("{}  /  {status}", i + 1),
            );
        }
        self.world.briefing = Some(selected);
        g.txt(
            x,
            y + 448.,
            16.,
            MUTED,
            NORMAL,
            "Use 1, 2 or 3 to read a briefing.",
        );
        g.txt(
            x,
            y + 484.,
            16.,
            WHITE,
            BOLD,
            "All sandbox flights stay available.",
        );

        let body = rect(x + 350., y + 62., right - x - 350., 454.);
        well(g, body);
        let left = body.x + 26.;
        let top = body.y + 22.;
        let (goal, condition, advice, tip) = match selected {
            0 => (
                "Take off from the runway on Earth.",
                "Stay airborne at least 100 m above the ground.",
                "In Plane Hangar, load the Wren Trainer example.",
                "Press Z for full power and leave the controls centred.",
            ),
            1 => (
                "Reach a bound Earth orbit with periapsis above 150 km.",
                "Keep apoapsis inside Earth's sphere of influence.",
                "Launch the Saturn V example with Pilot on.",
                "Return during the 185 km orbit, before the transfer burn.",
            ),
            _ => (
                "Fly from Earth and touch down safely on the Moon.",
                "Keep the craft landed when you leave the flight.",
                "Launch another Saturn V and leave Pilot on.",
                "Use time warp on the coast. Wait for the lander to settle.",
            ),
        };
        g.txt(left, top, 26., WHITE, BOLD, NAMES[selected]);
        g.txt(left, top + 50., 19., WHITE, NORMAL, goal);
        g.txt(left, top + 79., 19., WHITE, NORMAL, condition);
        g.txt(left, top + 128., 15., BLUE, BOLD, "SUGGESTED FLIGHT");
        g.txt(left, top + 156., 17., WHITE, NORMAL, advice);
        g.txt(left, top + 181., 17., WHITE, NORMAL, tip);
        g.fill(rect(left, top + 224., body.w - 52., 1.), 0x3e505aff);
        g.txt(
            left,
            top + 246.,
            17.,
            GOLD,
            BOLD,
            "Choose Return to Space Center while the goal is met.",
        );
        g.txt(
            left,
            top + 274.,
            16.,
            MUTED,
            NORMAL,
            "Only new solo launches count. Debug and loaded flights are excluded.",
        );

        if let Some(record) = log.receipt(selected) {
            g.txt(left, top + 332., 16., GREEN, BOLD, "MISSION COMPLETE");
            g.txt(
                left,
                top + 360.,
                20.,
                WHITE,
                BOLD,
                center::fit(&record.craft, body.w - 52., 20., BOLD),
            );
            let t = record.seconds;
            g.txt(
                left,
                top + 394.,
                16.,
                MUTED,
                MONO,
                format_args!(
                    "Flight {}    /    {}h {:02}m {:02}s",
                    record.flights,
                    t / 3600,
                    t / 60 % 60,
                    t % 60
                ),
            );
        } else if selected > next {
            g.txt(
                left,
                top + 364.,
                18.,
                MUTED,
                BOLD,
                format_args!("Complete {} first.", NAMES[selected - 1]),
            );
        } else {
            let active = log.active();
            let (status, label) = if !active {
                (
                    "Accept before launching. Reset World clears this log.",
                    "Accept mission    Enter",
                )
            } else if let Some(why) = log.last_miss() {
                (
                    why,
                    if selected == 0 {
                        "Retry in Plane Hangar    Enter"
                    } else {
                        "Retry in VAB    Enter"
                    },
                )
            } else {
                (
                    "Mission active. Launch when you are ready.",
                    if selected == 0 {
                        "Open Plane Hangar    Enter"
                    } else {
                        "Open VAB    Enter"
                    },
                )
            };
            g.txt(
                left,
                top + 323.,
                16.,
                if log.last_miss().is_some() {
                    GOLD
                } else {
                    WHITE
                },
                BOLD,
                status,
            );
            if active && log.attempts() > 0 {
                g.txt(
                    left,
                    top + 361.,
                    16.,
                    WHITE,
                    MONO,
                    format_args!("Attempts   {}", log.attempts()),
                );
                if selected == 0 {
                    g.txt(
                        left,
                        top + 390.,
                        14.,
                        MUTED,
                        NORMAL,
                        "Runway full? Clear it in Tracking Station.",
                    );
                }
            }
            if key(
                g,
                rect(body.right() - 297., top + 360., 271., 50.),
                label,
                true,
            ) || g.hit(13)
            {
                if active {
                    self.center.pause = None;
                    self.world.briefing = None;
                    self.open_bench(selected == 0);
                } else if let Err(why) = self.world.accept(selected) {
                    self.center.notify(why);
                }
            }
        }
    }

    fn center_pause(&mut self, g: &mut Canvas, ships: usize) {
        use draw::*;
        let tab = self.center.pause.as_mut().unwrap();
        let Some(area) = pause::draw(
            g,
            tab,
            pause::Location::Center,
            &mut self.clouds,
            &mut self.overlays,
            &mut self.center.free_cam,
            &mut self.frame_stats,
        ) else {
            self.center.pause = None;
            return;
        };
        if *tab != pause::Tab::Session {
            return;
        }
        let online = self.lan.is_some();
        let name = if online {
            "Multiplayer"
        } else {
            self.world.name()
        };
        g.center(
            area.cx(),
            area.y + 3.,
            17.,
            WHITE,
            BOLD,
            center::fit(name, area.w, 17., BOLD),
        );
        if online {
            g.center(
                area.cx(),
                area.y + 29.,
                13.,
                GOLD,
                NORMAL,
                "The shared clock keeps running.",
            );
        } else {
            g.center(
                area.cx(),
                area.y + 29.,
                13.,
                MUTED,
                NORMAL,
                format_args!("{ships} craft on record"),
            );
        }
        let row = |y| rect(area.x, area.y + y, area.w, 44.);
        if key(g, row(60.), "RESUME", true) {
            self.center.pause = None;
        } else if key(g, row(115.), "MAIN MENU", false) {
            self.center.pause = None;
            self.main_menu();
        }
    }

    fn choose(&mut self, action: Choice) -> Result<(), &'static str> {
        // Commit station time before branching a flight or editing the fleet.
        // Only continue the requested action after a successful publication.
        if self.lan.is_none()
            && self.world.tracking_warp().is_some()
            && matches!(
                action,
                Choice::CloseTracking | Choice::Pilot(_) | Choice::Delete(_) | Choice::Cull { .. }
            )
        {
            self.world.set_tracking_warp(None)?;
            if self.world.busy() {
                self.after_tracking_save = Some(action);
                return Ok(());
            }
        }
        match action {
            Choice::CloseTracking => {
                if let Some(m) = &mut self.lan
                    && let Some(b) = m.brief()
                    && b.pilot == 0
                    && b.piloting == 0
                    && !m.lan_pending()
                {
                    m.tracking_rate(b.selection.0, 0)?;
                }
                self.home();
            }
            Choice::Warp(rate) => {
                if let Some(m) = &mut self.lan {
                    if let Some((mode, index)) = rate {
                        m.tracking_rate(mode, index)?;
                    }
                } else {
                    self.world.set_tracking_warp(rate)?;
                }
            }
            Choice::Bay => self.open_bench(false),
            Choice::Hangar => self.open_bench(true),
            Choice::Launch => {
                if self.editor.is_hangar() {
                    self.open_bench(false);
                    self.screen = Screen::Center;
                }
                self.launch()
            }
            Choice::Leave => self.disconnect(),
            _ if self.lan.is_some() => {
                let order = match action {
                    Choice::Pilot(i) => Order::Pilot(i),
                    Choice::Delete(Id::Ship(i)) => Order::Delete(i),
                    Choice::Delete(Id::Debris(i)) => Order::DeleteDebris(i),
                    Choice::Cull { keep, smallest } => Order::Cull {
                        keep,
                        oldest: !smallest,
                    },
                    _ => unreachable!(),
                };
                self.lan.as_mut().unwrap().lan_request(order)?;
            }
            Choice::Pilot(i) => self.enter_flight(self.world.pilot(i, self.realtime)),
            Choice::Delete(Id::Ship(i)) => self.world.edit(Edit::Delete(i))?,
            Choice::Delete(Id::Debris(i)) => self.world.edit(Edit::DeleteDebris(i))?,
            Choice::Cull { keep, smallest } => self.world.edit(Edit::Cull {
                keep,
                oldest: !smallest,
            })?,
        }
        Ok(())
    }
}

#[cfg(test)]
mod hangar_tests {
    use super::*;
    use crate::platform::test_input;

    #[test]
    fn campus_h_and_v_keep_independent_workbenches() {
        let mut game = Game::default();
        game.editor.load_jets();
        let rocket = game.editor.craft.encode();
        let open = |key: u8, g: &mut Game| {
            g.home();
            let mut input = test_input();
            input.hits[usize::from(key)] = 1;
            g.render(&input, &mut Frame::default());
            assert!(matches!(g.screen, Screen::Bay));
        };
        open(b'H', &mut game);
        assert!(game.editor.is_hangar());
        game.editor.replace(astral_explorers::craft::Craft::empty());
        open(b'V', &mut game);
        assert!(!game.editor.is_hangar());
        assert_eq!(game.editor.craft.encode(), rocket);
        open(b'H', &mut game);
        assert!(game.editor.craft.is_empty());
    }
}

#[cfg(test)]
#[test]
fn hangar_enter_and_runway_button_roll_out_in_new_and_parked_worlds() {
    use crate::platform::{measure, test_input};
    for parked in [false, true] {
        let mut game = Game::default();
        if parked {
            game.launch();
            game.mission().capture_menu(true);
            game.return_to_center();
        }
        game.home();
        let key = |k| {
            let mut i = test_input();
            i.hits[k] = 1;
            i
        };
        let mut frame = Frame::default();
        game.render(&key(b'H' as usize), &mut frame);
        assert!(game.editor.is_hangar());
        assert_eq!(game.editor.design_name(), "Dove Jet");
        game.render(&test_input(), &mut frame);
        let b = frame.texts[..frame.active_labels]
            .iter()
            .find(|t| t.text == "RUNWAY")
            .unwrap();
        let input = if parked {
            key(13)
        } else {
            Input {
                mx: b.x + 0.5 * measure(&b.text, b.size, b.font),
                my: b.y + 0.5 * b.size,
                pressed: true,
                ..test_input()
            }
        };
        game.render(&input, &mut frame);
        let ship = &game.mission().run.sim;
        assert_eq!(ship.ships().count(), if parked { 2 } else { 1 });
        assert_eq!(ship.throttle, 0.);
        assert!(ship.direction().dot(ship.east()) > 0.999);
        // The single nose wheel extends slightly below the splayed
        // main gear. Both sit on the same runway when the jet is parked.
        let pitch = ship.direction().dot(ship.up()).asin().to_degrees();
        assert!((0.77..0.81).contains(&pitch), "{pitch}");
    }
}

#[cfg(test)]
mod debris_mass_tests {
    use super::*;
    use crate::center::Center;
    use crate::platform::{Frame, Input, test_input};
    use astral_explorers::{craft::Craft, flight::Flight};

    #[test]
    fn tracking_debris_mass_follows_equal_size_fragments_and_deletion() {
        // Two actual released stages with identical part count and different
        // tanks; both solo and LAN rows use the same fragments() adapter.
        let mut pieces: Vec<_> = ["Ba", "Fa"]
            .into_iter()
            .map(|tank| {
                let craft = Craft::decode(&format!(
                    "KSP7 1 AaEa{tank}Da;1,0,0,0,0,0,0,0;3,0,0,0,0,0,0,0"
                ))
                .unwrap();
                let mut flight = Flight::try_new(&craft).unwrap();
                flight.orbit_test();
                flight.debris()[0].clone()
            })
            .collect();
        assert_eq!(pieces[0].instances().len(), pieces[1].instances().len());
        let masses = pieces
            .iter()
            .map(|d| format!("{:.1} kg", d.mass()))
            .collect::<Vec<_>>();
        assert_ne!(masses[0], masses[1]);
        let mut rows = vec![];
        fragments(&mut rows, &pieces, true);
        assert_eq!(rows[0].debris_mass, Some(pieces[0].mass()));
        assert_eq!(rows[1].debris_mass, Some(pieces[1].mass()));
        let draw = |c: &mut Center, rows: &[Row], input: Input, lan| {
            let mut f = Frame::default();
            let action = c.draw(
                &mut Canvas::new(&mut f, &input),
                "Kestrel",
                rows,
                lan,
                None,
                None,
            );
            (action, f)
        };
        let click = |c: &mut Center, rows: &[Row], label: &str, lan| {
            let (_, f) = draw(c, rows, test_input(), lan);
            let t = f.texts.iter().find(|t| t.text == label).unwrap();
            draw(
                c,
                rows,
                Input {
                    mx: t.x + 2.,
                    my: t.y + 3.,
                    pressed: true,
                    ..test_input()
                },
                lan,
            )
        };
        let has = |f: &Frame, label: &str| f.texts.iter().any(|t| t.text == label);
        let mut c = Center::default();
        c.open_tracking();
        click(&mut c, &rows, "Debris", None);
        let (_, f) = click(&mut c, &rows, "Debris 1", None);
        assert!(has(&f, &masses[0]) && !has(&f, &masses[1]));
        let (_, f) = click(&mut c, &rows, "Debris 2", None);
        assert!(has(&f, &masses[1]) && !has(&f, &masses[0]));
        click(&mut c, &rows, "Debris 1", None);
        click(&mut c, &rows, "Delete", None);
        assert_eq!(
            click(&mut c, &rows, "Confirm delete", None).0,
            Some(Choice::Delete(Id::Debris(0)))
        );
        pieces.remove(0);
        rows.clear();
        fragments(&mut rows, &pieces, true);
        let (_, f) = draw(&mut c, &rows, test_input(), None);
        assert!(!has(&f, &masses[0]) && !has(&f, &masses[1]));
        let (_, f) = click(&mut c, &rows, "Debris 1", None);
        assert!(has(&f, &masses[1]) && !has(&f, &masses[0]));
        rows.clear();
        fragments(&mut rows, &pieces, false);
        let (_, f) = draw(
            &mut c,
            &rows,
            test_input(),
            Some(LanSeat {
                pilot: 1,
                hosting: false,
            }),
        );
        assert!(has(&f, &masses[1]) && !has(&f, "Delete"));
    }
}
