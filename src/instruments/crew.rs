//! Crew portrait and controls.
use super::*;
use crate::spatial::SuitAxes;
use flight::{
    Flight,
    astronaut::{BOARD_SPEED, Motion, PILOT, REACH},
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
        } else if f.under_thrust() {
            ("EVA  /  Thrust", AMBER)
        } else if f.in_atmosphere() && f.status == Status::Flying {
            ("EVA  /  In air", SILVER)
        } else {
            ("EVA unavailable", SILVER)
        };
        well(g, eva);
        g.center(eva.cx(), eva.cy() - 7.5, 12., MUTED, BOLD, "EVA");
        g.center(x + 174., top + 82., 11., color, MONO, hint);
    }
}

pub(super) fn outside(g: &mut Canvas, f: &Flight, paused: bool, axes: Option<SuitAxes>) {
    let eva = f.eva().unwrap();
    let Some(hatch) = f.hatch() else {
        g.center(
            g.w / 2.,
            g.h - 100.,
            17.,
            RED,
            BOLD,
            "Hatch lost    /    Esc for recovery",
        );
        return;
    };
    let distance = (eva.feet - hatch.sill).len();
    let speed = (eva.velocity - hatch.velocity).len();
    let mode = match eva.motion {
        Motion::AccessArm => "ACCESS ARM",
        Motion::Walking => "ON FOOT",
        Motion::Climbing => "CLIMBING",
        Motion::Jetpack => "JETPACK",
        Motion::Gripping => "HANDRAIL",
    };
    panel(g, rect(-6., -8., 277., 105.));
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
    g.txt(
        113.,
        64.,
        12.,
        MINT,
        MONO,
        format_args!("{speed:.1} m/s rel."),
    );
    let r = rect(g.w * 0.5 - 275., g.h - 114., 550., 93.);
    g.rounded(r, 9., 0x10171ef6);
    g.rounded(r.inset(2.), 8., 0x222f3bff);
    g.rounded(rect(r.x + 9., r.y + 9., r.w - 18., 40.), 5., NIGHT);
    let delta = hatch.sill - eva.feet;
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
    let ready = f.can_board();
    let (key, action) = if paused {
        ("P", "Resume")
    } else if ready {
        ("B", "Board capsule")
    } else {
        match eva.motion {
            Motion::AccessArm => (steer, "Walk to the hatch"),
            Motion::Walking if delta.cross(f.up()).len() <= REACH => {
                ("Shift", "Climb to the hatch")
            }
            Motion::Walking => (steer, "Walk toward the ladder"),
            Motion::Climbing => ("Shift / Ctrl", "Climb up / down"),
            Motion::Jetpack if speed > BOARD_SPEED => ("Space", "Match hatch velocity"),
            Motion::Jetpack => (steer, "Fly toward the hatch"),
            Motion::Gripping => ("G", "Release grip"),
        }
    };
    g.txt(
        r.x + 22.,
        r.y + 20.,
        16.,
        if ready && !paused { MINT } else { WHITE },
        BOLD,
        format_args!("{key}   {action}"),
    );
    g.right(
        r.right() - 22.,
        r.y + 21.,
        14.,
        AMBER,
        MONO,
        format_args!("Hatch  {distance:.1} m"),
    );
    let keys = match eva.motion {
        Motion::Jetpack => {
            "WASD   Move     Shift / Ctrl   Up / down     Space   Brake     G   Grip"
        }
        Motion::Gripping => "G   Release grip     /     Drag to look around",
        Motion::AccessArm => {
            "WASD   Walk     /     Ctrl   Climb down at hatch     /     Drag   Look"
        }
        _ => "WASD   Walk     /     Shift / Ctrl   Climb     /     Drag   Look",
    };
    g.center(r.cx(), r.y + 61., 13., SILVER, NORMAL, keys);
}
