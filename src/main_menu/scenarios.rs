//! Each flight starts with its own design. Choosing a practice craft must
//! never replace a workbench or its undo history.
use super::*;
use crate::{Departure, Destination, Editor, Mission};
use astral_explorers::{
    craft::Part,
    flight::Approach,
    recording::{LunarApproach, MoonLanding, Start, StrikeSpeed},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scenario {
    Track,
    Sea,
    Meteors,
    Asteroids,
    Orbit,
    Rendezvous,
    Dock,
    Station,
    Landing,
    Moon,
    Strike,
}

pub(super) enum ImpactPreview {
    Saturn(Box<Flight>),
    Moon([Box<Flight>; 2]),
}

const ALL: [Scenario; 11] = [
    Scenario::Track,
    Scenario::Sea,
    Scenario::Meteors,
    Scenario::Orbit,
    Scenario::Asteroids,
    Scenario::Rendezvous,
    Scenario::Dock,
    Scenario::Station,
    Scenario::Landing,
    Scenario::Moon,
    Scenario::Strike,
];

impl Scenario {
    fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::Track => (
                "Rover Track",
                "Drive over steps, a ramp and low-grip terrain.",
            ),
            Self::Sea => ("Sea Drop", "Try a splashdown in the open ocean."),
            Self::Meteors => (
                "Meteor Watch",
                "Follow three meteors over the space center.",
            ),
            Self::Orbit => (
                "Start in Orbit",
                "Explore a planet or moon from a circular orbit.",
            ),
            Self::Asteroids => ("Asteroid Flyby", "Fly alongside a tumbling asteroid."),
            Self::Rendezvous => ("Rendezvous", "Match another craft's orbit and speed."),
            Self::Dock => ("Docking", "Guide two capsules to a soft capture."),
            Self::Station => ("Station Docking", "Approach a powered station and dock."),
            Self::Landing => (
                "Moon landing",
                "Fly Eagle through the final 120 m of descent.",
            ),
            Self::Moon => (
                "Moon impact",
                "Inspect a vertical or angled impact at 8 km/s.",
            ),
            Self::Strike => (
                "Saturn V impact",
                "Drop one Saturn V onto another at 500 or 250 m/s.",
            ),
        }
    }

    fn icon(self, g: &mut Canvas, x: f32, y: f32, c: Color) {
        match self {
            Self::Track => {
                for dx in [-9., 0., 9.] {
                    g.ring(x + dx, y + 7., 3.1, 1.8, c);
                }
                g.fill(rect(x - 12., y - 3., 24., 5.), c);
                g.fill(rect(x + 4., y - 10., 2., 8.), c);
                g.fill(rect(x + 1., y - 11., 8., 4.), c);
            }
            Self::Sea => {
                g.line((x, y - 12.), (x, y), 2., c);
                for d in [-1., 1.] {
                    g.line((x, y), (x + 5. * d, y - 5.), 2., c);
                }
                for dy in [4., 10.] {
                    for i in 0..4 {
                        let px = x - 12. + i as f32 * 6.;
                        let d = if i % 2 == 0 { 1.5 } else { -1.5 };
                        g.line((px, y + dy + d), (px + 6., y + dy - d), 1.8, c);
                    }
                }
            }
            Self::Meteors => {
                g.ring(x - 6., y + 6., 5., 2., c);
                for (a, b) in [(-10., 2.), (-2., 10.), (-2., 2.)] {
                    g.line((x + a, y + b), (x + a + 12., y + b - 12.), 2., c);
                }
            }
            Self::Orbit => {
                g.circle(x, y, 5., c);
                g.ring(x, y, 12., 1.5, c);
                g.circle(x + 8.5, y - 8.5, 3.5, c);
            }
            Self::Asteroids => {
                let points = [
                    (-11., -2.),
                    (-4., -10.),
                    (5., -8.),
                    (9., 3.),
                    (2., 10.),
                    (-9., 7.),
                    (-11., -2.),
                ];
                for p in points.windows(2) {
                    g.line((x + p[0].0, y + p[0].1), (x + p[1].0, y + p[1].1), 2., c);
                }
                g.ring(x - 4., y, 2., 1.5, c);
                g.circle(x + 11., y - 10., 2., c);
                g.circle(x + 10., y + 10., 1.5, c);
            }
            Self::Rendezvous => {
                g.ring(x, y, 9., 1.8, c);
                g.circle(x, y, 2., c);
                for d in [-1., 1.] {
                    g.line((x + 5. * d, y), (x + 14. * d, y), 1.8, c);
                    g.line((x, y + 5. * d), (x, y + 14. * d), 1.8, c);
                }
            }
            Self::Dock => {
                for d in [-1., 1.] {
                    g.line((x + 3. * d, y - 9.), (x + 3. * d, y + 9.), 2., c);
                    g.line((x + 4. * d, y), (x + 13. * d, y), 6., c);
                    g.line((x + 12. * d, y - 6.), (x + 12. * d, y + 6.), 2., c);
                }
            }
            Self::Landing => {
                g.ring(x, y - 6., 6., 2., c);
                g.line((x - 8., y), (x + 8., y), 2., c);
                for d in [-1., 1.] {
                    g.line((x + 5. * d, y), (x + 10. * d, y + 8.), 2., c);
                    g.line((x + 7. * d, y + 8.), (x + 13. * d, y + 8.), 2., c);
                }
                g.line((x - 13., y + 13.), (x + 13., y + 13.), 1.5, c);
            }
            Self::Moon => {
                g.ring(x - 3., y + 3., 9., 2., c);
                g.ring(x - 6., y + 4., 2., 1.5, c);
                g.line((x + 2., y - 2.), (x + 12., y - 12.), 2., c);
                g.line((x + 2., y - 2.), (x + 9., y - 2.), 2., c);
                g.line((x + 2., y - 2.), (x + 2., y - 9.), 2., c);
            }
            Self::Strike => {
                g.ring(x, y, 2.6, 1.8, c);
                for d in [-1., 1.] {
                    g.line((x, y + 13. * d), (x, y + 6. * d), 2., c);
                    for s in [-1., 1.] {
                        g.line((x, y + 6. * d), (x + 4. * s, y + 10. * d), 2., c);
                        g.line((x + 6. * s, y + 2. * d), (x + 11. * s, y + 5. * d), 2., c);
                    }
                }
            }
            Self::Station => {
                g.fill(rect(x - 2., y - 10., 4., 20.), c);
                g.fill(rect(x - 8., y - 1., 16., 2.), c);
                for d in [-1., 1.] {
                    for dy in [-9., 1.] {
                        g.fill(rect(x + 9. * d - 3., y + dy, 6., 8.), c);
                    }
                }
            }
        }
    }

    fn prepare(self, rendezvous: Approach) -> Result<Page, &'static str> {
        if self == Self::Landing {
            let preview = Start::MoonLanding.run(&MoonLanding::craft())?;
            return Ok(Page::MoonLanding(Box::new(preview.sim)));
        }
        if self == Self::Moon {
            let craft = LunarApproach::craft();
            let preview = |angle| {
                Start::LunarImpact(angle)
                    .run(&craft)
                    .map(|r| Box::new(r.sim))
            };
            return Ok(Page::Strike {
                focus: 0,
                preview: ImpactPreview::Moon([
                    preview(LunarApproach::Vertical)?,
                    preview(LunarApproach::Angled)?,
                ]),
            });
        }
        if self == Self::Strike {
            // Both speeds start in the same pose. Never advance the preview.
            return Ok(Page::Strike {
                focus: 0,
                preview: ImpactPreview::Saturn(Box::new(
                    Start::SaturnStrike(StrikeSpeed::Mps500)
                        .run(&Craft::lunar())?
                        .sim,
                )),
            });
        }
        let mut ship = if self == Self::Sea {
            let mut pod = Craft::empty();
            pod.insert(Part::FriendshipCommand, 0)?;
            Editor::with_design(pod, "Friendship 7", false)
        } else {
            Editor::with_design(Craft::rcs_trainer(), "Mercury RCS", false)
        };
        let approach = match self {
            Self::Rendezvous => Some(rendezvous),
            Self::Dock => Some(Approach::Dock),
            Self::Station => Some(Approach::Station),
            _ => None,
        };
        if let Some(mode) = approach {
            ship.set_approach(mode);
            ship.open_rendezvous()?;
        }
        Ok(Page::Prepare(self, Box::new(ship)))
    }
}

