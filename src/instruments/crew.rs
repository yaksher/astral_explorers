//! Crew portrait and controls.
use super::*;
use flight::{
    Flight,
    astronaut::{
        BOARD_SPEED, FieldSurvey, Motion, PILOT, Pace, REACH, Reading, SITE_SPACING, SiteCheck,
    },
};

// Keep the controls in place when telemetry or warnings expand above them.
pub(super) fn pilot_top(height: f32, f: &Flight) -> f32 {
    let bottom = height - 48.;
    if f.pilot_slot().is_some() && f.eva().is_none() {
        bottom - 102.
    } else {
        bottom
    }
}

pub(super) fn pilot(g: &mut Canvas, mission: &mut Mission, top: f32) {
    let f = &mission.run.sim;
    let x = g.w - 244.;
    panel(g, rect(x, top, 252., 100.));
    let portrait = rect(x + 9., top + 8., 95., 84.);
    well(g, portrait);
    crate::spatial::pilot_portrait(g, portrait.inset(2.5), f);
    lamp(
        g,
        x + 119.,
        top + 18.,
        if f.blacked_out() { RED } else { LAMP },
    );
    let filed = match f.field_survey() {
        Some(FieldSurvey::Filed([a, b])) => Some((a.body.name(), a.separation(*b))),
        _ => None,
    };
    if filed.is_some() {
        g.txt(x + 129., top + 11., 10., MINT, BOLD, "FILED");
    } else {
        g.txt(x + 129., top + 11., 10., SILVER, BOLD, "PILOT");
    }
    g.right(
        g.w - 11.,
        top + 10.,
        11.,
        MINT,
        MONO,
        format_args!("{:.1} g", f.load_g),
    );
    g.txt(x + 114., top + 30., 14., WHITE, BOLD, PILOT);
    let lan = mission.network.is_some();
    let cabin = rect(x + 114., top + 51., if lan { 120. } else { 66. }, 30.);
    if key(
        g,
        cabin,
        "CABIN",
        mission.camera.mode == crate::spatial::Follow::Cabin,
    ) {
        mission.camera.toggle_cabin();
    }
    if !lan {
        let eva = rect(x + 185., cabin.y, 49., cabin.h);
        let (hint, color) = if mission.paused() {
            ("EVA paused", SILVER)
        } else if f.eva_available() {
            if let Some((body, distance)) = filed {
                g.center(
                    x + 174.,
                    top + 82.,
                    11.,
                    MINT,
                    MONO,
                    format_args!("{body}  {distance:.1} m"),
                );
            }
            if key(g, eva, "EVA", false) {
                mission.command(Command::Eva);
            }
            return;
        } else if f.blacked_out() {
            ("Blackout", RED)
        } else {
            ("EVA unavailable", SILVER)
        };
        well(g, eva);
        g.center(eva.cx(), eva.cy() - 7.5, 12., MUTED, BOLD, "EVA");
        g.center(x + 174., top + 82., 11., color, MONO, hint);
    }
}

pub(super) fn chute_key() -> Rect {
    rect(8., 100., 132., 32.)
}

fn recovery(g: &mut Canvas, f: &Flight, enabled: bool) -> bool {
    let (Some(suit), Some(pack)) = (f.suit(), f.personal_chute()) else {
        return false;
    };
    let r = chute_key();
    g.right(
        258.,
        r.y,
        12.,
        if f.blacked_out() {
            RED
        } else if suit.load_g > flight::SAFE_G {
            AMBER
        } else {
            MINT
        },
        MONO,
        format_args!("{:.1} g", suit.load_g),
    );
    g.right(
        258.,
        r.y + 17.,
        12.,
        if suit.heat_damage() > 0. { RED } else { SILVER },
        MONO,
        format_args!("Suit  {:.0} K", suit.hottest_kelvin()),
    );
    if enabled && !pack.armed && !pack.spent {
        return key(g, r, "F    ARM CHUTE", false);
    }
    let (state, color) = if pack.spent {
        ("CHUTE SPENT", AMBER)
    } else if pack.opening >= 1. {
        ("CHUTE OPEN", MINT)
    } else if pack.opening > 0. {
        ("CHUTE OPENING", MINT)
    } else if pack.armed {
        ("CHUTE ARMED", AMBER)
    } else {
        ("CHUTE PACKED", MUTED)
    };
    well(g, r);
    g.center(r.cx(), r.cy() - 7.5, 12., color, BOLD, state);
    false
}

