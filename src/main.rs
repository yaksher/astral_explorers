//! Astral Explorers • first playable lunar expedition
mod air_power;
mod center;
mod chart;
mod checkpoint_jobs;
mod clouds;
mod controls;
mod draw;
mod editor;
mod frame_stats;
mod free_cam;
mod graphics;
mod landscape;
mod main_menu;
mod mission;
mod mission_profile;
mod model;
mod part_preview;
mod pause;
mod platform;
mod sound;
mod space_center;
mod spatial;
mod terrain_capture;
mod terrain_quality;
#[path = "../examples/common/thread_clock.rs"]
mod thread_clock;
mod thumbnails;
#[cfg(test)]
mod touch_camera_tests;
mod touch_gesture;
mod ui_scale;
mod vehicle;
mod view_bytes;
mod visual_art;

use astral_explorers::flight::{Approach, Body, Status};
use controls::Controls;
use draw::Canvas;
use editor::{Departure, Destination, Editor};
use mission::{Action, Mission, View, drive};
use platform::{Frame, Input};

#[derive(Default)]
enum Screen {
    #[default]
    Bay,
    Menu,
    Center,
    Flight(Box<Mission>),
    Track(Box<drive::Track>),
}

#[derive(Default)]
struct Game {
    editor: Editor,
    other_bench: Option<Box<Editor>>,
    center: center::Center,
    menu: main_menu::Menu,
    after_tracking_save: Option<center::Action>,
    world: mission::World,
    lan: Option<Box<Mission>>,
    screen: Screen,
    frame_stats: Option<frame_stats::FrameStats>,
    overlays: pause::Overlays,
    clouds: clouds::CloudQuality,
    graphics: graphics::Graphics,
    terrain_quality: terrain_quality::TerrainQuality,
    ui_scale: ui_scale::UiScale,
    touch: controls::TouchControls,
    elapsed: f32,
    realtime: bool,
    audio: sound::Audio,
}
impl Game {
    fn mission(&mut self) -> &mut Mission {
        let Screen::Flight(mission) = &mut self.screen else {
            panic!("expected a flight")
        };
        mission
    }
    fn launch(&mut self) {
        self.start_flight(Departure::Pad);
    }
    fn enter_flight(&mut self, result: Result<Mission, &'static str>) {
        match result {
            Ok(mut f) => {
                f.set_overlays(self.overlays);
                self.screen = Screen::Flight(Box::new(f));
                // Keep the preference, but don't count time spent in assembly.
                if self.frame_stats.is_some() {
                    self.frame_stats = Some(frame_stats::FrameStats::new());
                }
            }
            Err(why) => self.notify(why),
        }
    }
    fn render(&mut self, input: &Input, frame: &mut Frame) {
        self.render_with_controls(input, frame, input.controls());
    }

    #[cfg(test)]
    fn render_with_touches(
        &mut self,
        input: &Input,
        frame: &mut Frame,
        events: &[platform::TouchEvent],
        primary: Option<u64>,
        cancelled: bool,
    ) {
        self.render_with_controls(
            input,
            frame,
            Controls::Touch(controls::Touches {
                events,
                primary,
                cancelled,
            }),
        );
    }

