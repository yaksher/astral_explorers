//! Direction markers for the flight deck. Distinguish each pair by shape as well as color.
use super::*;

use direction::{AXES, symbol};

pub(super) fn name(mode: Hold) -> &'static str {
    match mode {
        Hold::Stability => "STABILITY",
        Hold::Maneuver => "MANEUVER",
        Hold::Prograde => "PROGRADE",
        Hold::Retrograde => "RETROGRADE",
        Hold::Normal => "NORMAL",
        Hold::AntiNormal => "ANTI-NORMAL",
        Hold::RadialOut => "RADIAL OUT",
        Hold::RadialIn => "RADIAL IN",
        Hold::Upright => "LOCAL UP",
        Hold::Inertial => "INERTIAL",
        Hold::Target => "TARGET",
        Hold::AntiTarget => "ANTI-TARGET",
    }
}

pub(super) fn controls(
    g: &mut Canvas,
    x: f32,
    y: f32,
    f: &flight::Flight,
    has_burn: bool,
) -> Option<Command> {
    let live = f.status != Status::Crashed;
    let mut input = None;
    let left = x - 237.;
    let pair = f.target_sample().map(|_| {
        [
            (Hold::Target, target::VIOLET),
            (Hold::AntiTarget, target::VIOLET),
        ]
    });
    let extra = if pair.is_some() { 34.5 } else { 0. };
    g.rounded(
        rect(left, y - 133. - extra, 77., 241. + extra),
        6.,
        0x1d2429e8,
    );
    let button = |dy| rect(left + 5., y + dy, 67., 28.);
    if key(g, button(-128. - extra), "PILOT", f.autopilot) {
        input = Some(Command::Autopilot);
    }
    if key(g, button(-97. - extra), "SAS  T", live && f.sas()) {
        input = Some(Command::Sas);
    }
    let special = [(Hold::Stability, WHITE), (Hold::Maneuver, BLUE)];
    let axes = AXES.map(|(a, b, color)| [(a, color), (b, color)]);
    for (row, pair) in std::iter::once(special).chain(axes).chain(pair).enumerate() {
        for (col, (mode, color)) in pair.into_iter().enumerate() {
            let cx = left + 21.5 + col as f32 * 34.;
            let cy = y - 50. - extra + row as f32 * 34.5;
            let hot = (g.mx - cx).hypot(g.my - cy) <= 16.5;
            let available = mode != Hold::Maneuver || has_burn;
            let on = live && f.hold() == mode;
            let color = if available { color } else { 0x52616aff };
            g.circle(
                cx,
                cy,
                15.5,
                if on {
                    color
                } else if hot && available {
                    WHITE
                } else {
                    0x566065ff
                },
            );
            g.circle(
                cx,
                cy,
                if on { 13.5 } else { 14.5 },
                if on {
                    mix(0x142128ff, color, 0.24)
                } else if hot && available {
                    0x414c53ff
                } else {
                    0x141a1eff
                },
            );
            symbol(g, cx, cy, 10.5, mode, color, 1.8);
            if hot {
                let label = if available {
                    name(mode)
                } else {
                    "MANEUVER  /  NO BURN"
                };
                let w = if available { 112. } else { 165. };
                let tip = rect(left - w - 5., cy - 13., w, 26.);
                g.rounded(tip, 4., 0x10161df8);
                g.center(
                    tip.cx(),
                    tip.y + 6.,
                    12.,
                    if available { color } else { SILVER },
                    BOLD,
                    label,
                );
                if available && g.i.pressed {
                    input = Some(Command::Hold(mode));
                }
            }
        }
    }
    if key(g, button(75.), "UP", live && f.hold() == Hold::Upright) {
        input = Some(Command::Hold(Hold::Upright));
    }
    input
}