// Prompt a little earlier on a fast approach. Use terrain clearance so
// landing on a plateau gets the same cue as a sea-level approach.
fn flare_due(clearance: f64, vertical_speed: f64) -> bool {
    vertical_speed < 0. && clearance <= 5_f64.max(-0.85 * vertical_speed)
}

fn canopy_controls(g: &mut Canvas, r: Rect, f: &Flight, clearance: f64, paused: bool) {
    let suit = f.suit().unwrap();
    let controls = f.eva().unwrap().canopy;
    let (action, color) = if paused {
        ("P    Resume", WHITE)
    } else if controls.flare > 0.05 {
        ("Flaring", MINT)
    } else if controls.pitch < -0.1 {
        ("Braking    Release S to reset flare", AMBER)
    } else if !controls.flare_ready() {
        ("Recovering glide", SILVER)
    } else if flare_due(clearance, suit.vertical_speed()) {
        ("Press S    Flare now", AMBER)
    } else if controls.pitch > 0.1 {
        ("Driving forward", WHITE)
    } else if controls.turn < -0.1 {
        ("Turning left", WHITE)
    } else if controls.turn > 0.1 {
        ("Turning right", WHITE)
    } else {
        ("Gliding", WHITE)
    };
    g.txt(r.x + 22., r.y + 20., 16., color, BOLD, action);
    g.right(
        r.right() - 22.,
        r.y + 21.,
        14.,
        MINT,
        MONO,
        format_args!("Ground speed  {:.1} m/s", suit.horizontal_speed()),
    );
    g.center(
        r.cx(),
        r.y + 61.,
        13.,
        SILVER,
        NORMAL,
        "A / D  Turn        W  Drive        S  Brake / flare near ground",
    );
}