    fn render_with_controls(&mut self, input: &Input, frame: &mut Frame, controls: Controls<'_>) {
        frame.effects.clear();
        frame.capture_mouse = false;
        // A host changing sources must not carry a draft, gesture or held
        // steering demand into the next control path.
        let touch = matches!(controls, Controls::Touch(_));
        if self.touch.active() != touch || input.focus_lost && touch {
            self.editor.cancel_touch();
            if let Screen::Flight(mission) = &mut self.screen {
                mission.cancel_touch();
            }
            self.touch.reset();
        }
        if input.focus_lost {
            self.audio.stop();
            match &mut self.screen {
                Screen::Flight(mission) => {
                    mission.release_controls();
                    mission.free_cam.release_pointer();
                }
                Screen::Center => self.center.free_cam.release_pointer(),
                Screen::Track(track) => track.release(),
                Screen::Bay | Screen::Menu => {}
            }
            frame.active_labels = 0;
            return;
        }
        self.elapsed += input.dt.clamp(0., 0.1);
        frame.terrain_quality = self.terrain_quality;
        frame.graphics = self.graphics;
        // Acknowledgements can replace the screen or compact the roster.
        // Never deliver a click or launch retry to the new target.
        let waiting = self.lan.as_ref().is_some_and(|m| m.lan_pending());
        let mut quiet = (waiting || self.world.busy()).then(|| Input {
            down: false,
            pressed: false,
            released: false,
            right_down: false,
            right_pressed: false,
            scroll: 0.,
            mouse_dx: 0.,
            mouse_dy: 0.,
            keys: [0; 256],
            hits: [0; 256],
            text_edits: [0; 256],
            ..input.clone()
        });
        if let Some(quiet) = quiet.as_mut() {
            quiet.clear_touches();
        }
        let input = quiet.as_ref().unwrap_or(input);
        self.poll_world();
        let camera_blocked = quiet.is_some() || self.world.busy();
        let routed = match controls {
            Controls::KeyboardMouse => None,
            Controls::Touch(touches) => Some(self.route_touch(input, touches, camera_blocked)),
        };
        let input = routed.as_ref().unwrap_or(input);
        let mut c = Canvas::scaled(frame, input, self.ui_scale);
        if touch {
            c.pointer = controls::PointerSource::Touch(self.touch.pointer);
            if matches!(self.screen, Screen::Bay) {
                self.editor
                    .prepare_touch(&mut c, self.touch.pointer, self.touch.build);
            }
        }
        if self.world.busy() {
            c.fill(draw::rect(0., 0., c.w, c.h), draw::INK);
            c.center(
                c.w * 0.5,
                c.h * 0.5 - 10.,
                18.,
                draw::WHITE,
                draw::BOLD,
                self.world.progress(),
            );
        } else if matches!(self.screen, Screen::Menu) {
            self.draw_main_menu(&mut c);
            self.terrain_quality = c.f.terrain_quality;
        } else if matches!(self.screen, Screen::Center) {
            self.draw_center(&mut c);
            self.terrain_quality = c.f.terrain_quality;
        } else if let Screen::Flight(mission) = &mut self.screen {
            if let Some(stats) = &mut self.frame_stats {
                stats.sample(std::time::Instant::now());
            }
            mission.return_to_hangar = self.editor.is_hangar();
            let action = mission.draw(
                &mut c,
                self.elapsed,
                &mut self.frame_stats,
                &mut self.clouds,
            );
            self.overlays = mission.overlays();
            // The menu applies a new threshold after this frame's mesh is built.
            self.terrain_quality = c.f.terrain_quality;
            // The menu always draws the pilot view, even when opened from the map.
            // A view change in the toolbar takes effect on the following frame.
            let slot = if c.f.scene[2] == 2. { 30 } else { 18 };
            c.f.scene[slot] = self.clouds as u8 as f32;
            if let Some(stats) = &self.frame_stats {
                if mission.brief().is_some() {
                    stats.draw_at(&mut c, 95.);
                } else {
                    stats.draw(&mut c);
                }
            }
            match action {
                Action::Stay => {}
                Action::Revert => self.screen = Screen::Bay,
                Action::Scenarios => self.scenarios(),
                Action::LeaveNetwork => self.disconnect(),
                Action::Return => self.return_to_center(),
                Action::ResetWorld => {
                    self.world.save(None);
                    if !self.world.persistent {
                        self.home()
                    }
                }
                Action::Retry => {
                    let result = mission.retry(&self.editor);
                    self.enter_flight(result);
                }
            }
        } else if let Screen::Track(track) = &mut self.screen {
            if track.draw(&mut c) {
                self.scenarios();
            }
            c.f.scene[18] = self.clouds as u8 as f32;
        } else {
            if input.pilot_changed {
                self.editor.notify("File selected  /  Run File in flight");
            }
            match self.editor.draw(&mut c, self.elapsed) {
                Some(Destination::Center) => self.home(),
                Some(Destination::Flight(from)) => self.start_flight(from),
                None => {}
            }
            if c.f.scene[2] == 1. {
                // Rendezvous setup shares the flight scene and sky.
                c.f.scene[18] = self.clouds as u8 as f32;
            }
        }
        if waiting && self.lan.as_ref().is_some_and(|m| m.lan_pending()) {
            let r = draw::rect(c.w * 0.5 - 118., 82., 236., 38.);
            draw::well(&mut c, r);
            c.center(
                r.cx(),
                r.y + 10.,
                14.,
                draw::GOLD,
                draw::BOLD,
                "Waiting for the host...",
            );
        }
        if self.realtime {
            if let Screen::Flight(mission) = &self.screen
                && let Some(mix) = mission.effects.mix
            {
                self.audio.update(mix);
            } else {
                self.audio.stop();
            }
        }
        self.graphics = c.f.graphics;
        if c.f.scene[2] == 1. {
            c.f.scene[68] = f32::from(self.graphics.lighting);
            c.f.scene[83] = f32::from(self.graphics.distortion);
        }
        if self.ui_scale != c.ui_scale {
            self.ui_scale = c.ui_scale;
            if self.realtime
                && let Err(error) = self.ui_scale.persist()
            {
                eprintln!("Could not save the UI scale ({error})");
            }
        }
        // Keep unused text buffers for the next screen transition.
        c.f.active_labels = c.text_count;
    }
}

fn seconds(arg: Option<String>, default: f64) -> Result<f64, &'static str> {
    let Some(value) = arg else { return Ok(default) };
    value
        .parse::<f64>()
        .ok()
        .filter(|v| (0.0..=864_000.).contains(v))
        .ok_or("Expected simulation seconds from 0 to 864000")
}

fn capture_craft(path: &str) -> Result<astral_explorers::craft::Craft, &'static str> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        eprintln!("Could not read {path}: {error}");
        "Could not read craft file"
    })?;
    astral_explorers::craft::Craft::decode(&text)
}

