//! Drive the visible, displaced symbols rather than choosing a slot directly.
use super::*;
use crate::{
    Game, Screen,
    mission::View,
    platform::{DOUBLE_CLICK, Frame, Input, test_input, test_record},
    ui_scale::UiScale,
    view_bytes::{Input as Bytes, Output},
};
use astral_explorers::{
    craft::Craft,
    pilot::{Command, Run},
    recording::{Edit, Start, StrikeSpeed},
};

fn fleet() -> Arc<Session> {
    let mut s = Session::new(Craft::default(), Start::Orbit(Body::Earth)).unwrap();
    s.command(Command::Suspend(true));
    s.edit(Edit::Name("Scout".into())).unwrap();
    for (name, craft, orbit) in [
        (
            "Relay",
            Craft::decode("KSP7 0 PaBaDa").unwrap(),
            Some(Body::Earth),
        ),
        ("Pad", Craft::default(), None),
        ("Courier", Craft::default(), Some(Body::Earth)),
    ] {
        s.edit(Edit::Launch {
            name: name.into(),
            craft: Box::new(craft),
            orbit,
            boarding: false,
        })
        .unwrap();
    }
    // Give Scout a distinct ellipse and keep all four icons close.
    let mut run = s.run().clone();
    run.sim.focus_ship(1).unwrap();
    run.sim.vel.x += 240.;
    run.sim.focus_ship(1).unwrap();
    Arc::new(s.preview(run))
}

fn view() -> Chart {
    let mut chart = Chart::default();
    chart.focus_body(Body::Earth);
    chart.camera.set_view(0., 0., 0.75);
    chart
}

fn press((mx, my): Point) -> Input {
    Input {
        mx,
        my,
        pressed: true,
        ..test_input()
    }
}

fn draw(chart: &mut Chart, origin: &Arc<Session>, f: &Flight, input: &Input) -> Vec<String> {
    let mut frame = Frame::default();
    let mut g = Canvas::new(&mut frame, input);
    let action = chart.draw_fleet(&mut g, f, false, Roster::local(Some(origin)));
    assert!(matches!(action, MapAction::None), "{action:?}");
    g.f.texts[..g.text_count]
        .iter()
        .map(|t| t.text.clone())
        .collect()
}

fn marker(chart: &Chart, slot: usize) -> Point {
    chart
        .vessels
        .visible
        .iter()
        .find(|m| m.slot == Some(slot))
        .unwrap()
        .point
}

fn select(chart: &mut Chart, s: &Arc<Session>, f: &Flight, slot: usize) -> Vec<String> {
    let p = marker(chart, slot);
    let labels = draw(chart, s, f, &press(p));
    assert_eq!(chart.comparison.as_ref().unwrap().slot, slot);
    assert_eq!(chart.vessels.visible.iter().filter(|m| m.target).count(), 1);
    assert!(chart.vessels.hit(p).unwrap().target);
    assert!(labels.iter().any(|t| t == "CLEAR"));
    assert!(labels.iter().any(|t| t == &s.vessels()[slot].name));
    assert_eq!(
        chart.partner.data.samples[0],
        f.ships().nth(slot).unwrap().sample()
    );
    labels
}