pub(super) fn outside(g: &mut Canvas, mission: &mut Mission) {
    let f = &mission.run.sim;
    let paused = mission.paused();
    let axes = mission.suit_axes;
    let eva = f.eva().unwrap();
    let hatch = f.hatch().filter(|_| f.status != Status::Crashed);
    let speed = hatch.map_or(0., |h| (eva.velocity - h.velocity).len());
    let airborne = matches!(eva.motion, Motion::Jetpack | Motion::Falling);
    let canopy = f.under_canopy();
    let blackout = f.blacked_out();
    let mode = match eva.motion {
        Motion::Walking | Motion::AccessArm if eva.moving => match eva.pace {
            Pace::Walk => "WALK",
            Pace::Trot => "TROT",
            Pace::Gallop => "GALLOP",
        },
        Motion::AccessArm => "ACCESS ARM",
        Motion::Walking => "ON FOOT",
        Motion::Climbing => "LADDER",
        Motion::Jetpack | Motion::Falling if canopy => "PARACHUTE",
        Motion::Jetpack => "JETPACK",
        Motion::Gripping if eva.on_rail() => "HANDRAIL",
        Motion::Gripping => "CLIMBING",
        Motion::Falling => "AIRBORNE",
    };
    panel(g, rect(-6., -8., 277., if airborne { 151. } else { 105. }));
    let portrait = rect(7., 6., 94., 83.);
    well(g, portrait);
    crate::spatial::pilot_portrait(g, portrait.inset(2.5), f);
    g.txt(
        113.,
        13.,
        11.,
        AMBER,
        BOLD,
        format_args!("EVA    /    {mode}"),
    );
    g.txt(113., 34., 17., WHITE, BOLD, PILOT);
    let descent = f
        .suit()
        .filter(|s| airborne && (canopy || s.in_atmosphere()));
    let clearance = descent.map_or(0., Flight::altitude);
    if let Some(suit) = descent {
        g.txt(
            113.,
            59.,
            12.,
            MINT,
            MONO,
            format_args!("{clearance:.0} m AGL"),
        );
        g.txt(
            113.,
            75.,
            12.,
            WHITE,
            MONO,
            format_args!("{:+.1} m/s vertical", suit.vertical_speed()),
        );
    } else if hatch.is_some() {
        g.txt(
            113.,
            64.,
            12.,
            MINT,
            MONO,
            format_args!("{speed:.1} m/s rel."),
        );
    } else {
        g.txt(113., 64., 12., AMBER, MONO, "Hatch lost");
    }
    let enabled = !paused && !blackout && !mission.replaying && mission.view == View::Pilot;
    let arm = airborne && recovery(g, f, enabled);
    let survey_command = if mission.view == View::Pilot
        && !mission.hud.help
        && !blackout
        && !f.eva_lost()
        && mission.network.is_none()
        && survey_visible(f)
    {
        survey(g, f, enabled, paused)
    } else {
        None
    };
    let r = rect(g.w * 0.5 - 275., g.h - 114., 550., 93.);
    g.rounded(r, 9., 0x10171ef6);
    g.rounded(r.inset(2.), 8., 0x222f3bff);
    g.rounded(rect(r.x + 9., r.y + 9., r.w - 18., 40.), 5., NIGHT);
    if canopy && !blackout {
        canopy_controls(g, r, f, clearance, paused);
        return;
    }
    let delta = hatch.map_or(flight::Vec3::ZERO, |h| h.sill - eva.feet);
    let steer = axes.map_or("", |axes| {
        let course = axes.course(delta);
        let (axis, positive, negative) = [
            (course.y, "Shift", "Ctrl"),
            (course.x, "D", "A"),
            (course.z, "W", "S"),
        ]
        .into_iter()
        .max_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
        .unwrap();
        if axis >= 0. { positive } else { negative }
    });
    let ready = eva.motion != Motion::Falling && f.can_board();
    let grip = !paused && !blackout && eva.motion != Motion::Gripping && f.can_grip();
    let (key, action) = if paused {
        ("P", "Resume")
    } else if blackout {
        ("", "Blackout    /    Controls locked")
    } else if ready {
        if matches!(f.field_survey(), Some(FieldSurvey::Ready(_))) {
            ("B", "Board and file survey")
        } else {
            ("B", "Board")
        }
    } else {
        match eva.motion {
            Motion::AccessArm => (steer, "Walk to the hatch"),
            Motion::Walking if f.status == Status::Pad && delta.cross(f.up()).len() <= REACH => {
                ("Shift", "Climb to the hatch")
            }
            Motion::Walking if f.status == Status::Pad => (steer, "Return to the ladder"),
            Motion::Walking if grip => ("G", "Climb surface"),
            Motion::Walking if hatch.is_none() => ("WASD", "Explore on foot"),
            Motion::Walking => (steer, "Approach hull to climb"),
            Motion::Climbing => ("W / S", "Climb up / down"),
            Motion::Jetpack if hatch.is_none() => ("WASD", "Fly jetpack"),
            Motion::Jetpack if speed > BOARD_SPEED => ("Space", "Match hatch velocity"),
            Motion::Jetpack => (steer, "Fly toward the hatch"),
            Motion::Gripping => ("A / D", "Traverse sideways"),
            Motion::Falling if grip => ("G", "Catch surface"),
            Motion::Falling => ("Shift", "Boost upward"),
        }
    };
    g.txt(
        r.x + 22.,
        r.y + 20.,
        16.,
        if blackout {
            RED
        } else if ready && !paused {
            MINT
        } else {
            WHITE
        },
        BOLD,
        format_args!("{key}   {action}"),
    );
    if hatch.is_some() {
        g.right(
            r.right() - 22.,
            r.y + 21.,
            14.,
            AMBER,
            MONO,
            format_args!("Hatch  {:.1} m", delta.len()),
        );
    }
    if blackout {
        g.center(
            r.cx(),
            r.y + 61.,
            13.,
            SILVER,
            NORMAL,
            format_args!(
                "Strain  {:.0}%     Control returns at 25%",
                f.crew_strain() * 100.
            ),
        );
        return;
    }
    let keys = match eva.motion {
        Motion::Jetpack if hatch.is_none() => "WASD  Move      Shift / Ctrl  Up / down",
        Motion::Jetpack => "WASD  Move      Shift / Ctrl  Up / down      Space  Brake",
        Motion::Gripping if cfg!(target_os = "macos") => {
            "WASD  Climb     Shift  Fast     Option  Slow     G  Release     C  Center"
        }
        Motion::Gripping => {
            "WASD  Climb     Shift  Fast     Alt  Slow     G  Release     C  Center"
        }
        Motion::Climbing => "W / S  Climb     Shift / Ctrl  Up / down",
        Motion::Falling => "WASD  Steer     Shift / Ctrl  Up / down",
        Motion::AccessArm | Motion::Walking if cfg!(target_os = "macos") => {
            "WASD  Trot    Shift  Gallop    Option  Walk    Space  Jump"
        }
        Motion::AccessArm | Motion::Walking => {
            "WASD  Trot    Shift  Gallop    Alt  Walk    Space  Jump"
        }
    };
    let ladder = if eva.motion == Motion::AccessArm && ready {
        "     Ctrl  Descend"
    } else {
        ""
    };
    let grab = if grip && eva.motion != Motion::Falling {
        "     G  Grip"
    } else {
        ""
    };
    g.center(
        r.cx(),
        r.y + 61.,
        13.,
        SILVER,
        NORMAL,
        format_args!("{keys}{ladder}{grab}"),
    );
    if arm {
        mission.command(Command::SuitChute);
    } else if let Some(command) = survey_command {
        mission.command(command);
    }
}

