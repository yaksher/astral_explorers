//! The helmet camera and the 3D rig read the same expression and gaze.
use super::*;
use flight::{
    Flight,
    astronaut::{BOARD_SPEED, Expression, Face, Motion, PILOT, REACH},
};

fn portrait(g: &mut Canvas, cx: f32, cy: f32, face: Face) {
    use Expression::*;
    let dx = face.gaze[0] as f32;
    let dy = face.gaze[1] as f32;
    let x = cx + dx * 2.;
    let y = cy + 2. - dy * 2. + if face.expression == Strain { 2. } else { 0. };
    let dark = 0x33183fff;
    for side in [-1., 1.] {
        g.rounded(
            rect(cx + side * 38. - 6., cy - 23., 12., 58.),
            4.,
            0x324656ff,
        );
        g.ellipse(cx + side * 16., cy + 29., 18., 8., 0xeae6deff);
        g.line(
            (cx + side * 22., cy + 23.),
            (cx + side * 16., cy + 35.),
            5.,
            0x986037ff,
        );
        g.ellipse(x + side * 33., y + 1., 6., 12., 0x687787ff);
        g.ellipse(x + side * 35., y + 1., 4., 9., 0xffae50ff);
    }
    g.ellipse(x, y - 1., 34., 32., 0xbccddaff);
    g.ellipse(x, y - 2., 33., 30., WHITE);
    g.ellipse(x, y + 1., 32., 29., 0xe99341ff);
    g.ellipse(x, y + 2., 31., 28., 0x252337ff);
    for side in [-1., 1.] {
        let spread = if matches!(face.expression, Strain | Alarm) {
            24.
        } else {
            19.
        };
        let tip = (x + side * spread - dx * 2., y - 36. + (spread - 19.) * 0.53);
        let bend = (x + side * 15., y - 30.);
        g.line((x + side * 13., y - 24.), bend, 3.1, 0x9757caff);
        g.line(bend, tip, 2.7, 0xc382eeff);
        g.circle(tip.0, tip.1, 3., 0xd890f5ff);
        g.circle(tip.0 - 0.8, tip.1 - 0.8, 1., WHITE);
    }
    let x = x + dx * 1.5;
    g.ellipse(x, y + 2., 28., 25., 0x7647a2ff);
    g.ellipse(x, y + 0.2, 27.2, 23.8, 0xbb7be8ff);
    g.ellipse(x, y + 10., 22., 12., 0xc387ebff);
    for side in [-1., 1.] {
        g.ellipse(x + 17. * side, y + 10., 4., 1.8, 0xf599ccff);
        g.circle(x + 18. * side, y + 9.5, 0.9, 0xffdecaff);
        g.circle(x + 2.6 * side, y + 7.7, 0.85, 0x733688ff);
        g.ellipse(x + side * 12., y - 16., 2.5, 1.5, 0x9957c0ff);
        g.circle(x + side * 16., y - 13., 1.4, 0x9957c0ff);
    }
    for side in [-1_f32, 0., 1.] {
        let ex = x + side * 14.2;
        let ey = y - if side == 0. { 8.4 } else { -1. };
        if face.blink {
            g.arc((ex, ey - 6.), 8., 0.91, PI - 0.91, 2., dark);
            continue;
        }
        let height = match face.expression {
            Strain => 4.,
            Focus => 6.,
            Alarm => 8.5,
            _ => 7.,
        };
        g.ellipse(ex, ey, 8., height + 1.4, 0x9150adff);
        g.ellipse(ex, ey, 7.35, height + 0.7, dark);
        g.ellipse(ex, ey + 0.5, 6.35, height - 0.7, 0xffbf49ff);
        g.ellipse(ex, ey + height * 0.29, 5.55, height * 0.62, 0xffdf7dff);
        let (ix, iy) = (ex + dx * 1.25, ey - dy * 1.25);
        g.ellipse(ix, iy, 4.65, height * 0.7, 0x24132eff);
        g.ellipse(ix + 0.7, iy + height * 0.4, 2.2, 1.15, 0x815184ff);
        g.circle(ix - 1.6, iy - height * 0.32, 1.55, WHITE);
        g.circle(ix + 2.2, iy + 0.9, 0.68, WHITE);
        if matches!(face.expression, Strain | Focus) {
            g.line(
                (ex - 5., ey - height + side * 2.),
                (ex + 5., ey - height - side * 2.),
                2.,
                dark,
            );
        }
    }
    match face.expression {
        Calm => {
            g.arc((x, y - 2.), 17., 1.0, PI - 1.0, 1.7, dark);
            for side in [-1., 1.] {
                g.circle(x + side * 9., y + 12.3, 1.2, dark);
            }
        }
        Focus | Blackout => g.line((x - 5., y + 13.), (x + 5., y + 13.), 2., dark),
        Joy | Strain => {
            let h = if face.expression == Joy { 4.7 } else { 2.7 };
            g.ellipse(x, y + 14., 9., h, dark);
            g.rounded(rect(x - 6.5, y + 14. - h * 0.65, 13., h * 0.67), 1.7, WHITE);
            if face.expression == Joy {
                g.ellipse(x, y + 16.8, 4.2, 1.15, 0xf487a7ff);
            }
        }
        Alarm => g.ellipse(x, y + 14., 4., 5., dark),
    }
    g.arc((x, y + 2.), 26., 3.81, 4.19, 2.5, 0xeeffff85);
}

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
    well(g, rect(x + 9., top + 8., 95., 84.));
    portrait(g, x + 56., top + 49., f.pilot_face());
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

pub(super) fn outside(g: &mut Canvas, f: &Flight, paused: bool) {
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
    well(g, rect(7., 6., 94., 83.));
    portrait(g, 54., 46., f.pilot_face());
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
    let free = eva.motion == Motion::Jetpack;
    let (side, out) = if free {
        (hatch.right, hatch.out)
    } else {
        hatch.surface_axes(f.up())
    };
    let course = [
        (delta.dot(side), "D", "A"),
        (delta.dot(out), "S", "W"),
        (if free { delta.dot(hatch.up) } else { 0. }, "Shift", "Ctrl"),
    ];
    let (axis, positive, negative) = course
        .into_iter()
        .max_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
        .unwrap();
    let steer = if axis > 0. { positive } else { negative };
    let ready = f.can_board();
    let (key, action) = if paused {
        ("P", "Resume")
    } else if ready {
        ("B", "Board capsule")
    } else {
        match eva.motion {
            Motion::AccessArm => ("W", "Walk to the hatch"),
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
