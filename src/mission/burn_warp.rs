//! Exercise the map keys, both instrument views and the ordinary flight writer.
use super::*;
use crate::{platform::Frame, ui_scale::UiScale};
use astral_explorers::{
    craft::Craft,
    flight::{Approach, Body, Maneuver, PartAction},
};

const BURN: (f32, f32) = (178., 458.);
const NODE: (f32, f32) = (74., 458.);

fn plan(m: &mut Mission, time: f64, prograde: f64) {
    m.view = View::Map;
    m.chart.add_node(Maneuver {
        time,
        prograde,
        ..Default::default()
    });
}

fn draw(m: &mut Mission, scale: UiScale, click: Option<(f32, f32)>) -> Frame {
    let mut input = platform::test_input();
    input.dt = 0.;
    if let Some((x, y)) = click {
        let k = Canvas::layout_scale(&input, scale);
        input.mx = x * k;
        input.my = y * k;
        input.pressed = true;
    }
    let mut frame = Frame::default();
    m.draw(
        &mut Canvas::scaled(&mut frame, &input, scale),
        0.,
        &mut None,
        &mut Default::default(),
    );
    frame
}

fn shows(frame: &Frame, label: &str) -> bool {
    frame.texts.iter().any(|t| t.text == label)
}

#[test]
fn guided_ascent_reestimates_until_cutoff_and_parking_orbit_uses_the_same_stop() {
    let mut guided = Mission::new(&Editor::lunar()).unwrap();
    guided.run.sim.launch();
    for (at, prograde, normal, radial) in [(540., 72., 25., 4.), (660., 20., 0., 0.)] {
        while guided.run.sim.time < at && guided.run.running() {
            guided.advance_preview(at);
        }
        let mut m = Mission::from_run(guided.run.clone());
        m.view = View::Map;
        let node = Maneuver {
            time: 980.,
            prograde,
            normal,
            radial,
        };
        m.chart.add_node(node);
        let frame = draw(&mut m, UiScale::MAX, None);
        assert!(m.run.sim.autopilot);
        if at == 540. {
            assert!(shows(&frame, "Under thrust") && shows(&frame, "8%"));
            let initial = m.chart.burn_start().unwrap();
            // Fuel continues to flow between rendering and pressing the key.
            m.advance(0.25);
            assert_ne!(
                initial,
                node.time - m.run.sim.burn_time(node.magnitude()).unwrap() / 2.
            );
        } else {
            assert!(shows(&frame, "Parking orbit"));
            assert_eq!(m.run.sim.throttle, 0.);
        }
        let start = node.time - m.run.sim.burn_time(node.magnitude()).unwrap() / 2.;
        let impulse = m.run.sim.thrust_delta_v;
        draw(&mut m, UiScale::MAX, Some(BURN));
        assert_eq!(m.run.warp(), Warp::ToNode(start));
        assert!(!m.run.sim.autopilot && !m.run.sim.under_thrust());
        assert_eq!(m.run.sim.throttle, 0.);
        m.advance(450.);
        assert_eq!(m.run.sim.time, start);
        assert_eq!(m.run.warp(), Warp::AtNode);
        assert_eq!(m.run.sim.thrust_delta_v, impulse);
    }
}

