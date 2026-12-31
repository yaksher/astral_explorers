//! Slalom-only overlays. The current marker and the split list are from the
//! very same published step as the rover, even when the renderer skips frames.
use super::{LIT, SHADE};
use crate::{
    draw::*,
    drive::{
        Display, Pedal,
        slalom::{self, GATES, HOLD, Phase, Run, STOP},
    },
};
use astral_explorers::flight::{Vec3, road::TICK};

const CYAN: Color = 0x73edffff;

pub(in crate::mission::drive) fn pedals(g: &Canvas) -> [Rect; 6] {
    std::array::from_fn(|i| {
        rect(
            g.w - 360. + (i % 3) as f32 * 114.,
            g.h - 116. + (i / 3) as f32 * 47.,
            108.,
            41.,
        )
    })
}

pub(super) fn controls(g: &mut Canvas, view: &Display) {
    panel(g, rect(g.w - 370., g.h - 150., 356., 136.));
    g.txt(
        g.w - 357.,
        g.h - 141.,
        13.,
        MUTED,
        BOLD,
        "HOLD TO DRIVE    /    TAP CRAWL TO TOGGLE",
    );
    let p = view.control.pedal;
    let s = view.control.steering;
    for (button, (label, active)) in pedals(g).into_iter().zip([
        ("A   Left", s > 0),
        ("W   Drive", p == Pedal::Forward),
        ("D   Right", s < 0),
        ("S   Reverse", p == Pedal::Reverse),
        ("C   Crawl", p == Pedal::Crawl),
        ("Space   Brake", p == Pedal::Brake),
    ]) {
        key(g, button, label, active);
    }
}

pub(super) fn instructions(g: &mut Canvas, v: &Display, run: Run) -> bool {
    let x = g.w * 0.5;
    let top = if v.links[0] { 12. } else { 68. };
    let retry = key(g, rect(g.w - 136., 62., 120., 42.), "Restart   R", false) || g.hit(b'R');
    let practice = run.phase == Phase::Practice;
    panel(g, rect(x - 204., top, 408., 78.));
    let banner = |g: &mut Canvas, color, title: &str, detail: &str| {
        g.center(x, top + 10., 21., color, BOLD, title);
        g.center(x, top + 44., 16., WHITE, NORMAL, detail);
    };
    match run.phase {
        Phase::Practice => banner(g, GOLD, "UNTIMED PRACTICE", "Restart to take a timed run"),
        Phase::Finished => banner(g, LIT, "CLEAN FINISH", "Four gates and a controlled stop"),
        Phase::WrongWay => banner(
            g,
            RED,
            "WRONG WAY",
            "Restart and drive nose first through the gates",
        ),
        Phase::Invalid => banner(
            g,
            RED,
            "RUN INVALID",
            "Restart and keep the rover upright and intact",
        ),
        Phase::Missed => banner(
            g,
            RED,
            &format!("MISSED GATE {}", run.next + 1),
            "Restart and fit the rover between the posts",
        ),
        Phase::Ready | Phase::Driving => {
            let frame = v.data.frame;
            let delta = *GATES.get(run.next).unwrap_or(&STOP) - frame.center;
            let flat = Vec3::new(delta.x, 0., delta.z);
            let turn = flat
                .dot(frame.ahead.cross(Vec3::Y))
                .atan2(flat.dot(frame.ahead));
            // Once lined up, a small lateral offset appears as a sharp turn
            // near the plane. Keep signalling ahead if the projected line fits.
            let aligned = frame.ahead.x > 0.7
                && (delta.z - delta.x * frame.ahead.z / frame.ahead.x).abs() < 0.45;
            let steer = if aligned || turn.abs() < 0.04 {
                "AHEAD"
            } else if turn > 0. {
                "RIGHT"
            } else {
                "LEFT"
            };
            if run.next < GATES.len() {
                g.center(
                    x,
                    top + 10.,
                    21.,
                    CYAN,
                    BOLD,
                    format_args!(
                        "GATE {} / {}     {}   {:.1} m",
                        run.next + 1,
                        GATES.len(),
                        steer,
                        flat.len()
                    ),
                );
                let message = if frame.ahead.x <= 0. {
                    "Turn around to follow the arrows"
                } else if run.phase == Phase::Ready {
                    "Pass the cyan gates, then brake in the box"
                } else {
                    "Keep the rover between the cyan posts"
                };
                g.center(x, top + 44., 16., WHITE, NORMAL, message);
            } else if slalom::parked(frame) {
                g.center(x, top + 10., 21., CYAN, BOLD, "HOLD BRAKE FOR 1 SECOND");
                well(g, rect(x - 161., top + 49., 322., 13.));
                g.fill(
                    rect(
                        x - 160.,
                        top + 50.,
                        320. * run.held as f32 / HOLD as f32,
                        11.,
                    ),
                    LIT,
                );
            } else {
                g.center(
                    x,
                    top + 10.,
                    21.,
                    CYAN,
                    BOLD,
                    format_args!(
                        "STOP BOX     {}   {:.1} m",
                        if delta.x < 0. { "BEHIND" } else { steer },
                        flat.len()
                    ),
                );
                g.center(
                    x,
                    top + 44.,
                    16.,
                    WHITE,
                    NORMAL,
                    "Brake inside the outline and hold for 1 second",
                );
            }
        }
    }

    panel(g, rect(14., 12., 260., if practice { 52. } else { 188. }));
    lamp(
        g,
        34.,
        38.,
        if run.phase == Phase::Finished {
            LIT
        } else {
            GOLD
        },
    );
    g.txt(49., 27., 17., WHITE, BOLD, "SLALOM");
    if !practice {
        g.right(
            258.,
            25.,
            20.,
            WHITE,
            MONO,
            format_args!("{:.2} s", run.ticks as f64 * TICK),
        );
        well(g, rect(24., 63., 240., 126.));
        for (i, ticks) in run.splits.iter().enumerate() {
            let y = 72. + 29. * i as f32;
            let (state, color) = if i < run.next {
                ("", LIT)
            } else if i == run.next && run.phase == Phase::Missed {
                ("MISSED", RED)
            } else if i == run.next && matches!(run.phase, Phase::Ready | Phase::Driving) {
                ("NEXT", CYAN)
            } else {
                ("--", SHADE)
            };
            g.txt(
                38.,
                y,
                16.,
                if i == run.next { color } else { MUTED },
                BOLD,
                format_args!("Gate {}", i + 1),
            );
            if i < run.next {
                g.right(
                    249.,
                    y,
                    16.,
                    color,
                    MONO,
                    format_args!("{:.2} s", *ticks as f64 * TICK),
                );
            } else {
                g.right(249., y, 16., color, MONO, state);
            }
        }
    }
    retry
}