#[test]
fn solo_comparison_follows_the_selected_orbit_plan_and_focus_without_commands() {
    let s = fleet();
    let f = &s.run().sim;
    let mut chart = view();
    let before = s.snapshot().unwrap();
    draw(&mut chart, &s, f, &test_input());
    let [a, b, _] = chart.vessels.visible.as_slice() else {
        panic!()
    };
    assert!(distance_sq(a.anchor, b.anchor) < 1.);
    assert!(distance_sq(a.point, b.point) > 27. * 27.);
    let mut hover = test_input();
    (hover.mx, hover.my) = a.point;
    assert!(
        draw(&mut chart, &s, f, &hover)
            .iter()
            .any(|t| t == "Scout  /  Compare")
    );
    let labels = select(&mut chart, &s, f, 1);
    assert!(labels.iter().any(|t| t == "COAST"));
    assert!(!labels.iter().any(|t| t == "AFTER BURN"));
    assert_eq!(chart.planner.selection().0, 0);
    let revision = chart.partner.revision;
    chart.add_node(Maneuver {
        time: 60.,
        normal: 15.,
        ..Default::default()
    });
    let labels = draw(&mut chart, &s, f, &test_input());
    assert_eq!(chart.partner.revision, revision);
    assert_eq!(labels.iter().filter(|t| t.as_str() == "CENTRES").count(), 2);
    assert!(labels.iter().any(|t| t == "AFTER BURN"));
    let coast = chart
        .coast
        .data
        .closest_pass(&chart.partner.data, 0.)
        .unwrap();
    let plan = chart
        .planner
        .track
        .data
        .closest_pass(&chart.partner.data, 60.)
        .unwrap();
    assert_eq!(coast.at[0].time, coast.at[1].time);
    assert_eq!(plan.at[0].time, plan.at[1].time);
    assert!(plan.window[0] >= 60. && (plan.range - coast.range).abs() > 1.);
    for pass in [coast, plan] {
        let (range, unit) = if pass.range < 1. {
            (pass.range * 1_000., "mm")
        } else {
            distance_units(pass.range)
        };
        assert!(labels.contains(&format!("{range:.2} {unit}")));
    }
    let cue = chart.target();
    let mut focus = press(marker(&chart, 1));
    focus.hits[DOUBLE_CLICK] = 1;
    draw(&mut chart, &s, f, &focus);
    assert!(chart.focus == Focus::Target);
    draw(&mut chart, &s, f, &test_input());
    let mut saved = Output::default();
    chart.save_pose(&mut saved);
    let mut restored = Chart::load_pose(&mut Bytes(&saved.0), f.time).unwrap();
    let labels = draw(&mut restored, &s, f, &test_input());
    assert!(restored.focus == Focus::Craft && restored.comparison.is_none());
    assert!(!labels.iter().any(|t| t == "CLOSEST APPROACH"));
    let clear = map_pass::clear_button(1340.);
    let labels = draw(&mut chart, &s, f, &press((clear.cx(), clear.cy())));
    assert!(chart.focus == Focus::Craft && chart.comparison.is_none());
    assert!(chart.partner.data.samples.is_empty());
    assert!(!labels.iter().any(|t| t == "CLOSEST APPROACH"));
    assert_eq!(chart.target(), cue);
    assert!(f.can_edit_fleet() && f.target_sample().is_none());
    assert!(before == s.snapshot().unwrap());
}

#[test]
fn solo_comparison_invalidates_old_pins_and_rejects_unsupported_passes() {
    let s = fleet();
    let f = &s.run().sim;
    let mut chart = view();
    draw(&mut chart, &s, f, &test_input());
    select(&mut chart, &s, f, 1);
    let coast_ink = |chart: &mut Chart, right_pressed| {
        let input = Input {
            mx: 1240.,
            my: 550.,
            right_pressed,
            ..test_input()
        };
        let mut frame = Frame::default();
        let mut g = Canvas::new(&mut frame, &input);
        chart.draw_fleet(&mut g, f, false, Roster::local(Some(&s)));
        frame
            .texts
            .iter()
            .find(|t| t.text == "COAST")
            .unwrap()
            .color
    };
    assert_ne!(coast_ink(&mut chart, true), ORBIT);
    let (point, _) = chart
        .pins
        .iter()
        .find(|p| p.path == Path::Target)
        .unwrap()
        .points[0]
        .unwrap();
    let mut pin = test_input();
    (pin.mx, pin.my) = point;
    pin.right_pressed = true;
    pin.right_down = true;
    draw(&mut chart, &s, f, &pin);
    assert_eq!(chart.details.len(), 1);
    assert!(chart.pressed_pin.is_some());
    let previous = chart.partner.revision;
    let labels = select(&mut chart, &s, f, 2);
    assert!(chart.details.is_empty() && chart.pressed_pin.is_none());
    assert_ne!(previous, chart.partner.revision);
    assert_eq!(coast_ink(&mut chart, false), ORBIT);
    assert!(labels.iter().any(|t| t == "STEADY"));
    chart.add_node(Maneuver {
        time: 90.,
        normal: 20.,
        ..Default::default()
    });
    draw(&mut chart, &s, f, &test_input());
    let labels = select(&mut chart, &s, f, 3);
    assert_eq!(
        labels
            .iter()
            .filter(|t| t.as_str() == "No shared coast")
            .count(),
        2
    );
    assert!(!labels.iter().any(|t| t == "CENTRES"));
    assert_eq!(chart.partner.data.samples.len(), 1);
}