#[test]
fn fractional_start_at_million_warp_pauses_both_clocks_without_thrust() {
    for scale in [UiScale::MIN, UiScale::default(), UiScale::MAX] {
        let mut m = warp_fixture();
        let f = &mut m.run.sim;
        let radius = Body::Earth.radius() + 21_210_000.;
        f.pos = Vec3::Y * radius;
        f.vel = Vec3::X * (Body::Earth.mu() / radius).sqrt();
        f.set_throttle(0.5);
        let mass = f.mass();
        let node = Maneuver {
            time: 20_000.123,
            prograde: 11.,
            normal: 12.,
            radial: -4.,
        };
        let duration = f.burn_time(node.magnitude()).unwrap();
        let start = node.time - duration / 2.;
        assert_ne!(start, (start * 10.).round() / 10.);
        m.view = View::Map;
        m.chart.add_node(node);
        m.toggle_pause();
        let before = draw(&mut m, scale, None);
        assert!(shows(&before, &format!("{duration:.1} s")));
        for (label, left, right) in [
            ("WARP TO NODE", 23., 124.),
            ("WARP TO BURN", 128., 229.),
            ("FOCUS NODE   N", 23., 152.),
            ("REMOVE", 156., 229.),
        ] {
            let t = before.texts.iter().find(|t| t.text == label).unwrap();
            let end = t.x + platform::measure(label, t.size, t.font);
            assert!(
                t.x >= left * scale.factor() && end <= right * scale.factor(),
                "{label}"
            );
        }
        draw(&mut m, scale, Some(BURN));
        assert_eq!(m.run.warp(), Warp::ToNode(start));
        assert_eq!(m.warp_rate(), 1_000_000.);
        assert!(!m.paused() && !m.run.sim.rcs());
        assert_eq!(m.run.sim.throttle, 0.);
        m.advance(1. / 60.);
        assert_eq!(m.run.sim.time, 1_000_000. / 60.);
        for view in [View::Map, View::Pilot] {
            m.view = view;
            let frame = draw(&mut m, scale, None);
            for label in ["1Mx", "04:37:46", "Warp to burn"] {
                assert!(shows(&frame, label), "{label}");
            }
        }
        m.advance(0.1);
        assert_eq!(m.run.sim.time, start);
        assert_eq!(m.run.warp(), Warp::AtNode);
        assert!(m.paused());
        for view in [View::Map, View::Pilot] {
            m.view = view;
            let frame = draw(&mut m, scale, None);
            for label in ["0x", "Burn start", "START IN", "00:00.0"] {
                assert!(shows(&frame, label), "{label}");
            }
            assert!(!shows(&frame, "Node reached"));
        }
        m.space();
        m.advance(1. / 60.);
        assert_eq!(m.run.sim.time, start + 1. / 60.);
        assert_eq!(m.run.sim.mass(), mass);
        assert_eq!(m.run.sim.thrust_delta_v, Vec3::ZERO);
        assert_eq!(m.chart.selected_node(), Some((0, node)));
    }
}

#[test]
fn marker_stage_limit_and_late_start_leave_node_warp_available() {
    for (time, dv, label) in [
        (60., 0., "TIME MARKER"),
        (60., 1e-7, "TIME MARKER"),
        (60., 10_000., "STAGE LIMIT"),
        (0.01, 50., "LATE BY"),
    ] {
        let mut m = warp_fixture();
        plan(&mut m, time, dv);
        let frame = draw(&mut m, UiScale::MAX, Some(BURN));
        assert!(shows(&frame, label), "{label}");
        assert_eq!(m.run.warp(), Warp::REALTIME);
        draw(&mut m, UiScale::MAX, Some(NODE));
        assert_eq!(m.run.warp(), Warp::ToNode(time));
        assert!(shows(&draw(&mut m, UiScale::MAX, None), "Warp to node"));
        m.advance(2.);
        assert_eq!(m.run.sim.time, time);
        assert!(shows(&draw(&mut m, UiScale::MAX, None), "Node reached"));
    }
}

#[test]
fn a_start_rounded_to_zero_can_still_be_a_future_deadline() {
    let mut m = warp_fixture();
    let half = m.run.sim.burn_time(15.).unwrap() * 0.5;
    let node = half + 0.00123;
    plan(&mut m, node, 15.);
    let frame = draw(&mut m, UiScale::MAX, Some(BURN));
    assert!(shows(&frame, "START IN") && shows(&frame, "00:00.0"));
    assert_eq!(m.run.warp(), Warp::ToNode(node - half));
    m.advance(1. / 60.);
    assert_eq!(m.run.sim.time, node - half);
    assert_eq!(m.run.warp(), Warp::AtNode);
    assert_eq!(m.run.sim.thrust_delta_v, Vec3::ZERO);
}

#[test]
fn off_path_or_started_burn_cannot_schedule_a_new_start() {
    let mut m = warp_fixture();
    plan(&mut m, 1., -5000.);
    plan(&mut m, 10_000., 10.);
    assert!(shows(
        &draw(&mut m, UiScale::MAX, Some(BURN)),
        "OUTSIDE FORECAST"
    ));
    assert_eq!(m.run.warp(), Warp::REALTIME);

    let mut m = warp_fixture();
    plan(&mut m, 45., 50.);
    draw(&mut m, UiScale::MAX, None);
    assert!(m.chart.burn_start().is_some());
    m.run.sim.set_throttle(0.5);
    m.advance(0.1);
    let frame = draw(&mut m, UiScale::MAX, Some(BURN));
    assert!(shows(&frame, "BURN LEFT"));
    assert_eq!(m.run.warp(), Warp::REALTIME);
    assert_eq!(m.run.sim.throttle, 0.5);
    assert_eq!(m.chart.burn_start(), None);
}

