//! Crew portrait and controls.
use super::*;
use flight::{
    Flight,
    astronaut::{BOARD_SPEED, Motion, PILOT, Pace, REACH},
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
    g.txt(x + 129., top + 11., 10., SILVER, BOLD, "PILOT");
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

pub(super) fn outside(g: &mut Canvas, mission: &mut Mission) {
    let f = &mission.run.sim;
    let paused = mission.paused();
    let axes = mission.suit_axes;
    if f.eva_lost() {
        let cause = if f.suit().is_some_and(|s| s.overheated(0)) {
            "Suit burned up"
        } else {
            "Fatal impact"
        };
        let r = rect(g.w * 0.5 - 214., g.h - 116., 428., 78.);
        panel(g, r);
        g.center(
            r.cx(),
            r.y + 14.,
            17.,
            RED,
            BOLD,
            format_args!("Pilot lost    /    {cause}"),
        );
        g.center(r.cx(), r.y + 45., 13., SILVER, NORMAL, "Esc    Flight menu");
        return;
    }
    let eva = f.eva().unwrap();
    let hatch = f.hatch().filter(|_| f.status != Status::Crashed);
    let speed = hatch.map_or(0., |h| (eva.velocity - h.velocity).len());
    let airborne = matches!(eva.motion, Motion::Jetpack | Motion::Falling);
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
        Motion::Jetpack | Motion::Falling if f.personal_chute().is_some_and(|p| p.opening > 0.) => {
            "PARACHUTE"
        }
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
    if let Some(suit) = f.suit().filter(|s| airborne && s.in_atmosphere()) {
        g.txt(
            113.,
            59.,
            12.,
            MINT,
            MONO,
            format_args!("{:.0} m AGL", suit.altitude()),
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
    let r = rect(g.w * 0.5 - 275., g.h - 114., 550., 93.);
    g.rounded(r, 9., 0x10171ef6);
    g.rounded(r.inset(2.), 8., 0x222f3bff);
    g.rounded(rect(r.x + 9., r.y + 9., r.w - 18., 40.), 5., NIGHT);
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
        ("B", "Board capsule")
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
            Motion::Jetpack | Motion::Falling
                if f.personal_chute().is_some_and(|p| p.opening > 0.) =>
            {
                ("", "Under canopy")
            }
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
    }
}