impl Menu {
    pub(crate) fn capture_scenario(&mut self, flag: &str) -> Result<(), &'static str> {
        let scenario = match flag {
            "--sea" => Scenario::Sea,
            "--meteors" => Scenario::Meteors,
            "--asteroids" => Scenario::Asteroids,
            "--orbit" => Scenario::Orbit,
            "--rendezvous" | "--hypervelocity" => Scenario::Rendezvous,
            "--dock" => Scenario::Dock,
            "--station" => Scenario::Station,
            "--saturn" => Scenario::Strike,
            "--lunar-impact" => Scenario::Moon,
            "--moon-landing" => Scenario::Landing,
            _ => {
                return Err(
                    "Expected --sea, --meteors, --asteroids, --orbit, --rendezvous, --hypervelocity, --dock, --station, --saturn, --lunar-impact or --moon-landing",
                );
            }
        };
        let approach = if flag == "--hypervelocity" {
            Approach::Hypervelocity
        } else {
            Approach::default()
        };
        self.show(scenario.prepare(approach)?);
        Ok(())
    }
}

impl Game {
    pub(crate) fn scenarios(&mut self) {
        self.menu.show(Page::Scenarios);
        self.screen = Screen::Menu;
    }

    pub(super) fn draw_scenarios(&mut self, g: &mut Canvas, x: f32) {
        let back_y = 126. + 59. * ALL.len() as f32;
        let y = (g.h - back_y - 44.) * 0.5;
        heading(g, x, y, "Scenarios");
        g.txt(
            x,
            y + 82.,
            15.,
            MUTED,
            NORMAL,
            "Practice without changing your saved worlds.",
        );
        let button = |i: usize| rect(x, y + 114. + i as f32 * 59., WIDTH + 34., 52.);
        navigate(g, &mut self.menu.scenario_focus, ALL.len());
        if pointer_moved(&mut self.menu.pointer, g)
            && let Some(i) = (0..ALL.len()).find(|&i| g.over(button(i)))
        {
            self.menu.scenario_focus = i;
        }
        let mut selected = None;
        for (i, scenario) in ALL.into_iter().enumerate() {
            let r = button(i);
            let active = i == self.menu.scenario_focus;
            let ink = plate(g, r, active);
            scenario.icon(g, r.x + 33., r.cy(), if active { INK } else { GOLD });
            let (name, hint) = scenario.label();
            g.txt(x + 64., r.y + 5., 18., ink, BOLD, name);
            g.txt(
                x + 64.,
                r.y + 28.,
                14.,
                if active { 0x433419ff } else { MUTED },
                NORMAL,
                hint,
            );
            if g.clicked(r) || active && g.hit(13) {
                self.menu.scenario_focus = i;
                selected = Some(scenario);
            }
        }
        if back(g, x, y + back_y) {
            self.menu.show(Page::Main);
        } else if let Some(scenario) = selected {
            if scenario == Scenario::Track {
                self.screen = Screen::Track(Box::default());
            } else {
                match scenario.prepare(Approach::default()) {
                    Ok(page) => self.menu.show(page),
                    Err(error) => self.menu.notify(error),
                }
            }
        }
    }