#[test]
fn solo_comparison_rechecks_control_topology_and_roster_before_reusing_a_slot() {
    let s = fleet();
    let mut f = s.run().sim.clone();
    let mut chart = view();
    draw(&mut chart, &s, &f, &test_input());
    select(&mut chart, &s, &f, 1);
    let previous = chart.partner.revision;
    f.focus_ship(1).unwrap();
    assert!(f.stage());
    f.focus_ship(1).unwrap();
    draw(&mut chart, &s, &f, &test_input());
    assert!(chart.comparison.is_some());
    assert_ne!(chart.partner.revision, previous);
    assert_eq!(
        chart.partner.data.samples[0],
        f.ships().nth(1).unwrap().sample()
    );
    assert!(!f.debris().is_empty() && chart.vessels.visible.len() == 3);
    f.focus_ship(1).unwrap();
    f.status = Status::Crashed;
    f.focus_ship(1).unwrap();
    draw(&mut chart, &s, &f, &test_input());
    assert!(chart.comparison.is_none());
    let p = marker(&chart, 1);
    draw(&mut chart, &s, &f, &press(p));
    assert!(chart.comparison.is_none());
    for edit in [Edit::Pilot(1), Edit::Delete(1)] {
        let mut chart = view();
        draw(&mut chart, &s, &s.run().sim, &test_input());
        select(&mut chart, &s, &s.run().sim, 1);
        let mut next = (*s).clone();
        next.edit(edit).unwrap();
        let next = Arc::new(next);
        draw(&mut chart, &next, &next.run().sim, &test_input());
        assert!(chart.comparison.is_none() && chart.partner.data.samples.is_empty());
        assert_eq!(chart.coast.data.samples[0], next.run().sim.sample());
    }
}

#[test]
fn solo_comparison_excludes_practice_and_spacewalks() {
    let practice =
        Arc::new(Session::new(Craft::lunar(), Start::SaturnStrike(StrikeSpeed::Mps250)).unwrap());
    let mut chart = view();
    let f = &practice.run().sim;
    draw(&mut chart, &practice, f, &test_input());
    let p = chart.vessels.visible[0].point;
    draw(&mut chart, &practice, f, &press(p));
    assert!(chart.comparison.is_none() && !chart.vessels.visible[0].target);
    let mut eva = Session::new(Craft::default(), Start::Orbit(Body::Earth)).unwrap();
    eva.command(Command::Eva);
    let eva = Arc::new(eva);
    assert!(eva.run().sim.suit().is_some());
    draw(&mut chart, &eva, &eva.run().sim, &test_input());
    assert!(chart.vessels.visible.is_empty() && chart.comparison.is_none());
}

#[test]
fn solo_comparison_apsis_label_clears_the_lower_node_controls() {
    let s = fleet();
    let f = &s.run().sim;
    let mut chart = view();
    let mut input = test_input();
    input.dt = 0.;
    draw(&mut chart, &s, f, &input);
    select(&mut chart, &s, f, 1);
    chart.add_node(Maneuver {
        time: 600.,
        prograde: 350.,
        ..Default::default()
    });
    // Scout's apoapsis projects just below the panel at 120% UI scale.
    // The first candidate for its label would cover the Remove button.
    chart.follow_craft();
    chart.camera.set_view(70., 0., 1.91);
    let mut frame = Frame::default();
    let mut g = Canvas::new(&mut frame, &input);
    chart.draw_fleet(&mut g, f, false, Roster::local(Some(&s)));
    let label = frame.texts.iter().find(|t| t.text == "Tgt Ap").unwrap();
    let panel = node_controls::PANEL;
    assert!(label.x >= panel.right() || label.y >= panel.bottom());
}