#[test]
fn astronaut_flare_prompt_accounts_for_clearance_and_sink_rate() {
    assert!(flare_due(4.9, -4.));
    assert!(!flare_due(5.1, -4.));
    assert!(flare_due(8., -10.));
    assert!(!flare_due(9., -10.));
    assert!(!flare_due(1., 0.));
    assert!(!flare_due(1., 1.));
}

// Stay in the portrait column. The chute and canopy clock own this space
// in flight, so the survey returns when the astronaut reaches a support.
pub(super) fn survey_bounds() -> Rect {
    rect(-6., 100., 277., 163.)
}

pub(super) fn survey_visible(f: &Flight) -> bool {
    f.eva().is_some_and(|e| {
        e.motion == Motion::Walking
            || matches!(
                e.motion,
                Motion::Gripping | Motion::Climbing | Motion::AccessArm
            ) && matches!(f.field_survey(), Some(FieldSurvey::Ready(_)))
    })
}

fn location(g: &mut Canvas, y: f32, prefix: &str, site: Reading) {
    let (lat, lon) = site.coordinates();
    let north = if lat < -0.000005 { "S" } else { "N" };
    let east = if lon < -0.000005 { "W" } else { "E" };
    g.txt(
        16.,
        y,
        14.,
        WHITE,
        MONO,
        format_args!("{prefix}{:.5} {north}  {:.5} {east}", lat.abs(), lon.abs()),
    );
}

