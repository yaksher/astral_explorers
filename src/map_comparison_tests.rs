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
