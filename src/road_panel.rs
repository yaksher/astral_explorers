//! Instruments sample the accepted step. A wheel in the air reads
//! zero support even with its drive motor running.
use super::{Choice, Display, Lane, Pedal, Target, files::Notice, slalom::Phase};
use crate::draw::*;
#[path = "track_guidance.rs"]
mod guidance;
use astral_explorers::flight::road::{MountState, TICK};
pub(super) use guidance::pedals;

const LIT: Color = 0x7df8bdff;
const SHADE: Color = 0x576879ff;

pub(super) fn hud(g: &mut Canvas, v: &Display, lane: Lane) -> (bool, Option<Target>, bool) {
    let mut route = None;
    let mut d = &v.data;
    let interrupted = v.target.includes(0) && !v.links[0]
        || v.peer.is_some() && v.target.includes(1) && !v.links[1];
    if let Some(peer) = &v.peer {
        let x = (0.5 * g.w - 180.).max(298.);
        panel(g, rect(x, 12., 360., 80.));
        for (i, (target, title)) in [
            (Target::Amber, "1   Amber"),
            (Target::Blue, "2   Blue"),
            (Target::Both, "3   Both"),
        ]
        .into_iter()
        .enumerate()
        {
            let left = x + 9. + i as f32 * 116.;
            if key(g, rect(left, 20., 110., 36.), title, target == v.target) {
                route = Some(target);
            }
        }
        let gap = (v.data.frame.center - peer.frame.center).len();
        for (i, (color, label)) in [
            (GOLD, format_args!("{:.1} m/s", v.data.speed)),
            (0x69d6ffff, format_args!("{:.1} m/s", peer.speed)),
            (MUTED, format_args!("{gap:.1} m gap")),
        ]
        .into_iter()
        .enumerate()
        {
            let left = x + i as f32 * 116.;
            if i < 2 {
                lamp(g, left + 20., 71., if v.links[i] { LIT } else { SHADE });
            }
            g.center(
                left + if i < 2 { 70. } else { 64. },
                63.,
                14.,
                color,
                MONO,
                label,
            );
        }
        if v.target == Target::Blue {
            d = peer;
        }
    }
    if interrupted {
        let x = g.w * 0.5;
        let y = if v.peer.is_some() { 98. } else { 12. };
        panel(g, rect(x - 180., y, 360., 46.));
        g.txt(x - 165., y + 15., 13., GOLD, BOLD, "CONTROL LINK LOST");
        let text = if v.peer.is_some() {
            "3   Reconnect both"
        } else {
            "1   Reconnect"
        };
        if key(g, rect(x - 12., y + 7., 182., 32.), text, false) {
            route = Some(Target::Both);
        }
    }
    let retry = if let Some(run) = v.slalom {
        guidance::instructions(g, v, run)
    } else {
        let pod = rect(14., 12., 273., 66.);
        panel(g, pod);
        lamp(g, 34., 33., if v.suspended { GOLD } else { LIT });
        g.txt(49., 23., 14., WHITE, BOLD, "ROVER TRACK");
        g.txt(166., 23., 14., GOLD, BOLD, lane.title());
        let clock = d.time as u64;
        g.txt(
            29.,
            46.,
            14.,
            MUTED,
            MONO,
            format_args!("T+ {:02}:{:02}", clock / 60, clock % 60),
        );
        g.txt(
            166.,
            46.,
            14.,
            WHITE,
            MONO,
            format_args!("{:>7.1} m", d.distance),
        );

        false
    };
    let menu = rect(g.w - 136., 14., 120., 42.);
    let open = key(g, menu, "Menu   Esc", false);
    let y = g.h - 150.;
    panel(g, rect(14., y, 326., 136.));
    let (title, accent) = match (v.peer.is_some(), v.target) {
        (true, Target::Blue) => ("BLUE", 0x69d6ffff),
        (true, _) => ("AMBER", GOLD),
        _ => ("SUSPENSION", WHITE),
    };
    g.txt(29., y + 11., 13., accent, BOLD, title);
    g.txt(140., y + 11., 12., MUTED, MONO, "TRAVEL");
    g.txt(214., y + 11., 12., MUTED, MONO, "LOAD");
    g.txt(263., y + 11., 11., MUTED, MONO, "SLIP m/s");
    well(g, rect(24., y + 31., 306., 94.));
    for (i, wheel) in d.wheels.iter().enumerate() {
        let row = y + 38. + i as f32 * 21.;
        let color = if matches!(wheel.mount, MountState::Disabled | MountState::Detached) {
            RED
        } else if wheel.mount == MountState::Bent {
            GOLD
        } else if wheel.support < 1. {
            DIM
        } else if wheel.slip > 0.25 {
            GOLD
        } else {
            LIT
        };
        g.txt(33., row, 13., color, MONO, ["FL", "FR", "RL", "RR"][i]);
        if wheel.mount == MountState::Detached {
            g.txt(60., row, 13., RED, MONO, "DETACHED");
            g.txt(
                193.,
                row,
                13.,
                MUTED,
                MONO,
                format_args!("peak {:>4.1}x", wheel.peak),
            );
            continue;
        }
        if wheel.mount == MountState::Disabled {
            g.txt(60., row, 13., RED, MONO, "DRIVE OUT");
        } else if wheel.mount == MountState::Bent {
            g.txt(60., row, 13., GOLD, MONO, "BENT");
        } else {
            let x = 96.;
            g.fill(rect(x - 36., row + 4., 72., 7.), 0x344551ff);
            g.fill(rect(x, row + 1., 1., 13.), SHADE);
            let travel = (wheel.stroke as f32 * 360.).clamp(-36., 36.);
            g.fill(rect(x + travel.min(0.), row + 5., travel.abs(), 5.), color);
            g.fill(rect(x + travel - 1., row + 2., 3., 11.), WHITE);
        }
        g.txt(
            139.,
            row,
            13.,
            WHITE,
            MONO,
            format_args!("{:>+4.0}mm", wheel.stroke * 1000.),
        );
        g.txt(
            201.,
            row,
            13.,
            color,
            MONO,
            format_args!("{:>5.0}N", wheel.support.min(99999.)),
        );
        g.txt(
            273.,
            row,
            13.,
            color,
            MONO,
            format_args!("{:>5.2}", wheel.slip),
        );
    }

    let x = g.w * 0.5;
    let bottom = g.h - 14.;
    let box_r = rect(x - 149., bottom - 112., 298., 112.);
    panel(g, box_r);
    well(g, rect(x - 137., bottom - 101., 274., 70.));
    let linked = v.links[usize::from(v.target == Target::Blue)];
    let pedal = if !linked {
        "FREE"
    } else {
        match v.control.pedal {
            Pedal::Coast => "COAST",
            Pedal::Brake => "BRAKE",
            Pedal::Forward => "DRIVE",
            Pedal::Reverse => "REVERSE",
            Pedal::Crawl => "CRAWL",
        }
    };
    let powered = if !linked {
        GOLD
    } else {
        match v.control.pedal {
            Pedal::Brake => RED,
            Pedal::Coast => MUTED,
            Pedal::Crawl => GOLD,
            _ => LIT,
        }
    };
    g.center(x - 85., bottom - 85., 14., powered, BOLD, pedal);
    for side in [-1., 1.] {
        let c = if linked && v.control.steering as f32 == -side {
            LIT
        } else {
            SHADE
        };
        let xx = x - 85. + 20. * side;
        g.triangle(
            (xx + 10. * side, bottom - 54.),
            (xx, bottom - 60.),
            (xx, bottom - 48.),
            c,
        );
        g.line((xx, bottom - 54.), (xx - side * 9., bottom - 54.), 3., c);
    }
    g.center(
        x + 14.,
        bottom - 93.,
        37.,
        LIT,
        MONO,
        format_args!("{:.2}", if d.speed.abs() < 0.005 { 0. } else { d.speed }),
    );
    g.txt(x + 86., bottom - 74., 15., MUTED, BOLD, "m/s");
    g.center(
        x - 69.,
        bottom - 26.,
        13.,
        WHITE,
        MONO,
        format_args!("{:+.2} kW", d.power * 0.001),
    );
    g.center(
        x + 67.,
        bottom - 26.,
        13.,
        WHITE,
        MONO,
        format_args!("{:.2} kJ", d.motor_work * 0.001),
    );

    if v.slalom.is_some() {
        guidance::controls(g, v);
        return (open, route, retry);
    }
    let x = g.w - 270.;
    panel(g, rect(x, y + 8., 256., 128.));
    for (i, (keys, caption)) in [
        ("W / S", "Drive / reverse"),
        ("A / D", "Steer"),
        ("SPACE", "Brake"),
        ("C", "Crawl at 1 m/s"),
        ("F", "Recenter camera"),
    ]
    .iter()
    .enumerate()
    {
        let top = y + 19. + 21. * i as f32;
        g.txt(x + 17., top, 13., GOLD, MONO, keys);
        g.txt(x + 90., top, 14., WHITE, NORMAL, caption);
    }
    (open, route, retry)
}