    pub(super) fn draw_moon_landing(&mut self, g: &mut Canvas) {
        let Page::MoonLanding(ship) = &self.menu.page else {
            unreachable!()
        };
        g.scene(1, rect(0., 0., g.w, g.h), self.elapsed);
        let area = rect(g.w * 0.4, 0., g.w * 0.6, g.h);
        spatial::pilot(
            g,
            area,
            &mut spatial::FlightCamera::default(),
            ship.display_group(),
            ship,
        );
        g.f.scene[18] = self.clouds as u8 as f32;

        let r = rect(54., g.h * 0.5 - 206., 444., 412.);
        let x = r.x + 24.;
        let y = r.y + 24.;
        panel(g, r);
        g.txt(x, y, 14., GOLD, BOLD, "SCENARIOS");
        g.txt(x, y + 25., 30., WHITE, BOLD, Scenario::Landing.label().0);
        g.txt(
            x,
            y + 77.,
            16.,
            WHITE,
            NORMAL,
            "Eagle is tilted 10 degrees and falling at 6 m/s.",
        );
        g.txt(
            x,
            y + 103.,
            15.,
            MUTED,
            NORMAL,
            "Start paused, 120 m above the surveyed site.",
        );
        for (i, (control, action)) in [
            ("P", "Resume the descent."),
            ("W / S", "Level Eagle or click UP below SAS."),
            ("G", "Extend the landing legs."),
            ("Z", "Apply full thrust near 58 m."),
            ("X", "Cut at -1 m/s or at ground contact."),
        ]
        .into_iter()
        .enumerate()
        {
            let line = y + 151. + 29. * i as f32;
            g.txt(x, line, 15., GOLD, BOLD, control);
            g.txt(x + 68., line, 16., WHITE, NORMAL, action);
        }
        let go = key(
            g,
            rect(r.right() - 246., y + 316., 222., 48.),
            "Start Flight    Enter",
            true,
        );
        if back(g, x, y + 318.) {
            self.scenarios();
        } else if go || g.hit(13) {
            self.menu.show(Page::Scenarios);
            self.enter_flight(Mission::moon_landing(self.realtime));
        }
    }