fn survey(g: &mut Canvas, f: &Flight, enabled: bool, paused: bool) -> Option<Command> {
    let r = survey_bounds();
    let y = r.y;
    let (check, here) = f.survey_site();
    let notebook = f.field_survey();
    let second = matches!(notebook, Some(FieldSurvey::First { .. }));
    let action = rect(10., y + 119., 249., 34.);
    panel(g, r);
    g.txt(14., y + 10., 13., AMBER, BOLD, "FIELD SURVEY");
    g.right(255., y + 10., 13., SILVER, BOLD, f.body.name());
    well(g, rect(10., y + 33., 249., 51.));
    if let Some(FieldSurvey::Ready([a, b])) = notebook {
        location(g, y + 39., "A  ", *a);
        location(g, y + 60., "B  ", *b);
        g.txt(
            14.,
            y + 92.,
            13.,
            MINT,
            BOLD,
            format_args!("Sites {:.1} m apart", a.separation(*b)),
        );
        g.right(
            255.,
            y + 92.,
            13.,
            SILVER,
            MONO,
            format_args!("{:+.1} m rise", b.elevation - a.elevation),
        );
    } else if let Some(site) = here {
        location(g, y + 39., "", site);
        g.txt(
            16.,
            y + 61.,
            13.,
            MINT,
            MONO,
            format_args!("Elev {:+.1} m", site.elevation),
        );
        g.right(
            251.,
            y + 61.,
            13.,
            SILVER,
            MONO,
            format_args!("Slope {:.1} deg", site.slope),
        );
        if let Some(FieldSurvey::First { site: a, walked }) = notebook {
            // Round down before the threshold so 14.99 never reads as ready.
            let apart = a.separation(site);
            let progress = apart.min(*walked) / SITE_SPACING;
            g.txt(14., y + 91., 13., WHITE, BOLD, "From A");
            g.right(
                255.,
                y + 91.,
                13.,
                MINT,
                MONO,
                format_args!("{:.1} / {SITE_SPACING:.0} m", (apart * 10.).floor() / 10.),
            );
            g.fill(rect(14., y + 110., 241., 3.), NIGHT);
            g.fill(rect(14., y + 110., 241. * progress as f32, 3.), MINT);
        } else {
            g.txt(
                14.,
                y + 92.,
                13.,
                SILVER,
                NORMAL,
                format_args!("Two sites at least {SITE_SPACING:.0} m apart"),
            );
        }
    } else {
        let reason = match check {
            SiteCheck::Paved => "Step off the pavement",
            SiteCheck::Water => "Leave the water",
            SiteCheck::NoHatch => "Assigned hatch lost",
            _ => "Step off the structure",
        };
        g.txt(16., y + 40., 14., WHITE, BOLD, reason);
        g.txt(
            16.,
            y + 61.,
            13.,
            SILVER,
            NORMAL,
            "Readings need dry, natural ground",
        );
        g.txt(
            14.,
            y + 92.,
            13.,
            MINT,
            BOLD,
            if second {
                "Site A logged"
            } else {
                "Two sites, one walk"
            },
        );
    }
    let hint = if paused {
        "P    Resume"
    } else if check == SiteCheck::NoHatch {
        "Cannot file a report"
    } else if check == SiteCheck::Return && f.can_board() {
        if enabled {
            return key(g, action, "B    BOARD AND FILE", true).then_some(Command::Board);
        }
        "Ready to file"
    } else if check == SiteCheck::Return {
        "Return to the hatch to file"
    } else if check == SiteCheck::Log && enabled {
        let title = if second {
            "L    LOG SITE B"
        } else {
            "L    LOG SITE A"
        };
        return key(g, action, title, true).then_some(Command::LogSite);
    } else if check == SiteCheck::Moving {
        "Stop to take a reading"
    } else if check == SiteCheck::Walk {
        if let (Some(FieldSurvey::First { site, walked }), Some(here)) = (notebook, here)
            && site.separation(here) >= SITE_SPACING
        {
            well(g, action);
            let left = ((SITE_SPACING - walked) * 10.).ceil() / 10.;
            g.center(
                action.cx(),
                action.cy() - 8.,
                13.,
                SILVER,
                BOLD,
                format_args!("Walk {left:.1} m more on dry ground"),
            );
            return None;
        }
        "Walk at least 15 m from site A"
    } else if !enabled {
        "Survey playback"
    } else {
        "Find dry ground"
    };
    well(g, action);
    g.center(action.cx(), action.cy() - 8., 13., SILVER, BOLD, hint);
    None
}