fn main() -> Result<(), &'static str> {
    let mut args = std::env::args().skip(1);
    #[cfg(target_os = "ios")]
    let mode: Option<String> = None;
    #[cfg(not(target_os = "ios"))]
    let mode = args.next();
    if mode.as_deref() == Some("--replay-frame") {
        let (Some(source), Some(out), None) = (args.next(), args.next(), args.next()) else {
            return Err("Expected --replay-frame FRAME.kfr OUTPUT.png");
        };
        return platform::replay(&source, &out);
    }
    astral_explorers::craft::load_parts()?;
    let mut game = Game {
        editor: Editor::lunar(),
        ..Default::default()
    };
    if matches!(mode.as_deref(), None | Some("--capture")) {
        game.ui_scale = ui_scale::UiScale::startup(mode.is_none())?;
        game.clouds = clouds::CloudQuality::startup()?;
        game.graphics = graphics::Graphics::startup()?;
        game.terrain_quality = terrain_quality::TerrainQuality::startup()?;
    }
    match mode.as_deref() {
        None => {
            game.realtime = true;
            game.main_menu();
            platform::run("Astral Explorers", 1440, 900, move |i, f| game.render(i, f))
        }
        #[cfg(feature = "civilian-profile")]
        Some("--profile-civilian") => {
            let case = args.next();
            if args.next().is_some() {
                return Err("Expected a single diagnostic scenario");
            }
            platform::civilian_cpu_profile::run(case.as_deref().unwrap_or("all"))?;
        }
        Some("--mission") => {
            let seconds = seconds(args.next(), 600_000.)?;
            game.launch();
            let m = game.mission();
            m.run.sim.launch();
            let mut last = (m.run.sim.body, m.run.sim.stages().len());
            while m.run.sim.time < seconds && m.run.sim.status == Status::Flying {
                m.advance_preview(seconds);
                if (m.run.sim.body, m.run.sim.stages().len()) != last {
                    println!(
                        "T+{:.1}   {:?}   {} stages   {:.0} m altitude",
                        m.run.sim.time,
                        m.run.sim.body,
                        m.run.sim.stages().len(),
                        m.run.sim.altitude()
                    );
                    last = (m.run.sim.body, m.run.sim.stages().len());
                }
            }
            let sim = &m.run.sim;
            println!(
                "T+{:.1}   {:?}   {:?}   altitude {:.1} m   fuel {:.1}%   {:.0} m/s remaining",
                sim.time,
                sim.body,
                sim.status,
                sim.altitude(),
                sim.fuel_fraction() * 100.,
                sim.delta_v()
            );
            if sim.status != Status::Landed || sim.body != astral_explorers::flight::Body::Moon {
                std::process::exit(1)
            }
            println!(
                "Surface contact {:.2} m/s   peak load {:.2} g",
                sim.touchdown_speed, sim.peak_g
            );
        }
        Some("--capture") => {
            let path = args.next().ok_or("--capture requires a PNG path")?;
            let mode = args.next().unwrap_or_default();
            let mut args = args.collect::<Vec<_>>().into_iter();
            if mode == "timeline" {
                return mission_profile::capture(game, &path, args);
            }
            if mode == "terrain" {
                return terrain_capture::capture(&path, args.as_slice(), game.terrain_quality);
            }
            if mode == "track" {
                return drive::capture(
                    &path,
                    args,
                    game.clouds,
                    game.terrain_quality,
                    game.ui_scale,
                );
            }
            if !matches!(
                mode.as_str(),
                "" | "bay"
                    | "main-menu"
                    | "scenarios"
                    | "saturn"
                    | "lunar-impact"
                    | "multiplayer"
                    | "settings"
                    | "hangar"
                    | "center"
                    | "center-menu"
                    | "tracking"
                    | "center-fleet"
                    | "recording"
                    | "saved-flight"
                    | "pad"
                    | "runway"
                    | "boarding"
                    | "eva"
                    | "flight"
                    | "map"
                    | "chute"
                    | "bailout"
                    | "entry"
                    | "transonic"
                    | "range"
                    | "arm"
                    | "meteors"
                    | "asteroids"
                    | "crash"
                    | "crumple"
                    | "broadside"
                    | "tear"
                    | "nose"
                    | "scrape"
                    | "splash"
                    | "orbit"
                    | "jets"
                    | "rendezvous"
                    | "slide"
                    | "program"
            ) {
                return Err(concat!(
                    "Unknown view. Use main-menu, multiplayer, scenarios, saturn, lunar-impact, settings, center, center-menu, center-fleet, tracking, bay, hangar, pad, runway, ",
                    "boarding, eva, flight, chute, entry, transonic, splash, range, arm, meteors, ",
                    "asteroids, crash, crumple, broadside, tear, nose, scrape, orbit, jets, ",
                    "rendezvous, slide, program, track, terrain, map, recording, timeline or saved-flight",
                ));
            }
            let mut preview_hover = None;
            let hover_args =
                |args: &mut std::vec::IntoIter<String>, timed: bool| -> Result<_, &'static str> {
                    let mut coordinate = || {
                        args.next()
                            .and_then(|s| s.parse::<f32>().ok())
                            .filter(|v| v.is_finite())
                            .ok_or("Expected hover pixel coordinate")
                    };
                    let x = coordinate()?;
                    let y = coordinate()?;
                    let age = if timed {
                        seconds(Some(args.next().ok_or("Missing hover seconds")?), 0.)? as f32
                    } else {
                        0.
                    };
                    Ok((x, y, age))
                };
            if mode == "hangar" {
                game.open_bench(true);
            }
            let mut assembly_craft_loaded = false;
            if matches!(mode.as_str(), "bay" | "hangar")
                && let Some(option) = args.next()
            {
                match option.as_str() {
                    "--craft" => {
                        let path = args.next().ok_or("--craft requires a design file")?;
                        game.editor.replace(capture_craft(&path)?);
                        assembly_craft_loaded = true;
                    }
                    "--hover-preview" => preview_hover = Some(hover_args(&mut args, true)?),
                    "--find" => game.editor.filter_parts(
                        &args
                            .next()
                            .ok_or("--find requires a part name or fragment")?,
                    )?,
                    "--category" => {
                        let name = args.next().ok_or("--category requires a part category")?;
                        game.editor.capture_category(&name)?;
                    }
                    "--examples" => {
                        if args.len() != 0 {
                            return Err("--examples takes no arguments");
                        }
                        game.editor.browse_examples();
                    }
                    "--jets" => game.editor.load_jets(),
                    "--orbits" => game.editor.open_orbits(),
                    "--debug" => game.editor.open_debug(),
                    "--legs" | "--blocked-legs" => {
                        if option == "--blocked-legs" {
                            let craft = astral_explorers::craft::Craft::decode(include_str!(
                                "../examples/gear-fit.craft"
                            ))?;
                            game.editor.replace(craft);
                        }
                        game.editor.capture_legs(seconds(args.next(), 2.4)?)?;
                    }
                    "--wind" => game.editor.open_wind()?,
                    "--wind-frame" => game.editor.capture_wind_frame()?,
                    "--wind-mach" => game.editor.capture_wind_mach()?,
                    "--wind-roll" => game.editor.capture_wind_roll()?,
                    "--engine" => game.editor.capture_engine()?,
                    "--airfoil" => game.editor.capture_airfoil()?,
                    "--wind-compare" => game.editor.capture_comparison()?,
                    "--optimize" | "--optimize-aircraft" => game
                        .editor
                        .capture_optimization(option == "--optimize-aircraft")?,
                    "--tank" | "--booster" => game.editor.capture_tank(option == "--booster")?,
                    "--struts" => {
                        game.editor
                            .replace(astral_explorers::craft::Craft::decode(include_str!(
                                "../examples/struts.craft"
                            ))?);
                        game.editor.open_struts();
                    }
                    "--welds" | "--loads" => {
                        let mut craft = astral_explorers::craft::Craft::decode(include_str!(
                            "../examples/weld-yard.craft"
                        ))?;
                        if option == "--loads" {
                            let seams = craft
                                .weld_sites()
                                .into_iter()
                                .filter(|s| !s.blocked)
                                .map(|s| s.slots)
                                .collect();
                            craft = craft.with_welds(seams)?;
                            game.editor.show_loads();
                        }
                        game.editor.replace(craft);
                        if option == "--welds" {
                            game.editor.open_welds();
                        }
                    }
                    _ => {
                        return Err(
                            "Expected --craft, --category, --examples, --find, --hover-preview, --orbits, --debug, --welds, --struts, --loads, --wind, --wind-frame, --wind-mach, --wind-roll, --engine, --airfoil, --optimize, --optimize-aircraft, --wind-compare, --tank, --booster, --jets, --legs or --blocked-legs",
                        );
                    }
                }
            }
            if matches!(mode.as_str(), "bay" | "hangar")
                && let Some(flag) = args.next()
            {
                if flag == "--configure" && assembly_craft_loaded {
                    let slot = args
                        .next()
                        .and_then(|s| s.parse().ok())
                        .ok_or("Expected part index")?;
                    game.editor.capture_config(slot)?;
                } else if flag == "--place" && assembly_craft_loaded {
                    let label = args.next().ok_or("Missing part label")?;
                    let copies = args
                        .next()
                        .and_then(|v| v.parse().ok())
                        .ok_or("Missing copy count")?;
                    game.editor.capture_placement(&label, copies)?;
                    preview_hover = Some(hover_args(&mut args, false)?);
                } else if flag == "--wind-frame" && assembly_craft_loaded {
                    game.editor.capture_wind_frame()?;
                } else if flag == "--wind-mach" && assembly_craft_loaded {
                    game.editor.capture_wind_mach()?;
                } else if flag == "--wind-roll" && assembly_craft_loaded {
                    game.editor.capture_wind_roll()?;
                } else if flag == "--wind" && assembly_craft_loaded {
                    game.editor.open_wind()?;
                } else if flag == "--airfoil" && assembly_craft_loaded {
                    game.editor.capture_airfoil()?;
                } else if flag == "--wind-compare" && assembly_craft_loaded {
                    game.editor.capture_comparison()?;
                } else if assembly_craft_loaded
                    && matches!(flag.as_str(), "--optimize" | "--optimize-aircraft")
                {
                    game.editor
                        .capture_optimization(flag == "--optimize-aircraft")?;
                } else if flag == "--legs" && assembly_craft_loaded {
                    game.editor.capture_legs(seconds(args.next(), 2.4)?)?;
                } else if flag == "--welds" && assembly_craft_loaded {
                    game.editor.open_welds();
                } else if flag == "--struts" && assembly_craft_loaded {
                    game.editor.open_struts();
                } else {
                    if flag != "--hover-preview" || preview_hover.is_some() {
                        return Err(
                            "Expected --hover-preview X Y SECONDS, --place LABEL COPIES X Y, --configure INDEX, --wind, --wind-frame, --wind-mach, --wind-roll, --airfoil, --optimize, --optimize-aircraft, --wind-compare, --welds, --struts or --legs SECONDS after --craft",
                        );
                    }
                    preview_hover = Some(hover_args(&mut args, true)?);
                }
            }
            let mut custom_flight_craft = false;
            if mode == "runway" {
                game.editor = Editor::plane_bench();
            }
            if matches!(
                mode.as_str(),
                "pad" | "runway" | "orbit" | "entry" | "chute" | "bailout" | "transonic" | "flight"
            ) {
                let mut remaining = Vec::new();
                while let Some(arg) = args.next() {
                    if arg == "--craft" {
                        if custom_flight_craft {
                            return Err("Duplicate --craft option");
                        }
                        let path = args.next().ok_or("--craft requires a design file")?;
                        game.editor.replace(capture_craft(&path)?);
                        custom_flight_craft = true;
                    } else {
                        remaining.push(arg);
                    }
                }
                args = remaining.into_iter();
            }
            let mut range_air = false;
            let mut range_charge = false;
            let mut range_turret = false;
            if matches!(mode.as_str(), "meteors" | "asteroids") {
                game.editor
                    .replace(astral_explorers::craft::Craft::rcs_target());
            }
            if mode == "arm" {
                game.editor
                    .replace(astral_explorers::craft::Craft::decode(include_str!(
                        "../examples/inspection-arm.craft"
                    ))?);
            }
            if mode == "range" {
                while let Some(flag) = args.as_slice().first().map(String::as_str) {
                    match flag {
                        "--air" if !range_air => range_air = true,
                        "--charge" if !range_charge && !range_turret => range_charge = true,
                        "--turret" if !range_turret && !range_charge => range_turret = true,
                        "--air" | "--charge" | "--turret" => {
                            return Err("Conflicting range options");
                        }
                        _ => break,
                    }
                    args.next();
                }
                use astral_explorers::craft::{Config, Craft, Part, TankShape};
                let mut craft = Craft::empty();
                craft.insert(Part::FriendshipCommand, 0)?;
                craft.insert(Part::DescentTank, 1)?;
                let diameter = TankShape::micrometres(Part::FriendshipCommand.spec().width);
                craft.set_config(
                    1,
                    Config {
                        fuel: 0,
                        oxidizer: 0,
                        tank: Some(TankShape {
                            top_um: diameter,
                            bottom_um: diameter,
                            height_um: 1_700_000,
                            ..TankShape::for_part(Part::DescentTank).expect("adjustable tank")
                        }),
                        ..Config::for_part(Part::DescentTank)
                    },
                )?;
                craft.attach(
                    if range_charge {
                        Part::Nova
                    } else if range_turret {
                        Part::Turret
                    } else {
                        Part::Cannon
                    },
                    1,
                    90,
                    0,
                    1,
                )?;
                game.editor.replace(craft);
            }
            let drop_test = matches!(
                mode.as_str(),
                "crash" | "crumple" | "broadside" | "tear" | "nose" | "scrape"
            );
            if !custom_flight_craft {
                use astral_explorers::craft::{Craft, Part};
                let craft = match mode.as_str() {
                    "crumple" | "broadside" | "tear" | "nose" => {
                        Some(Craft::decode("KSP7 0 AaBaCaDaEaIaFaHa")?)
                    }
                    _ if drop_test => Some(Craft::decode("KSP7 0 AaBa")?),
                    "chute" => Some(Craft::decode(include_str!("../examples/friendship.craft"))?),
                    "entry" | "transonic" | "splash" | "bailout" => {
                        let mut craft = Craft::empty();
                        craft.insert(Part::FriendshipCommand, 0)?;
                        Some(craft)
                    }
                    _ => None,
                };
                if let Some(craft) = craft {
                    game.editor.replace(craft);
                }
            }
            let replay = matches!(mode.as_str(), "recording" | "saved-flight");
            if mode == "multiplayer" {
                game.main_menu();
                game.menu.multiplayer();
            } else if matches!(mode.as_str(), "saturn" | "lunar-impact") {
                use astral_explorers::recording::{LunarApproach, StrikeSpeed};
                let choice = args.next();
                let ticks = if args.as_slice().first().is_some_and(|flag| flag == "--tick") {
                    args.next();
                    args.next()
                        .and_then(|v| v.parse::<u32>().ok())
                        .ok_or("Expected impact tick")?
                } else {
                    0
                };
                let mission = if mode == "saturn" {
                    let speed = match choice.as_deref() {
                        Some("500") => StrikeSpeed::Mps500,
                        Some("250") => StrikeSpeed::Mps250,
                        _ => return Err("Expected Saturn V impact speed 500 or 250 in m/s"),
                    };
                    Mission::capture_strike(speed, ticks)?
                } else {
                    let angle = match choice.as_deref() {
                        Some("vertical") => LunarApproach::Vertical,
                        Some("angled") => LunarApproach::Angled,
                        _ => return Err("Expected Moon impact approach vertical or angled"),
                    };
                    Mission::lunar_impact(angle, false)?.capture_impact(ticks)?
                };
                game.screen = Screen::Flight(Box::new(mission));
            } else if mode == "scenarios" {
                game.scenarios();
                if let Some(flag) = args.next() {
                    game.menu.capture_scenario(&flag)?;
                    if args.len() != 0 {
                        return Err("Choose one scenario preview");
                    }
                }
            } else if matches!(mode.as_str(), "main-menu" | "settings") {
                game.main_menu();
                if mode == "settings" {
                    game.menu.settings();
                }
            } else if matches!(
                mode.as_str(),
                "center" | "center-menu" | "tracking" | "center-fleet"
            ) {
                game.home();
                if mode == "center-menu" {
                    game.center.pause = Some(pause::Tab::default());
                } else if mode == "center-fleet" {
                    for _ in 0..3 {
                        game.launch();
                        game.mission().capture_menu(true);
                        game.return_to_center();
                    }
                } else if mode == "tracking" {
                    // Exercise the real station against a local fleet without
                    // opening the user's world or writing any checkpoints.
                    game.launch();
                    let m = game.mission();
                    m.run.sim.launch();
                    for _ in 0..80 {
                        m.advance(0.125);
                    }
                    m.run.sim.stage();
                    m.capture_menu(true);
                    game.return_to_center();
                    game.editor.load_jets();
                    game.start_flight(Departure::Orbit(Body::Earth));
                    game.mission().capture_menu(true);
                    game.return_to_center();
                    game.editor = Editor::lunar();
                    game.launch();
                    game.mission().capture_menu(true);
                    game.return_to_center();
                    game.center.open_tracking();
                }
            } else if replay {
                let source = args
                    .next()
                    .ok_or("Expected recording path or saved flight directory")?;
                let source = std::path::Path::new(&source);
                let m = if mode == "recording" {
                    let tick = if args.as_slice().first().is_some_and(|flag| flag == "--tick") {
                        args.next();
                        Some(
                            args.next()
                                .ok_or("Missing control tick")?
                                .parse()
                                .map_err(|_| "Expected a nonnegative control tick")?,
                        )
                    } else {
                        None
                    };
                    platform::protect_capture_input(source, &path)?;
                    Mission::capture_recording(source, tick)?
                } else {
                    Mission::protect_slots(source, &path)?;
                    Mission::capture_saved(source)?
                };
                game.screen = Screen::Flight(Box::new(m));
            } else if !matches!(mode.as_str(), "" | "bay" | "hangar") {
                let pair_map =
                    mode == "map" && args.as_slice().first().is_some_and(|s| s == "--rendezvous");
                if pair_map {
                    args.next();
                }
                let mut approach = Approach::default();
                let departure = match if pair_map {
                    "rendezvous"
                } else {
                    mode.as_str()
                } {
                    "splash" => Departure::Splash,
                    "runway" => Departure::Runway,
                    "boarding" => Departure::Boarding,
                    "eva" => {
                        game.editor.load_jets();
                        Departure::Orbit(Body::Earth)
                    }
                    "rendezvous" => {
                        game.editor.load_jets();
                        let mode = match args.as_slice().first().map(String::as_str) {
                            Some("--impact") => Some(Approach::Impact),
                            Some("--hypervelocity") => Some(Approach::Hypervelocity),
                            Some("--formation") => Some(Approach::Formation),
                            Some("--dock") => Some(Approach::Dock),
                            Some("--station") => Some(Approach::Station),
                            _ => None,
                        };
                        if let Some(mode) = mode {
                            approach = mode;
                            game.editor.set_approach(mode);
                            args.next();
                        }
                        Departure::Rendezvous
                    }
                    "jets" | "slide" | "program" => {
                        game.editor.load_jets();
                        Departure::Orbit(Body::Earth)
                    }
                    "range" if !range_air => Departure::Orbit(Body::Earth),
                    "arm" => Departure::Orbit(Body::Earth),
                    "meteors" => Departure::Meteors,
                    "asteroids" => Departure::Asteroids,
                    "orbit" => {
                        if !custom_flight_craft {
                            game.editor.load_jets();
                        }
                        let name = args.next().ok_or("Missing orbit destination")?;
                        Departure::Orbit(Body::named(&name).ok_or("Unknown orbit destination")?)
                    }
                    _ => Departure::Pad,
                };
                game.start_flight(departure);
                let m = game.mission();
                if mode == "map" {
                    m.view = View::Map
                }
                if mode == "boarding" || mode == "eva" {
                    use astral_explorers::pilot::{Command, Sticks};
                    let space = mode == "eva";
                    if space {
                        m.run.command(Command::Eva);
                    }
                    let duration = seconds(args.next(), if space { 1.2 } else { 1.5 })?;
                    m.run.command(Command::Sticks(Sticks {
                        pitch: if space { 1 } else { -1 },
                        ..Default::default()
                    }));
                    m.advance(duration);
                } else if mode != "pad" {
                    if mode == "jets" {
                        m.preview_translation();
                    } else if mode == "slide" {
                        m.slide_program();
                    } else if mode == "program" {
                        let file = args.next().ok_or("Expected a pilot file path")?;
                        m.capture_program(std::path::Path::new(&file));
                    } else if !matches!(
                        mode.as_str(),
                        "splash"
                            | "runway"
                            | "orbit"
                            | "broadside"
                            | "tear"
                            | "nose"
                            | "meteors"
                            | "asteroids"
                    ) {
                        m.run.sim.launch();
                    }
                    if mode == "nose" {
                        m.run.sim.nose_test();
                        m.camera.set_view("auto", 1.15)?;
                    } else if mode == "tear" {
                        m.run.sim.tear_test();
                        m.camera.set_view("auto", 1.85)?;
                    } else if mode == "broadside" {
                        m.run.sim.broadside_test();
                        m.camera.set_view("auto", 1.86)?;
                    } else if matches!(mode.as_str(), "entry" | "transonic" | "chute" | "bailout")
                        || drop_test
                        || (mode == "range" && range_air)
                    {
                        use astral_explorers::flight::{EARTH_RADIUS, Vec3};
                        let f = &mut m.run.sim;
                        f.set_autopilot(false);
                        f.set_throttle(0.);
                        let (height, east, up) = match mode.as_str() {
                            "chute" => {
                                f.stage();
                                (EARTH_RADIUS + 480., 0., -90.)
                            }
                            "bailout" => (EARTH_RADIUS + 480., 10., -24.),
                            "scrape" => (f.pos.y + 0.07, 25., -1.2),
                            "crash" => (f.pos.y + 1.5, 3., -34.),
                            "crumple" => (f.pos.y + 0.002, 0., -20.),
                            "transonic" | "range" => (EARTH_RADIUS + 5500., 315., 0.),
                            _ => (EARTH_RADIUS + 86_000., 7600., -660.),
                        };
                        f.pos = Vec3::Y * height;
                        let wind = if mode == "transonic" && custom_flight_craft {
                            f.direction() * east
                        } else {
                            Vec3::new(east, up, 0.)
                        };
                        f.vel = f.body.surface_velocity(f.pos) + wind;
                        if mode == "entry" {
                            f.set_hold(astral_explorers::flight::Hold::Retrograde);
                        } else if mode == "bailout" {
                            use astral_explorers::pilot::Command;
                            if !f.eva_available() {
                                return Err("Bailout requires a crewed capsule");
                            }
                            m.run.command(Command::Eva);
                            m.run.command(Command::SuitChute);
                        }
                    }
                    if mode == "range" {
                        use astral_explorers::pilot::Command;
                        m.camera.set_view("free", 3.)?;
                        if range_turret {
                            let axes: Vec<_> = m.run.sim.joints().collect();
                            for (axis, goal) in axes.iter().zip([65, 40]) {
                                m.run.command(Command::Joint {
                                    id: axis.id as u32,
                                    goal: Some(goal),
                                });
                            }
                        } else {
                            m.run.command(if range_charge {
                                Command::Stage
                            } else {
                                Command::Fire
                            });
                        }
                    }
                    if mode == "arm" {
                        use astral_explorers::pilot::Command;
                        m.camera.set_view("free", 3.)?;
                        for (id, goal) in [(1, 100), (2, 100), (3, 12)] {
                            m.run.command(Command::Joint {
                                id,
                                goal: Some(goal),
                            });
                        }
                    }
                    let duration = if matches!(
                        mode.as_str(),
                        "range" | "arm" | "meteors" | "asteroids" | "runway" | "rendezvous" | "map"
                    ) && args
                        .as_slice()
                        .first()
                        .is_some_and(|s| s.starts_with("--"))
                    {
                        None
                    } else {
                        args.next()
                    };
                    let stop = seconds(
                        duration,
                        match mode.as_str() {
                            "entry" => 25.,
                            "transonic" => 0.01,
                            "range" => {
                                if range_charge {
                                    1.3
                                } else if range_turret {
                                    1.05
                                } else {
                                    0.05
                                }
                            }
                            "arm" | "runway" => 4.,
                            "meteors" => 8.,
                            "asteroids" => 1.,
                            "chute" | "bailout" => 8.,
                            "crash" | "scrape" => 0.2,
                            "crumple" => 0.35,
                            "broadside" => 10.,
                            "tear" => 0.5,
                            "nose" => 0.22,
                            "splash" => 5.,
                            _ if approach == Approach::Station => 25.,
                            "map" if pair_map => 1.,
                            "jets" | "rendezvous" | "orbit" => 1.,
                            "slide" | "program" => 6.,
                            _ => 115.,
                        },
                    )?;
                    if mode == "runway" && stop > 0. {
                        m.run
                            .command(astral_explorers::pilot::Command::Throttle(1.));
                    }
                    // Headless flight has no intermediate draw calls. Sample
                    // at the same tick cadence for any requested load trace.
                    let trace = args.as_slice().iter().any(|arg| arg == "--loads");
                    let hypervelocity = approach == Approach::Hypervelocity;
                    // At 8 km/s an extra tick for rounding error would skip
                    // 133 m of approach or advance beyond the first strike.
                    let end = if hypervelocity { stop - 1e-9 } else { stop };
                    while m.run.sim.time < end
                        && m.run.running()
                        && (drop_test
                            || hypervelocity
                            || matches!(mode.as_str(), "meteors" | "bailout")
                            || (mode == "range" && range_charge)
                            || m.run.sim.status == Status::Flying)
                    {
                        if range_turret
                            && m.run.sim.time >= 1.
                            && m.run.sim.ammunition() == Some((6, true))
                        {
                            m.run.command(astral_explorers::pilot::Command::Fire);
                        }
                        if drop_test
                            || hypervelocity
                            || matches!(mode.as_str(), "meteors" | "range")
                        {
                            let before = m.run.sim.time;
                            m.advance(1. / 60.);
                            if hypervelocity
                                && (m.run.sim.time <= before || m.run.sim.encounters.limited)
                            {
                                return Err(
                                    "Hypervelocity capture stopped before the requested frame",
                                );
                            }
                        } else {
                            m.advance_preview(stop);
                        }
                        if trace && stop - m.run.sim.time <= 12. {
                            m.record_capture_load();
                        }
                    }
                }
            }
            // Reproduce camera views and planning controls without a window.
            let mut cursor = None;
            let mut right_click = false;
            let mut args = args.peekable();
            let mut menu = false;
            let mut graphics = false;
            let mut debug = false;
            let mut paused = false;
            let mut hide_flashes = false;
            let mut store = None;
            // Include every live departure and restored flight. A second
            // list of destinations silently lost runway camera/input flags.
            if matches!(game.screen, Screen::Flight(_)) {
                let number = |s: String| {
                    s.parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or("Expected a finite number")
                };
                let map = if replay && args.next_if(|s| s == "--map").is_some() {
                    game.mission().view = View::Map;
                    true
                } else {
                    game.mission().view == View::Map
                };
                let mut body_focus = None;
                let mut node_focus = false;
                let mut map_view = None;
                if map && let Some(angle) = args.next_if(|s| !s.starts_with("--")) {
                    let angle = number(angle)?;
                    let tilt = number(args.next().ok_or("Missing tilt in degrees")?)?;
                    let zoom = number(args.next().ok_or("Missing zoom factor")?)?;
                    map_view = Some((angle, tilt, zoom));
                    if let Some(x) = args.next_if(|s| !s.starts_with("--")) {
                        cursor = Some((
                            number(x)? as f32,
                            number(args.next().ok_or("Missing cursor Y")?)? as f32,
                        ));
                    }
                }
                while let Some(flag) = args.next() {
                    if flag == "--menu" {
                        menu = true;
                        continue;
                    }
                    if flag == "--graphics" {
                        graphics = true;
                        continue;
                    }
                    if flag == "--debug" {
                        debug = true;
                        continue;
                    }
                    if flag == "--save-flight" && mode == "recording" && store.is_none() {
                        store = Some(args.next().ok_or("Missing save directory")?);
                        continue;
                    }
                    if flag == "--paused" {
                        if map || replay || paused {
                            return Err("--paused requires a live pilot view");
                        }
                        paused = true;
                        continue;
                    }
                    if flag == "--hide-flashes" {
                        if !paused || hide_flashes {
                            return Err("Use --hide-flashes once after --paused");
                        }
                        hide_flashes = true;
                        continue;
                    }
                    if flag == "--aero" && !map {
                        game.mission().show_aero();
                        continue;
                    }
                    if flag == "--data" && !map {
                        game.mission().show_data();
                        continue;
                    }
                    if flag == "--loads" && !map {
                        game.mission().show_loads();
                        continue;
                    }
                    if flag == "--camera" && !map {
                        let name = args.next().ok_or("Missing camera mode")?;
                        let zoom = number(args.next().ok_or("Missing camera zoom factor")?)?;
                        game.mission().camera.set_view(&name, zoom)?;
                        continue;
                    }
                    if flag == "--right-click" && !map {
                        cursor = Some((
                            number(args.next().ok_or("Missing part X")?)? as f32,
                            number(args.next().ok_or("Missing part Y")?)? as f32,
                        ));
                        right_click = true;
                        continue;
                    }
                    if flag == "--right-click" && cursor.is_some() {
                        right_click = true;
                        continue;
                    }
                    if flag == "--rotating-frame" && map {
                        game.mission().chart.set_rotating_frame(true);
                        continue;
                    }
                    if flag == "--focus-node" && map {
                        body_focus = None;
                        node_focus = true;
                        continue;
                    }
                    if flag == "--focus-body" && map {
                        node_focus = false;
                        let name = args.next().ok_or("Missing body name")?;
                        if name.eq_ignore_ascii_case("system") {
                            body_focus = None;
                            game.mission().chart.focus_system();
                        } else {
                            body_focus =
                                Some(Body::named(&name).ok_or("Expected a world name or system")?);
                        }
                        continue;
                    }
                    if flag != "--node" {
                        return Err("Expected --node followed by time and three velocity changes");
                    }
                    let mut field = || number(args.next().ok_or("Missing maneuver value")?);
                    let node = astral_explorers::flight::Maneuver {
                        time: field()?,
                        prograde: field()?,
                        normal: field()?,
                        radial: field()?,
                    };
                    let flight = game.mission();
                    if node.time < flight.run.sim.time
                        || [node.prograde, node.normal, node.radial]
                            .iter()
                            .any(|v| v.abs() > 10_000.)
                    {
                        return Err("Maneuver outside planning range");
                    }
                    flight.chart.add_node(node);
                }
                if node_focus {
                    game.mission().chart.focus_node();
                } else if let Some(body) = body_focus {
                    let m = game.mission();
                    m.chart.refresh(&m.run.sim);
                    m.chart.focus_body(body);
                }
                if let Some((angle, tilt, zoom)) = map_view {
                    game.mission().chart.camera.set_view(angle, tilt, zoom);
                }
                if let Some(dir) = store {
                    let dir = std::path::Path::new(&dir);
                    Mission::protect_slots(dir, &path)?;
                    game.mission().publish_capture(dir)?;
                    // The slot may not have existed before publication.
                    // Recheck actual file identity before rendering.
                    Mission::protect_slots(dir, &path)?;
                }
                if debug {
                    game.mission().capture_debug();
                } else if graphics {
                    game.mission().capture_graphics();
                } else if replay || menu {
                    game.mission().capture_menu(menu);
                }
            }
            // A live presentation profile starts the worker on the first
            // drawable, after shader compilation and scene setup.
            let profile_live = std::env::var_os("ASTRAL_EXPLORERS_PROFILE").is_some()
                && std::env::var("ASTRAL_EXPLORERS_PRESENT").is_ok_and(|s| s == "uncapped");
            if paused {
                if menu || graphics || debug || profile_live {
                    return Err("Choose a paused flight, a menu or a live profile");
                }
                game.mission().pause_for_capture(hide_flashes)?;
            }
            let mut timing = None;
            if !platform::screenshot(&path, 1440, 900, |i, f| {
                if profile_live
                    && timing.is_none()
                    && let Screen::Flight(flight) = &mut game.screen
                {
                    timing = Some((std::time::Instant::now(), flight.run.sim.time));
                    flight.start_live();
                }
                let mut input = i.clone();
                if mode == "jets" {
                    input.keys[b'L' as usize] = 1;
                }
                if let Some((x, y)) = cursor {
                    input.mx = x;
                    input.my = y;
                    input.right_pressed = right_click;
                }
                if let Some((x, y, age)) = preview_hover {
                    input.mx = x;
                    input.my = y;
                    f.thumbnails.capture_hover_age(age);
                }
                game.render(&input, f)
            }) {
                return Err("Failed to render or write image");
            }
            if let Some((start, initial)) = timing
                && let Screen::Flight(flight) = &mut game.screen
            {
                let (steps, elapsed) = flight.profile_ticks();
                eprintln!(
                    "Live clock   {:.3} s wall   {steps} physics ticks   {:.3} s mission   {:.3} ms total step time",
                    start.elapsed().as_secs_f64(),
                    flight.run.sim.time - initial,
                    elapsed.as_secs_f64() * 1e3
                );
            }
        }
        _ => {
            eprintln!(
                "Usage: astral-explorers [--mission | --replay-frame FRAME.kfr PATH | --capture PATH [terrain BODY [LAT EAST [LIGHT [ZOOM]]]|main-menu|multiplayer|scenarios [--sea|--meteors|--asteroids|--orbit|--rendezvous|--hypervelocity|--dock|--station|--saturn|--lunar-impact|--moon-landing]|saturn 500|250 [--tick N]|lunar-impact vertical|angled [--tick N]|settings|center|center-menu|center-fleet|tracking|bay|hangar [--craft DESIGN.craft [--configure INDEX|--place LABEL COPIES X Y|--welds|--struts]|--category NAME|--examples|--find TEXT|--hover-preview X Y SECONDS|--orbits|--debug|--welds|--struts|--loads|--wind|--wind-frame|--wind-mach|--wind-roll|--airfoil|--optimize|--optimize-aircraft|--wind-compare|--tank|--booster|--jets]|recording FILE [--tick N] [--map] [--save-flight DIR]|saved-flight DIR|timeline FILE TICK TRACE.csv [--map]|pad [--craft DESIGN.craft]|runway [--craft DESIGN.craft]|boarding|eva|flight [--craft DESIGN.craft]|entry [--craft DESIGN.craft]|chute [--craft DESIGN.craft]|bailout [--craft DESIGN.craft]|transonic [--craft DESIGN.craft]|range [--air] [--charge|--turret]|arm|meteors|asteroids|crash|crumple|broadside|tear|nose|scrape|splash|orbit BODY [--craft DESIGN.craft]|jets|slide|program FILE|rendezvous [--impact|--hypervelocity|--formation|--dock|--station]|map [--rendezvous [--impact|--hypervelocity|--formation|--dock|--station]]] [SECONDS] [MAP_AZIMUTH TILT ZOOM [X Y [--right-click]] | --camera MODE ZOOM] [--right-click X Y] [--menu | --graphics | --debug] [--paused] [--hide-flashes] [--data] [--loads] [--aero] [--node MET PROGRADE NORMAL RADIAL]... [--focus-node | --focus-body BODY|system]]"
            );
            std::process::exit(2)
        }
    }
    Ok(())
}