#[test]
fn solo_comparison_full_map_keeps_the_same_snapshot_at_both_ui_scales() {
    let fleet = fleet();
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut game = Game {
            ui_scale: scale,
            ..Default::default()
        };
        game.world.parked = Some(fleet.clone());
        let mut m = game.world.pilot(0, false).unwrap();
        m.view = View::Map;
        m.chart = view();
        m.chart.add_node(Maneuver {
            time: 600.,
            prograde: 350.,
            ..Default::default()
        });
        game.screen = Screen::Flight(Box::new(m));
        let mut input = test_input();
        input.dt = 0.;
        let factor = Canvas::layout_scale(&input, scale);
        game.render(&input, &mut Frame::default());
        let frozen = |run: &Run| {
            let mut session = fleet.preview(run.clone());
            session.command(Command::Suspend(true));
            session.snapshot().unwrap()
        };
        let before = frozen(&game.mission().run);
        let p = marker(&game.mission().chart, 1);
        (input.mx, input.my) = (p.0 * factor, p.1 * factor);
        input.pressed = true;
        let mut frame = Frame::default();
        game.render(&input, &mut frame);
        assert!(
            frame.texts.iter().any(|t| t.text == "CLEAR"),
            "missing clear at {scale:?}, clicked {p:?}"
        );
        assert!(frame.texts.iter().any(|t| t.text == "AFTER BURN"));
        assert!(before == frozen(&game.mission().run));
        input.pressed = false;
        (input.mx, input.my) = (0., 0.);
        if let Some(out) = std::env::var_os("ASTRAL_COMPARISON_FRAMES") {
            let record = test_record(&mut game, &input);
            let scale = if scale == UiScale::MIN { 70 } else { 120 };
            let path = std::path::Path::new(&out).join(format!("map-{scale}.kfr"));
            std::fs::write(path, record.encode().unwrap()).unwrap();
        }
        let clear = map_pass::clear_button(input.width / factor);
        (input.mx, input.my) = (clear.cx() * factor, clear.cy() * factor);
        input.pressed = true;
        game.render(&input, &mut Frame::default());
        assert!(game.mission().chart.comparison.is_none());
        assert!(before == frozen(&game.mission().run));
    }
}

#[test]
fn solo_cue_rechecks_each_publication_and_tracks_a_pass_without_refreshing_the_chart() {
    let s = fleet();
    let roster = Roster::local(Some(&s));
    let mut f = s.run().sim.clone();
    let mut chart = view();
    draw(&mut chart, &s, &f, &test_input());
    select(&mut chart, &s, &f, 1);
    let other = f.ships().nth(1).unwrap().sample();
    f.vel = other.vel + Vec3::X * 5.;
    // At the closest point the whole 5 m/s is transverse.
    for (x, range, closing, drift) in [(4., 5., 4., 3.), (0., 3., 0., 5.), (-4., 5., -4., 3.)] {
        f.pos = other.pos - Vec3::new(x, 3., 0.);
        let (name, m) = chart.solo_target(&f, roster).unwrap();
        assert_eq!(name, "Scout");
        assert_eq!(m.range, range);
        assert!((m.closing - closing).abs() < 1e-9 && (m.drift - drift).abs() < 1e-9);
    }
    assert!(f.target_sample().is_none());
    f.pos = other.pos;
    assert!(chart.solo_target(&f, roster).is_none());
    f.pos = other.pos - Vec3::X;
    f.vel = other.vel + Vec3::X * 0.01;
    assert!((chart.solo_target(&f, roster).unwrap().1.closing - 0.01).abs() < 1e-9);
    f.time += 1.;
    assert!(chart.solo_target(&f, roster).is_none());
    f.time = other.time;
    f.body = Body::Moon;
    assert!(chart.solo_target(&f, roster).is_none());
    f.body = other.body;
    f.vel.z = f64::NAN;
    assert!(chart.solo_target(&f, roster).is_none());
    f.vel = other.vel;
    f.status = Status::Crashed;
    assert!(chart.solo_target(&f, roster).is_none());
    f.status = Status::Flying;
    f.focus_ship(1).unwrap();
    f.status = Status::Crashed;
    f.focus_ship(1).unwrap();
    assert!(chart.solo_target(&f, roster).is_none());

    for edit in [Edit::Pilot(1), Edit::Delete(1)] {
        let mut next = (*s).clone();
        next.edit(edit).unwrap();
        let next = Arc::new(next);
        assert!(
            chart
                .solo_target(&next.run().sim, Roster::local(Some(&next)))
                .is_none()
        );
    }
    let f = &s.run().sim;
    assert!(
        chart
            .solo_target(
                f,
                Roster::Lan {
                    pilot: 0,
                    fragments: 0,
                    ships: &[]
                }
            )
            .is_none()
    );
    assert!(
        chart
            .solo_target(
                f,
                Roster::Local {
                    names: s.vessels(),
                    world: None
                }
            )
            .is_none()
    );
    chart.comparison.as_mut().unwrap().slot = 0;
    assert!(chart.solo_target(f, roster).is_none());
    chart.comparison.as_mut().unwrap().slot = usize::MAX;
    assert!(chart.solo_target(f, roster).is_none());
}

fn pilot_labels(game: &mut Game, input: &Input) -> Vec<String> {
    let mut frame = Frame::default();
    game.render(input, &mut frame);
    frame.texts[..frame.active_labels]
        .iter()
        .map(|t| t.text.clone())
        .collect()
}