#[test]
fn sas_switch_above_the_dial_buttons_works_in_both_views() {
    use crate::platform::{Frame, Input, test_input};
    let mut mission = Mission::new(&Editor::default()).unwrap();
    let click = |m: &mut Mission, dx: f32, dy: f32| {
        let mut frame = Frame::default();
        let input = Input {
            mx: 670. + dx,
            my: 731. + dy,
            pressed: true,
            ..test_input()
        };
        let mut g = Canvas::new(&mut frame, &input);
        m.draw_instruments(&mut g);
        g.f.active_labels = g.text_count;
        frame
    };
    for view in [View::Pilot, View::Map] {
        mission.view = view;
        mission.run.sim.set_autopilot(true);
        let mut input = test_input();
        input.hits[b'H' as usize] = 1;
        mission.keys(&Canvas::new(&mut Frame::default(), &input));
        assert!(mission.run.sim.autopilot);
        click(&mut mission, -181.5, -50.);
        assert!(mission.run.sim.autopilot, "no burn direction on the pad");
        click(&mut mission, -215.5, -50.);
        assert_eq!(mission.run.sim.hold(), Hold::Stability);
        for (row, (a, b, _)) in AXES.into_iter().enumerate() {
            for (dx, mode) in [(-215.5, a), (-181.5, b)] {
                let dy = -15.5 + row as f32 * 34.5;
                let output = click(&mut mission, dx, dy);
                let labels = &output.texts[..output.active_labels];
                assert!(labels.iter().any(|l| l.text == name(mode)));
                assert!(labels.iter().any(|l| l.text == "SAS  T" && l.y < 731. + dy));
                assert_eq!(mission.run.sim.hold(), mode);
                assert!(!mission.run.sim.autopilot && mission.run.sim.sas());
            }
        }
        click(&mut mission, -198., -83.);
        assert_eq!(mission.run.sim.hold(), Hold::Inertial);
        assert!(!mission.run.sim.sas());
        click(&mut mission, -198., 89.);
        assert_eq!(mission.run.sim.hold(), Hold::Upright);
        click(&mut mission, -198., -114.);
        assert!(mission.run.sim.autopilot);
    }
}

#[test]
fn maneuver_follows_the_selected_burn_and_falls_back_when_removed() {
    use crate::platform::{Frame, Input, test_input};
    // Use throttleable side motors so orbit insertion starts a coast.
    let mut editor = Editor::default();
    editor.craft.set_config(9, Default::default()).unwrap();
    // A fast 90° slew before the node needs a dedicated wheel.
    editor
        .craft
        .insert(astral_explorers::craft::Part::Wheel, 1)
        .unwrap();
    let mut m = Mission::new(&editor).unwrap();
    m.run.sim.orbit_test();
    m.chart.add_node(flight::Maneuver {
        time: 60.,
        normal: 40.,
        ..Default::default()
    });
    let draw = |m: &mut Mission, mut input: Input| {
        input.dt = 0.;
        m.draw(
            &mut Canvas::new(&mut Frame::default(), &input),
            0.,
            &mut None,
            &mut Default::default(),
        );
    };
    let click = |mx, my| Input {
        mx,
        my,
        pressed: true,
        ..test_input()
    };
    let target = |m: &Mission| m.run.sim.hold_direction(Hold::Maneuver).unwrap();
    draw(&mut m, click(488.5, 681.));
    assert_eq!(m.run.sim.hold(), Hold::Maneuver);
    let first = target(&m);
    m.advance(16.);
    assert!(m.run.sim.direction().dot(first) > 0.999);
    assert_eq!(m.run.sim.throttle, 0.);

    m.view = View::Map;
    // Click prograde + while already tracking the normal burn.
    draw(&mut m, click(212., 272.));
    assert!((target(&m) - first).len() > 0.01);
    assert_eq!(target(&m), m.chart.target().unwrap().1.normalized());
    assert_eq!(m.run.sim.hold(), Hold::Maneuver);
    m.chart.add_node(flight::Maneuver {
        time: 120.,
        radial: 5.,
        ..Default::default()
    });
    draw(&mut m, test_input());
    assert!(target(&m).dot(first).abs() < 0.1);
    let mut delete = test_input();
    delete.hits[127] = 1;
    draw(&mut m, delete.clone());
    assert!(target(&m).dot(first) > 0.99);
    assert_eq!(m.run.sim.hold(), Hold::Maneuver);
    m.advance(50.);
    draw(&mut m, test_input());
    assert!(
        target(&m).dot(first) > 0.99,
        "keep the cue through the burn"
    );
    draw(&mut m, delete);
    assert_eq!(m.run.sim.hold(), Hold::Stability);
    assert_eq!(m.run.sim.hold_direction(Hold::Maneuver), None);
    draw(&mut m, click(488.5, 681.));
    assert_eq!(m.run.sim.hold(), Hold::Stability);
}