pub(super) fn menu(g: &mut Canvas, view: &Display, lane: Lane, notice: Notice) -> Option<Choice> {
    let blocked = view.blocked;
    g.fill(rect(0., 0., g.w, g.h), 0x08111b8c);
    let x = g.w * 0.5;
    let y = g.h * 0.5 - 244.;
    let mut action = None;
    panel(g, rect(x - 183., y, 366., 488.));
    g.center(x, y + 8., 21., WHITE, BOLD, "Rover Track");
    if view.slalom.is_some_and(|run| run.phase == Phase::Practice) {
        g.center(x, y + 33., 13., GOLD, MONO, "Slalom   /   Untimed practice");
    } else {
        let seconds = view
            .slalom
            .map_or(view.data.time, |run| run.ticks as f64 * TICK);
        g.center(
            x,
            y + 33.,
            13.,
            MUTED,
            MONO,
            format_args!("{}   {seconds:.2} s", lane.title()),
        );
    }
    if blocked {
        g.center(
            x,
            y + 65.,
            14.,
            GOLD,
            BOLD,
            "Contact unresolved. Load or start a run.",
        );
    } else if key(g, rect(x - 150., y + 55., 300., 43.), "Resume", true) {
        action = Some(Choice::Continue);
    }
    if notice.busy() {
        let message = if notice == Notice::Saving {
            "Saving run..."
        } else {
            "Loading run..."
        };
        g.center(x, y + 119., 14., GOLD, BOLD, message);
    } else {
        let shortcut = |g: &Canvas, k| g.hit(k) && !g.hit(27);
        if !blocked
            && (key(
                g,
                rect(x - 150., y + 105., 146., 39.),
                "S   Save run",
                false,
            ) || shortcut(g, b'S'))
        {
            action = Some(Choice::Save);
        }
        let load = if blocked {
            rect(x - 150., y + 105., 300., 39.)
        } else {
            rect(x + 4., y + 105., 146., 39.)
        };
        if key(g, load, "L   Load run", false) || shortcut(g, b'L') {
            action = Some(Choice::Load);
        }
    }
    g.center(x, y + 160., 13., MUTED, BOLD, "START A NEW RUN");
    for (i, lane) in [Lane::Steps, Lane::Ramp, Lane::Slick, Lane::Paired]
        .into_iter()
        .enumerate()
    {
        let top = y + 184. + 45. * i as f32;
        if key(g, rect(x - 150., top, 300., 39.), lane.title(), false) {
            action = Some(Choice::Restart(lane));
        }
    }
    let start = if lane == Lane::Slalom {
        "G   Restart slalom"
    } else {
        "G   Slalom + precision stop"
    };
    if key(g, rect(x - 150., y + 364., 300., 39.), start, false) || g.hit(b'G') && !g.hit(27) {
        action = Some(Choice::Restart(Lane::Slalom));
    }
    if key(
        g,
        rect(x - 150., y + 410., 300., 43.),
        "Back to Scenarios",
        false,
    ) {
        action = Some(Choice::Scenarios);
    }
    let footer = y + 461.;
    match notice {
        Notice::Saved(n) => g.center(x, footer, 13., LIT, MONO, format_args!("Run saved  #{n}")),
        Notice::Loaded(_) if lane == Lane::Slalom => g.center(
            x,
            footer,
            13.,
            GOLD,
            BOLD,
            "Practice loaded. Press G for a new timed run.",
        ),
        Notice::Loaded(n) => g.center(x, footer, 13., LIT, MONO, format_args!("Run loaded  #{n}")),
        Notice::Error(message) => g.center(x, footer, 13., GOLD, BOLD, message),
        _ => g.center(
            x,
            footer,
            13.,
            MUTED,
            NORMAL,
            if lane == Lane::Slalom {
                "Saved slaloms load as untimed practice"
            } else {
                "One saved run across all courses"
            },
        ),
    }
    action
}