fn pick_ship(game: &mut Game, input: &Input, scale: UiScale, slot: usize) {
    pilot_labels(game, input);
    let p = marker(&game.mission().chart, slot);
    let factor = Canvas::layout_scale(input, scale);
    let mut pick = input.clone();
    (pick.mx, pick.my) = (p.0 * factor, p.1 * factor);
    pick.pressed = true;
    assert!(pilot_labels(game, &pick).iter().any(|t| t == "CLEAR"));
    assert_eq!(game.mission().chart.comparison.as_ref().unwrap().slot, slot);
}

fn record_cue(game: &mut Game, input: &Input, stem: &str) {
    if let Some(dir) = std::env::var_os("ASTRAL_SOLO_CUE_FRAMES") {
        let path = std::path::Path::new(&dir).join(format!("{stem}.kfr"));
        std::fs::write(path, test_record(game, input).encode().unwrap()).unwrap();
    }
}

const COCKPITS: [(UiScale, f32, f32, &str); 4] = [
    (UiScale::MIN, 1340., 850., "pilot-70"),
    (UiScale::MAX, 1340., 850., "pilot-120"),
    (UiScale::MIN, 960., 720., "narrow-70"),
    (UiScale::MAX, 960., 720., "narrow-120"),
];

fn cockpit(s: &Arc<Session>, scale: UiScale, width: f32, height: f32) -> (Game, Input) {
    let mut game = Game {
        ui_scale: scale,
        ..Default::default()
    };
    game.world.parked = Some(s.clone());
    let mut m = game.world.pilot(0, false).unwrap();
    m.view = View::Map;
    m.chart = view();
    game.screen = Screen::Flight(Box::new(m));
    (
        game,
        Input {
            width,
            height,
            dt: 0.,
            ..test_input()
        },
    )
}

#[test]
fn solo_cue_switches_and_clears_from_the_map_and_leaves_flight_saves_identical() {
    let s = fleet();
    for (scale, width, height, label) in COCKPITS {
        let (mut game, input) = cockpit(&s, scale, width, height);
        let factor = Canvas::layout_scale(&input, scale);
        let mut key = input.clone();
        key.hits[b'M' as usize] = 1;
        let mut button = input.clone();
        (button.mx, button.my) = (width - 213. * factor, 25. * factor);
        button.pressed = true;
        pick_ship(&mut game, &input, scale, 1);
        let in_frame = width == 960.;
        if in_frame {
            game.mission().camera.set_view("orbital", 0.1).unwrap();
        }
        let labels = pilot_labels(&mut game, &key);
        let lens = if in_frame { "IN FRAME" } else { "OFFSCREEN" };
        assert!(
            labels.iter().any(|t| t == lens),
            "expected {lens} in {label}"
        );
        for expected in ["Scout", "RANGE", "CLOSING", "DRIFT", "BRG", "ELEV"] {
            assert!(
                labels.iter().any(|t| t == expected),
                "missing {expected} in {label}"
            );
        }
        assert!(game.mission().run.sim.target_sample().is_none());
        assert!(game.mission().chart.target().is_none());
        record_cue(&mut game, &input, label);
        pilot_labels(&mut game, &button);
        pick_ship(&mut game, &input, scale, 2);
        pilot_labels(&mut game, &button);
        let labels = pilot_labels(&mut game, &input);
        assert!(labels.iter().any(|t| t == "Relay"));
        assert!(!labels.iter().any(|t| t == "Scout"));
        let with_target = game.mission().solo_cue_save();
        pilot_labels(&mut game, &key);
        let clear = map_pass::clear_button(width / factor);
        let mut click = input.clone();
        (click.mx, click.my) = (clear.cx() * factor, clear.cy() * factor);
        click.pressed = true;
        pilot_labels(&mut game, &click);
        let labels = pilot_labels(&mut game, &key);
        assert!(!labels.iter().any(|t| t == "BRG" || t == "Relay"));
        assert!(game.mission().chart.comparison.is_none());
        assert!(with_target == game.mission().solo_cue_save(), "{label}");
    }
}