#[test]
fn edit_cancel_and_remove_discard_the_trip_and_its_label() {
    let mut m = warp_fixture();
    plan(&mut m, 80., 10.);
    let click = |m: &mut Mission, p| draw(m, UiScale::MAX, Some(p));
    click(&mut m, BURN);
    let original = m.run.warp();
    assert!(matches!(original, Warp::ToNode(_)));
    m.advance(1. / 60.);
    click(&mut m, (214., 273.)); // Prograde +
    assert_eq!(m.run.warp_stop(), Some(pilot::WarpStop::Cancelled));
    assert_eq!(m.chart.selected_node().unwrap().1.prograde, 11.);
    let revised = 80. - m.run.sim.burn_time(11.).unwrap() / 2.;
    click(&mut m, BURN);
    assert_eq!(m.run.warp(), Warp::ToNode(revised));
    assert_ne!(m.run.warp(), original);
    assert!(shows(&click(&mut m, NODE), "CANCEL WARP"));
    assert_eq!(m.run.warp(), Warp::REALTIME);
    click(&mut m, BURN);
    m.space();
    assert_eq!(m.run.warp(), Warp::REALTIME);
    click(&mut m, BURN);
    click(&mut m, (192., 498.)); // Remove
    assert_eq!(m.run.warp_stop(), Some(pilot::WarpStop::Cancelled));
    assert!(m.chart.selected_node().is_none());
    assert_eq!(m.chart.burn_start(), None);
    for view in [View::Map, View::Pilot] {
        m.view = view;
        let frame = draw(&mut m, UiScale::MAX, None);
        assert!(!shows(&frame, "Warp to burn") && !shows(&frame, "Burn start"));
    }
    m.advance(0.1);
    assert_eq!(m.run.sim.thrust_delta_v, Vec3::ZERO);
}

#[test]
fn refreshed_estimate_replaces_stale_start_and_writer_rejects_a_late_click() {
    let mut m = warp_fixture();
    plan(&mut m, 30., 10.);
    draw(&mut m, UiScale::MAX, None);
    let old = m.chart.burn_start().unwrap();
    m.command(Command::Part {
        id: m.run.sim.part_id(2).unwrap() as u32,
        action: PartAction::Thrust(50),
    });
    let new = 30. - m.run.sim.burn_time(10.).unwrap() / 2.;
    assert!(new < old);
    draw(&mut m, UiScale::MAX, Some(BURN));
    assert_eq!(m.run.warp(), Warp::ToNode(new));
    m.advance(1.);
    assert_eq!(m.run.sim.time, new);
    draw(&mut m, UiScale::MAX, Some(BURN));
    assert_eq!(m.run.warp(), Warp::AtNode);
    // The simulation can arrive before a late edit or second click.
    let frame = draw(&mut m, UiScale::MAX, Some((192., 498.)));
    assert!(shows(&frame, "Time reached") && !shows(&frame, "Burn start"));
    m.space();
    m.advance(1. / 60.);
    m.map_action(MapAction::Warp(new));
    assert_eq!(m.run.warp(), Warp::REALTIME);
    assert_eq!(m.run.sim.thrust_delta_v, Vec3::ZERO);
}

#[test]
fn burn_warp_yields_to_an_earlier_vehicle_contact() {
    let pod = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let start = Start::Rendezvous(pod.clone(), Approach::Closing);
    let mut m = Mission::from_run(start.run(&pod).unwrap());
    plan(&mut m, 80., 10.);
    draw(&mut m, UiScale::MAX, Some(BURN));
    let Warp::ToNode(deadline) = m.run.warp() else {
        panic!("expected a trip")
    };
    m.advance(2.);
    assert_eq!(m.run.warp_stop(), Some(pilot::WarpStop::Contact));
    assert!(m.run.sim.time < deadline);
    assert_eq!(m.run.warp(), Warp::REALTIME);
    assert_eq!(m.run.sim.thrust_delta_v, Vec3::ZERO);
    for view in [View::Map, View::Pilot] {
        m.view = view;
        let frame = draw(&mut m, UiScale::MAX, None);
        assert!(shows(&frame, "Warp stopped   /   Vehicle contact"));
        assert!(!shows(&frame, "Burn start"));
    }
}