#[test]
fn survey_keys_and_pointer_follow_the_same_walk_at_both_scales() {
    use crate::{
        platform::{Frame, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::{
        craft::Craft,
        flight::Vec3,
        recording::{Session, Start},
    };
    let mut walk = Session::recorded(Craft::decode("KSP7 0 AaBaDa").unwrap(), Start::Pad).unwrap();
    let steps = |s: &mut Session, direction, count| {
        s.command(Command::SuitSticks(direction));
        for _ in 0..count {
            s.tick();
        }
        s.command(Command::SuitSticks(Vec3::ZERO));
        s.tick();
    };
    walk.command(Command::Eva);
    steps(&mut walk, Vec3::Y * -1., 220);
    steps(&mut walk, Vec3::X, 600);
    let a = walk.run().clone();
    walk.tick();
    walk.command(Command::LogSite);
    let mut idle = Mission::from_run(walk.run().clone());
    for zoom in [1.2, 2.4] {
        idle.camera.set_view("free", zoom).unwrap();
        idle.advance(0.25);
        idle.command(Command::LogSite);
        assert_eq!(idle.run.sim.field_survey(), walk.run().sim.field_survey());
    }
    steps(&mut walk, Vec3::X, 520);
    let b = walk.run().clone();
    walk.tick();
    walk.command(Command::LogSite);
    steps(&mut walk, Vec3::X * -1., 1120);
    steps(&mut walk, Vec3::Y, 220);
    let hatch = walk.run().clone();
    walk.tick();
    walk.command(Command::Board);
    assert!(matches!(
        walk.run().sim.field_survey(),
        Some(FieldSurvey::Filed(_))
    ));
    if let Some(path) = std::env::var_os("ASTRAL_SURVEY_TAPE") {
        std::fs::write(path, walk.recording().unwrap().encode().unwrap()).unwrap();
    }
    for scale in [UiScale::MIN, UiScale::MAX] {
        for (run, command, next, label) in [
            (&a, b'L', &b, "L    LOG SITE A"),
            (&b, b'L', &hatch, "L    LOG SITE B"),
            (&hatch, b'B', walk.run(), "B    BOARD AND FILE"),
        ] {
            let mut input = test_input();
            input.width = 1050.;
            input.height = 680.;
            let factor = Canvas::layout_scale(&input, scale);
            input.mx = factor * 135.;
            input.my = factor * 236.;
            let mut frame = Frame::default();
            let mut m = Mission::from_run(run.clone());
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            m.draw_instruments(&mut g);
            assert!(g.f.texts[..g.text_count].iter().any(|t| t.text == label));
            assert_eq!(run.sim.field_survey(), m.run.sim.field_survey());
            input.pressed = true;
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            assert!(m.flight_control_pressed(&g));
            m.draw_instruments(&mut g);
            let mut keyboard = Mission::from_run(run.clone());
            input.pressed = false;
            input.hits[command as usize] = 1;
            keyboard.keys(&Canvas::scaled(&mut frame, &input, scale));
            assert_eq!(m.run.sim.field_survey(), keyboard.run.sim.field_survey());
            assert_eq!(m.run.sim.eva(), keyboard.run.sim.eva());
            assert_eq!(
                std::mem::discriminant(m.run.sim.field_survey().unwrap()),
                std::mem::discriminant(next.sim.field_survey().unwrap())
            );
        }
        let mut mission = Mission::from_run(walk.run().clone());
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::scaled(&mut frame, &input, scale);
        mission.draw_instruments(&mut g);
        assert!(g.f.texts[..g.text_count].iter().any(|t| t.text == "FILED"));
    }
}