    pub(super) fn draw_strike(&mut self, g: &mut Canvas) {
        let Page::Strike { focus, preview } = &mut self.menu.page else {
            unreachable!()
        };
        let r = rect(54., g.h * 0.5 - 210., 444., 420.);
        let x = r.x + 24.;
        let y = r.y + 24.;
        let button = |i: usize| rect(x, y + 199. + 64. * i as f32, r.w - 48., 56.);
        navigate(g, focus, 2);
        if pointer_moved(&mut self.menu.pointer, g)
            && let Some(i) = (0..2).find(|&i| g.over(button(i)))
        {
            *focus = i;
        }
        let mut camera = spatial::FlightCamera::default();
        let (ship, scenario, intro, heading, labels) = match preview {
            ImpactPreview::Saturn(ship) => {
                camera.frame_strike(ship.display_group().size.height());
                (
                    ship,
                    Scenario::Strike,
                    "Two Saturn Vs, nose to nose, one metre apart.",
                    "IMPACT SPEED",
                    ["500 m/s", "250 m/s"],
                )
            }
            ImpactPreview::Moon(ships) => {
                camera.frame_lunar_impact([LunarApproach::Vertical, LunarApproach::Angled][*focus]);
                (
                    &mut ships[*focus],
                    Scenario::Moon,
                    "8 km/s into the hillside. Contact on the first tick.",
                    "APPROACH RELATIVE TO THE SLOPE",
                    ["Vertical", "Angled"],
                )
            }
        };
        g.scene(1, rect(0., 0., g.w, g.h), self.elapsed);
        let area = rect(g.w * 0.4, 0., g.w * 0.6, g.h);
        spatial::pilot(g, area, &mut camera, ship.display_group(), ship);
        g.f.scene[18] = self.clouds as u8 as f32;

        panel(g, r);
        g.txt(x, y, 14., GOLD, BOLD, "SCENARIOS");
        g.txt(x, y + 25., 30., WHITE, BOLD, scenario.label().0);
        g.txt(x, y + 78., 16., WHITE, NORMAL, intro);
        g.txt(
            x,
            y + 108.,
            15.,
            MUTED,
            NORMAL,
            "Start paused. Drag to orbit, pinch or scroll to zoom.",
        );
        g.txt(
            x,
            y + 130.,
            15.,
            MUTED,
            NORMAL,
            "7   Step one tick      8   Toggle flashes      P   Play",
        );
        g.txt(x, y + 175., 13., GOLD, BOLD, heading);
        let mut selected = None;
        for (i, label) in labels.into_iter().enumerate() {
            let b = button(i);
            let ink = plate(g, b, i == *focus);
            g.txt(x + 20., b.y + 18., 16., ink, BOLD, &(i + 1).to_string());
            g.txt(x + 60., b.y + 14., 22., ink, BOLD, label);
            if scenario == Scenario::Moon {
                g.txt(
                    x + 182.,
                    b.y + 18.,
                    15.,
                    ink,
                    NORMAL,
                    ["8 m clearance", "4.8 m clearance"][i],
                );
            }
            if g.clicked(b) || g.hit(b'1' + i as u8) || *focus == i && g.hit(13) {
                selected = Some(i);
            }
        }
        if back(g, x, y + 328.) {
            self.scenarios();
        } else if let Some(i) = selected {
            self.menu.show(Page::Scenarios);
            let launch = if scenario == Scenario::Moon {
                Mission::lunar_impact(
                    [LunarApproach::Vertical, LunarApproach::Angled][i],
                    self.realtime,
                )
            } else {
                Mission::saturn_strike([StrikeSpeed::Mps500, StrikeSpeed::Mps250][i], self.realtime)
            };
            self.enter_flight(launch);
        }
    }