#[test]
fn solo_cue_yields_to_the_live_port_sight_then_returns_when_closed() {
    use astral_explorers::flight::DockState;
    let mut s = Session::new(Craft::solar_station(), Start::Orbit(Body::Earth)).unwrap();
    s.command(Command::Suspend(true));
    s.edit(Edit::Name("Harbor".into())).unwrap();
    s.edit(Edit::Launch {
        name: "Visitor".into(),
        craft: Box::new(Craft::station_visitor()),
        orbit: Some(Body::Earth),
        boarding: false,
    })
    .unwrap();
    s.edit(Edit::Launch {
        name: "Relay".into(),
        craft: Box::new(Craft::decode("KSP7 0 PaBaDa").unwrap()),
        orbit: Some(Body::Earth),
        boarding: false,
    })
    .unwrap();
    s.edit(Edit::Pilot(2)).unwrap();
    let s = Arc::new(s);
    for (scale, width, height, label) in COCKPITS {
        let (mut game, input) = cockpit(&s, scale, width, height);
        pick_ship(&mut game, &input, scale, 2);
        game.mission().view = View::Pilot;
        for intent in [DockState::Closed, DockState::Armed, DockState::Closed] {
            assert!(game.mission().run.sim.dock_command(intent));
            let labels = pilot_labels(&mut game, &input);
            let armed = intent == DockState::Armed;
            for text in ["Harbor", "PORT GAP", "PORT CLOSED"] {
                assert_eq!(labels.iter().any(|t| t == text), armed, "{text} in {label}");
            }
            for text in ["Relay", "BRG"] {
                assert_eq!(
                    labels.iter().any(|t| t == text),
                    !armed,
                    "{text} in {label}"
                );
            }
            assert!(game.mission().run.sim.target_sample().is_none());
            if armed && label == "pilot-120" {
                record_cue(&mut game, &input, "port");
            }
        }
    }
}

#[test]
fn solo_cue_leaves_hidden_data_panels_free_for_camera_drags() {
    let s = fleet();
    for scale in [UiScale::MIN, UiScale::MAX] {
        let (mut game, input) = cockpit(&s, scale, 1340., 850.);
        pick_ship(&mut game, &input, scale, 1);
        game.mission().view = View::Pilot;
        let mut toggle = input.clone();
        toggle.hits[b'0' as usize] = 1;
        let cards = ["TURN RATE", "FLIGHT COMPUTER"];
        let check = |labels: &[String], detailed| {
            for label in ["DATA", "STRUCTURE", "Scout", "BRG", "ELEV"] {
                assert!(labels.iter().any(|t| t == label), "{label}");
            }
            for label in cards {
                assert_eq!(labels.iter().any(|t| t == label), detailed, "{label}");
            }
        };
        // Enter Pilot first. Its first frame initializes the saved camera pose.
        check(&pilot_labels(&mut game, &input), false);
        // The expanded miniature moves into the telemetry area when DATA
        // closes. Fold it so both former text positions really are empty.
        let mut fold = input.clone();
        fold.hits[b';' as usize] = 1;
        pilot_labels(&mut game, &fold);
        let before = game.mission().solo_cue_save();
        check(&pilot_labels(&mut game, &toggle), true);
        let during = game.mission().solo_cue_save();
        assert!(before[..before.len() - 1] == during[..during.len() - 1]);
        assert_eq!(before.last().unwrap() ^ during.last().unwrap(), 2);
        let tag = if scale == UiScale::MIN { "70" } else { "120" };
        record_cue(&mut game, &input, &format!("data-{tag}"));
        let mut frame = Frame::default();
        game.render(&input, &mut frame);
        let points = cards.map(|label| {
            let t = frame.texts.iter().find(|t| t.text == label).unwrap();
            (t.x + t.size * 0.5, t.y + t.size * 0.5)
        });
        let drag = |game: &mut Game, (mx, my)| {
            let mut press = Input {
                mx,
                my,
                pressed: true,
                down: true,
                ..input.clone()
            };
            let mut start = Frame::default();
            game.render(&press, &mut start);
            press.pressed = false;
            press.mx -= 55.;
            let mut end = Frame::default();
            game.render(&press, &mut end);
            pilot_labels(game, &input);
            start.scene[23..26] != end.scene[23..26]
        };
        for point in points {
            assert!(!drag(&mut game, point));
        }
        let compact = pilot_labels(&mut game, &toggle);
        check(&compact, false);
        assert!(compact.iter().any(|t| t == "+  SHOW"));
        assert!(before == game.mission().solo_cue_save());
        for point in points {
            assert!(drag(&mut game, point));
        }
        check(&pilot_labels(&mut game, &input), false);
    }
}
