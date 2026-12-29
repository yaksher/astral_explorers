//! Exercise the same hit testing and commands as the flight, map and station clocks.
use super::*;
use crate::ui_scale::UiScale;

pub(super) fn click_ladder(mission: &mut Mission) {
    for scale in [UiScale::MIN, UiScale::default(), UiScale::MAX] {
        let mut input = platform::Input {
            pressed: true,
            dt: 0.,
            ..platform::test_input()
        };
        let factor = Canvas::layout_scale(&input, scale);
        for (index, speed) in WarpMode::Time.rates().iter().enumerate() {
            let cell = 194. / 9.;
            input.mx = factor * (56. + (index as f32 + 0.5) * cell);
            input.my = factor * 52.;
            let mut frame = platform::Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            mission.draw(&mut g, 0., &mut None, &mut Default::default());
            assert_eq!(mission.warp_selection(), (WarpMode::Time, index));
            assert_eq!(mission.warp_rate(), *speed);
            let labels = &g.f.texts[..g.text_count];
            let hint = format!("Select {speed:.0}x");
            assert!(labels.iter().any(|t| t.text == hint), "{hint}");
            for (label, left, right) in [
                (format!("{}x", WarpLabel(*speed)), 179., 249.),
                ("100k".into(), 56. + cell * 7., 56. + cell * 8.),
                ("1M".into(), 56. + cell * 8., 250.),
            ] {
                let t = labels.iter().find(|t| t.text == label).unwrap();
                let end = t.x + platform::measure(&label, t.size, t.font);
                assert!(t.x >= left * factor && end <= right * factor, "{label}");
            }
        }
    }
}

#[test]
fn million_warp_pending_commands_precede_the_checkpoint() {
    let mut run = warp_fixture().run.clone();
    run.command(Command::Pause);
    let worker = Worker::start(&run, Session::unrecorded(run.clone()));
    let checkpoint = || {
        let (reply, rx) = std::sync::mpsc::sync_channel(1);
        worker.send(Writer::Checkpoint(reply));
        rx.recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap()
    };
    worker.send(Writer::Control(Command::Select(WarpMode::Time, 8)));
    worker.send(Writer::Control(Command::Suspend(true)));
    let selected = checkpoint();
    assert_eq!(selected.run().warp_selection(), (WarpMode::Time, 8));
    assert_eq!(selected.run().warp_rate(), 50.);
    worker.send(Writer::Control(Command::CancelWarp));
    let canceled = checkpoint();
    assert_eq!(canceled.run().warp(), Warp::REALTIME);
    assert_eq!(canceled.run().sim.time, run.sim.time);
    assert_eq!(canceled.run().sim.sample(), selected.run().sim.sample());
}

// The Cocoa host only draws on the main thread. Rust tests on macOS
// use the offscreen Vulkan host, as in the other desktop capture checks.
#[cfg(not(metal_host))]
#[test]
#[ignore = "native offscreen clock capture, one scene and scale per process"]
fn capture_million_warp() {
    use crate::{Game, Screen};
    use astral_explorers::flight::Body;
    let name = std::env::var("ASTRAL_WARP_CAPTURE").expect("pilot, map or station");
    let ui_scale = match std::env::var("ASTRAL_WARP_SCALE").unwrap().as_str() {
        "70" => UiScale::MIN,
        "120" => UiScale::MAX,
        _ => panic!("expected 70 or 120"),
    };
    let mut game = Game {
        ui_scale,
        ..Game::default()
    };
    let path = format!(
        "target/warp-check/{name}-{}.png",
        std::env::var("ASTRAL_WARP_SCALE").unwrap()
    );
    if name == "station" {
        game.home();
        game.launch();
        game.mission().capture_menu(true);
        game.return_to_center();
        game.center.open_tracking();
        game.world
            .set_tracking_warp(Some((WarpMode::Time, 8)))
            .unwrap();
        game.world.tracking_tick(1. / 60.).unwrap();
    } else {
        let mut m = warp_fixture();
        let r = Body::Earth.radius() + 21_210_000.;
        m.run.sim.pos = Vec3::Y * r;
        m.run.sim.vel = Vec3::X * (Body::Earth.mu() / r).sqrt();
        m.select_warp(WarpMode::Time, 8);
        m.advance(1. / 60.);
        assert_eq!(m.run.sim.time, 1_000_000. / 60.);
        m.view = match name.as_str() {
            "pilot" => View::Pilot,
            "map" => View::Map,
            _ => panic!("unknown scene"),
        };
        game.screen = Screen::Flight(Box::new(m));
    }
    assert!(platform::screenshot(&path, 1920, 1200, |input, frame| {
        let mut i = input.clone();
        i.dt = 0.;
        game.render(&i, frame);
        assert!(frame.texts.iter().any(|t| t.text == "1Mx"));
        assert!(frame.texts.iter().any(|t| t.text == "04:37:46"));
    }));
}