    pub(super) fn draw_preparation(&mut self, g: &mut Canvas) {
        let Page::Prepare(scenario, ship) = &mut self.menu.page else {
            unreachable!()
        };
        let result = if ship.picking_craft() {
            ship.draw_dialog(g, self.elapsed, Some(&self.editor));
            return;
        } else if ship.preview_open() {
            let action = ship.draw(g, self.elapsed);
            if g.f.scene[2] == 1. {
                g.f.scene[18] = self.clouds as u8 as f32;
            }
            match action {
                Some(Destination::Flight(Departure::Orbit(body))) => {
                    Mission::practice_orbit(ship, body, self.realtime)
                }
                Some(Destination::Flight(from)) => Mission::depart(ship, from, self.realtime),
                _ => {
                    if !ship.preview_open() && *scenario != Scenario::Orbit {
                        self.scenarios();
                    }
                    return;
                }
            }
        } else {
            ship.preview_craft(g, self.elapsed);
            let r = rect(54., g.h * 0.5 - 194., 444., 388.);
            panel(g, r);
            let x = r.x + 24.;
            let y = r.y + 24.;
            let (name, hint) = scenario.label();
            g.txt(x, y, 14., GOLD, BOLD, "SCENARIOS");
            g.txt(x, y + 25., 30., WHITE, BOLD, name);
            g.txt(x, y + 78., 16., WHITE, NORMAL, hint);
            let (tip, controls) = match scenario {
                Scenario::Sea => (
                    "The craft drops from 2.5 m above the water.",
                    "Watch its speed and check whether it floats.",
                ),
                Scenario::Meteors => (
                    "Stay on the pad to follow the incoming rocks.",
                    "Press V to return to your craft.",
                ),
                Scenario::Asteroids => (
                    "The largest rock is your navigation target.",
                    "Use short bursts of RCS to match its motion.",
                ),
                Scenario::Orbit => (
                    "Choose a world to start in orbit around it.",
                    "The first stage activates immediately.",
                ),
                _ => unreachable!("paired flights use the rendezvous preview"),
            };
            g.txt(x, y + 111., 15., MUTED, NORMAL, tip);
            g.txt(x, y + 136., 15., MUTED, NORMAL, controls);
            g.txt(x, y + 194., 13., GOLD, BOLD, "PILOT CRAFT");
            editor::fitted_label(
                g,
                (x, y + 219.),
                x + 248.,
                19.,
                WHITE,
                BOLD,
                ship.design_name(),
            );
            let change = key(
                g,
                rect(r.right() - 156., y + 202., 132., 44.),
                "Load craft",
                false,
            );
            let go = key(
                g,
                rect(r.right() - 246., y + 292., 222., 48.),
                if *scenario == Scenario::Orbit {
                    "Choose World    Enter"
                } else {
                    "Start Flight    Enter"
                },
                true,
            );
            if back(g, x, y + 294.) {
                self.scenarios();
                return;
            }
            if change {
                ship.browse_examples();
                self.menu.notice = None;
                return;
            }
            if !go && !g.hit(13) {
                return;
            }
            let from = match scenario {
                Scenario::Sea => Departure::Splash,
                Scenario::Meteors => Departure::Meteors,
                Scenario::Asteroids => Departure::Asteroids,
                Scenario::Orbit => {
                    ship.open_orbits();
                    return;
                }
                _ => unreachable!(),
            };
            Mission::depart(ship, from, self.realtime)
        };
        self.menu.show(Page::Scenarios);
        self.enter_flight(result);
    }
}
