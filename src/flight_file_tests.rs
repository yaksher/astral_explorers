use super::*;
use crate::{
    draw::Canvas,
    editor::{Departure, Editor},
    mission::{Action, Command, Sticks, View, World},
    platform::{self, Frame, test_input},
};
use astral_explorers::{
    checkpoint::CheckpointStore,
    flight::{Approach, Body, Maneuver, Status, Vec3},
    pilot::{MapAction, Warp},
    recording::Recording,
    terrain::Terrain,
};
use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(8);

fn store(name: &str, test: impl FnOnce(&Path)) {
    let dir = std::env::temp_dir().join(format!(
        "astral-explorers-flight-{name}-{}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    test(&dir);
    fs::remove_dir_all(dir).unwrap();
}

fn wait(m: &mut Mission, done: impl Fn(&Mission) -> bool) {
    let start = Instant::now();
    loop {
        m.refresh(None);
        m.poll_files();
        if done(m) {
            return;
        }
        assert!(start.elapsed() < TIMEOUT, "{:?}", m.files.notice);
        thread::yield_now();
    }
}

fn complete(m: &mut Mission, expected: Notice) {
    wait(m, |m| !m.files.notice.busy() && m.run.suspended);
    assert_eq!(m.files.notice, expected);
}

fn writer(m: &Mission) -> Arc<Session> {
    let (send, receive) = mpsc::sync_channel(1);
    m.worker.as_ref().unwrap().send(Writer::Checkpoint(send));
    receive.recv_timeout(TIMEOUT).unwrap().unwrap()
}

fn draw(m: &mut Mission, i: &platform::Input) -> Frame {
    let mut frame = Frame::default();
    let mut canvas = Canvas::new(&mut frame, i);
    assert!(matches!(
        m.draw(&mut canvas, 0., &mut None, &mut Default::default()),
        Action::Stay
    ));
    canvas.f.active_labels = canvas.text_count;
    frame
}

fn click(frame: &Frame, label: &str) -> platform::Input {
    let text = frame.texts[..frame.active_labels]
        .iter()
        .find(|t| t.text == label)
        .unwrap();
    let mut i = test_input();
    i.pressed = true;
    i.mx = text.x + 10.;
    i.my = text.y + 0.5 * text.size;
    i
}

#[test]
fn hypervelocity_worker_publishes_the_replayed_impact_and_resumes_its_checkpoint() {
    use astral_explorers::{craft::Craft, recording::Start};

    let start = Start::Rendezvous(Craft::rcs_target(), Approach::Hypervelocity);
    let mut direct = Session::recorded(Craft::rcs_trainer(), start).unwrap();
    for _ in 0..479 {
        direct.tick();
    }
    assert_eq!(direct.run().sim.collision_count, 0);
    let mut origin = direct.checkpoint();
    for _ in 0..2 {
        let before = origin.run().sim.time;
        let mut m = Mission::from_origin(Arc::new(origin), true, true).unwrap();
        wait(&mut m, |m| m.run.timing.steps >= 3);
        m.command(Command::Suspend(true));
        wait(&mut m, |m| m.run.suspended);
        // A queued suspension can cross a tick boundary. Replay the actual
        // number of published steps even if the reader skipped a frame.
        for _ in 0..m.run.timing.steps {
            direct.tick();
        }
        let kmr = direct.recording().unwrap().encode().unwrap();
        let mut replay = Recording::decode(&kmr).unwrap().resume().unwrap();
        replay.command(Command::Suspend(true));
        let mut expected = direct.checkpoint();
        expected.command(Command::Suspend(true));
        assert!(m.run.sim.time > before);
        assert!(m.run.sim.collision_count > 0);
        assert_eq!(m.run.sim.sample(), expected.run().sim.sample());
        assert_eq!(m.run.sim.last_collision, expected.run().sim.last_collision);
        assert_eq!(
            m.run.sim.collision_count,
            expected.run().sim.collision_count
        );
        let saved = writer(&m).snapshot().unwrap();
        assert!(saved == expected.snapshot().unwrap());
        assert!(saved == replay.snapshot().unwrap());
        origin = Session::from_snapshot(&saved).unwrap();
    }
}

#[test]
fn recording_and_switched_pilot_keep_their_palette_after_restore() {
    use crate::vehicle::yaktoron::Skin;
    use astral_explorers::{
        craft::Craft,
        recording::{Edit, Start},
    };

    let check = |m: &Mission, dir: &Path| {
        let origin = m.origin.as_ref().unwrap();
        let pilot = &origin.vessels()[0];
        let expected = Skin::for_pilot(pilot.pilot_seed);
        assert_eq!(m.pilot_skin, expected);
        m.publish_capture(dir).unwrap();
        let loaded = Mission::capture_saved(dir).unwrap();
        assert_eq!(loaded.pilot_skin, expected);
        assert_eq!(
            loaded.origin.unwrap().vessels()[0].pilot_seed,
            pilot.pilot_seed
        );
    };
    store("recorded-pilot", |dir| {
        let m =
            Mission::capture_recording(Path::new("benchmarks/mission/lune.kmr"), Some(0)).unwrap();
        assert_ne!(m.pilot_skin, Skin::default());
        check(&m, dir);
    });
    store("switched-pilot", |dir| {
        let mut fleet = Session::new(Craft::default(), Start::Orbit(Body::Earth)).unwrap();
        fleet.command(Command::Suspend(true));
        let first = fleet.vessels()[0].pilot_seed;
        fleet
            .edit(Edit::Launch {
                name: "Second".into(),
                craft: Box::new(Craft::default()),
                orbit: Some(Body::Earth),
                boarding: false,
            })
            .unwrap();
        let second = fleet.vessels()[0].pilot_seed;
        for (i, seed) in [second, first].into_iter().enumerate() {
            if i == 1 {
                fleet.edit(Edit::Pilot(1)).unwrap();
            }
            let m = Mission::from_origin(Arc::new(fleet.clone()), false, true).unwrap();
            assert_eq!(m.pilot_skin, Skin::for_pilot(seed));
            check(&m, dir);
        }
    });
}

#[test]
fn manual_flight_restores_smoke_on_the_first_frame() {
    use astral_explorers::{craft::Craft, recording::Start, render::Effect};
    store("exhaust", |dir| {
        let mut session = Session::new(Craft::default(), Start::Pad).unwrap();
        session.command(Command::Stage);
        let mut m = Mission::from_run(session.run().clone());
        for _ in 0..247 {
            session.tick();
            m.publish_replay(session.run());
        }
        session.command(Command::Suspend(true));
        m.run.clone_from(session.run());
        m.menu = true;
        let view = save::Display::capture(&m);
        save::publish(dir, &session, &view).unwrap();
        let mut loaded = Mission::capture_saved(dir).unwrap();
        assert_eq!(view, save::Display::capture(&loaded));
        let trails = |mission: &mut Mission| {
            draw(mission, &test_input())
                .effects
                .into_iter()
                .filter(|e| e.kind == Effect::TRAIL)
                .collect::<Vec<_>>()
        };
        let expected = trails(&mut m);
        assert!(expected.len() > 1);
        assert_eq!(trails(&mut loaded), expected);
    });
}

#[test]
fn t09_flight_menu_restores_the_map_and_both_launch_designs_from_another_flight() {
    store("map", |dir| {
        let mut jet = Editor::default();
        jet.load_jets();
        jet.set_approach(Approach::Formation);
        let mut m = Mission::depart(&jet, Departure::Rendezvous, true).unwrap();
        m.files.dir = Some(dir.into());
        wait(&mut m, |m| m.run.sim.time > 0.03);
        m.camera.set_view("locked", 1.31).unwrap();
        m.show_aero();
        m.show_loads();
        draw(&mut m, &test_input());
        m.view = View::Map;
        m.chart.camera.set_view(64., 37., 4.3);
        for time in [387., 174.] {
            m.chart.add_node(Maneuver {
                time,
                prograde: 3.,
                normal: -8.,
                radial: 5.,
            });
        }
        m.chart.focus_node();
        draw(&mut m, &test_input());
        assert!(m.burn_vector.is_some());
        let mut pause = test_input();
        pause.hits[27] = 1;
        pause.hits[b'S' as usize] = 1;
        let menu = draw(&mut m, &pause);
        assert!(m.menu);
        assert_eq!(m.files.notice, Notice::Ready);
        wait(&mut m, |m| m.run.suspended);
        draw(&mut m, &click(&menu, "SAVE FLIGHT"));
        m.load_run();
        assert_eq!(m.files.notice, Notice::Saving);
        complete(&mut m, Notice::Saved(1));
        let saved = writer(&m);
        let view = save::Display::capture(&m);
        assert_ne!(m.run.timing.steps, 0);
        assert_eq!(saved.run().timing.steps, 0);
        assert_eq!(saved.practice_craft(), Some(&jet.craft));
        assert!(saved.run().sim.target().is_some());
        assert!(saved.recording().is_err());
        drop(m);

        let bay = Editor::default();
        let original = bay.craft.clone();
        assert_ne!(original, jet.craft);
        let mut m = Mission::depart(&bay, Departure::Pad, true).unwrap();
        m.files.dir = Some(dir.into());
        m.set_menu(true);
        let menu = draw(&mut m, &test_input());
        draw(&mut m, &click(&menu, "LOAD FLIGHT"));
        complete(&mut m, Notice::Loaded(1));
        assert!(m.menu && m.translation_keys && m.view == View::Map);
        assert_eq!(m.sticks, Sticks::default());
        assert_eq!(m.run.sim.sample(), saved.run().sim.sample());
        assert_eq!(
            m.run.sim.target().unwrap().sample(),
            saved.run().sim.target().unwrap().sample()
        );
        assert_eq!(m.chart.selected_node().unwrap().1.time, 174.);
        assert_eq!(m.run.timing.steps, 0);
        assert_eq!(save::Display::capture(&m), view);
        assert!(writer(&m).snapshot().unwrap() == saved.snapshot().unwrap());
        let mut resume = test_input();
        resume.hits[27] = 1;
        draw(&mut m, &resume);
        wait(&mut m, |m| m.run.sim.time > saved.run().sim.time);
        assert!(!m.menu);
        m.set_menu(true);
        m.load_run();
        complete(&mut m, Notice::Loaded(1));
        assert_eq!(m.run.sim.sample(), saved.run().sim.sample());
        assert_eq!(save::Display::capture(&m), view);
        // Repeated retries restore the saved approach and both vehicles.
        // The current workbench is independent of the practice writer.
        for _ in 0..2 {
            let frame = draw(&mut m, &test_input());
            assert!(frame.texts.iter().any(|t| t.text == "REVERT TO START"));
            m = m.retry(&bay).unwrap();
            assert_eq!(m.run.sim.sample(), saved.run().sim.sample());
            assert_eq!(
                m.run.sim.target().unwrap().sample(),
                saved.run().sim.target().unwrap().sample()
            );
            assert!(m.run.sim.eva().is_none());
            m.set_menu(true);
            assert_eq!(writer(&m).practice_craft(), Some(&jet.craft));
        }
        assert_eq!(bay.craft, original);
    });
}

#[test]
fn paused_step_survives_menu_save_load_and_another_press() {
    use astral_explorers::{craft::Craft, recording::Start};

    store("step", |dir| {
        let start = Start::Rendezvous(Craft::rcs_target(), Approach::Hypervelocity);
        let mut expected = Session::new(Craft::rcs_trainer(), start).unwrap();
        for _ in 0..479 {
            expected.tick();
        }
        let mut origin = expected.checkpoint();
        origin.command(Command::Pause);
        let mut m = Mission::from_origin(Arc::new(origin), true, false).unwrap();
        m.files.dir = Some(dir.into());
        let mut key = test_input();
        key.hits[b'7' as usize] = 1;
        for generation in 1..=2 {
            // Suspend and enqueue Save before reading the step publication.
            draw(&mut m, &key);
            m.set_menu(true);
            m.save_run();
            complete(&mut m, Notice::Saved(generation));
            expected.tick();
            let mut frozen = expected.checkpoint();
            frozen.command(Command::Pause);
            frozen.command(Command::Suspend(true));
            let bytes = frozen.snapshot().unwrap();
            assert!(writer(&m).snapshot().unwrap() == bytes);
            m.load_run();
            complete(&mut m, Notice::Loaded(generation));
            assert!(writer(&m).snapshot().unwrap() == bytes);
            m.set_menu(false);
            wait(&mut m, |m| !m.run.suspended);
            assert!(m.run.can_step_paused());
            assert_eq!(m.run.timing.steps, 0);
            assert_eq!(m.run.sim.sample(), expected.run().sim.sample());
        }
    });
}

#[test]
fn t09_save_follows_suspension_and_carries_terrain_debris_and_the_next_input() {
    store("stages", |dir| {
        let mut m = Mission::depart(&Editor::default(), Departure::Pad, true).unwrap();
        m.files.dir = Some(dir.into());
        m.command(Command::Stage);
        wait(&mut m, |m| m.run.sim.time > 0.1);
        m.command(Command::Autopilot);
        m.command(Command::Sticks(Sticks {
            pitch: 1,
            ..Default::default()
        }));
        m.command(Command::Stage);
        m.set_menu(true);
        let mut ground = Terrain::default();
        ground.excavate(Body::Moon, Vec3::X, 16., 2.).unwrap();
        m.command(Command::Terrain(ground.clone()));
        // All these requests can arrive before the first publication.
        m.save_run();
        m.load_run();
        assert_eq!(m.files.notice, Notice::Saving);
        complete(&mut m, Notice::Saved(1));
        let saved = writer(&m);
        assert!(!saved.run().sim.debris().is_empty());
        assert_eq!(saved.run().sim.terrain().encode(), ground.encode());
        m.load_run();
        complete(&mut m, Notice::Loaded(1));
        let mut again = (*writer(&m)).clone();
        let mut first = (*saved).clone();
        for s in [&mut first, &mut again] {
            s.command(Command::Suspend(false));
            s.command(Command::Throttle(0.36));
        }
        for _ in 0..40 {
            assert_eq!(again.tick(), first.tick());
            assert_eq!(again.run().sim.sample(), first.run().sim.sample());
            assert_eq!(
                again.run().sim.collision_starts(),
                first.run().sim.collision_starts()
            );
            for (a, b) in again
                .run()
                .sim
                .debris()
                .iter()
                .zip(first.run().sim.debris())
            {
                assert_eq!(a.sample(), b.sample());
                assert_eq!(a.basis(), b.basis());
            }
        }
        assert!(first.recording().is_err() && again.recording().is_err());
        m.set_menu(false);
        wait(&mut m, |m| m.run.sim.time > saved.run().sim.time);
        m.set_menu(true);
        m.save_run();
        complete(&mut m, Notice::Saved(2));
        assert!(writer(&m).run().sim.time > saved.run().sim.time);
    });
}

#[test]
fn t09_capture_reports_missing_busy_and_damaged_saves() {
    store("capture-errors", |parent| {
        let dir = parent.join("missing");
        let load_error = || Mission::capture_saved(&dir).err().unwrap();
        assert_eq!(load_error(), "No saved flight found");
        assert!(!dir.exists());

        let lock = CheckpointStore::open(&dir).unwrap();
        assert_eq!(load_error(), "Save in use by another session");
        drop(lock);
        fs::write(dir.join("1.kms"), b"KMS").unwrap();
        assert_eq!(load_error(), "Damaged or incompatible flight save");
    });
}

#[test]
fn t09_flight_cancel_errors_and_torn_generation() {
    store("failure", |dir| {
        let mut m = Mission::depart(&Editor::default(), Departure::Pad, true).unwrap();
        m.files.dir = Some(dir.into());
        m.set_menu(true);
        m.load_run();
        complete(&mut m, Notice::Error("No saved run found"));
        let lock = CheckpointStore::open(dir).unwrap();
        m.save_run();
        complete(&mut m, Notice::Error("Save in use by another session"));
        drop(lock);
        m.save_run();
        complete(&mut m, Notice::Saved(1));
        let original = writer(&m);
        m.set_menu(false);
        m.command(Command::Stage);
        wait(&mut m, |m| m.run.sim.time > 0.);
        m.set_menu(true);
        m.save_run();
        complete(&mut m, Notice::Saved(2));
        let current = writer(&m);
        assert_ne!(current.run().sim.sample(), original.run().sim.sample());
        fs::write(dir.join("0.kms"), b"KMS").unwrap();
        // Resuming after starting a load invalidates
        // the receiver, even if another pause follows immediately.
        let menu = draw(&mut m, &test_input());
        m.load_run();
        draw(&mut m, &click(&menu, "CLOSE MENU    ESC"));
        assert!(!m.menu);
        m.set_menu(true);
        assert_eq!(m.files.notice, Notice::Ready);
        wait(&mut m, |m| m.run.suspended);
        assert_eq!(m.run.sim.status, Status::Flying);
        // A cancellation can race a read. Wait for its advisory lock.
        let start = Instant::now();
        loop {
            m.load_run();
            wait(&mut m, |m| !m.files.notice.busy());
            if m.files.notice != Notice::Error("Save in use by another session") {
                break;
            }
            assert!(start.elapsed() < TIMEOUT);
        }
        assert_eq!(m.files.notice, Notice::Loaded(1));
        assert_eq!(m.run.sim.status, Status::Pad);
        assert!(writer(&m).snapshot().unwrap() == original.snapshot().unwrap());
        fs::write(dir.join("1.kms"), b"short").unwrap();
        m.load_run();
        complete(&mut m, Notice::Error("Damaged or incompatible save"));
        assert!(writer(&m).snapshot().unwrap() == original.snapshot().unwrap());
        m.set_menu(false);
        m.command(Command::Stage);
        wait(&mut m, |m| m.run.sim.time > 0.);
    });
}

#[test]
fn t09_cancel_load_stays_paused_and_discards_late_replacement() {
    store("cancel-paused", |dir| {
        let mut m = Mission::depart(&Editor::default(), Departure::Pad, true).unwrap();
        m.files.dir = Some(dir.into());
        m.set_menu(true);
        m.save_run();
        complete(&mut m, Notice::Saved(1));

        // Saving keeps the progress message, but never offers Cancel.
        let send = m.files.delayed_result(Notice::Saving);
        let saving = draw(&mut m, &test_input());
        assert!(
            saving.texts[..saving.active_labels]
                .iter()
                .any(|t| t.text == "SAVING FLIGHT")
        );
        assert!(
            !saving.texts[..saving.active_labels]
                .iter()
                .any(|t| t.text == "CANCEL LOAD")
        );
        assert!(send.send(Ok(Change::Saved(1))).is_ok());
        complete(&mut m, Notice::Saved(1));

        // The saved pad flight is now different from the paused live flight.
        m.set_menu(false);
        m.command(Command::Stage);
        wait(&mut m, |m| m.run.sim.time > 0.);
        m.set_menu(true);
        wait(&mut m, |m| m.run.suspended);
        let live = writer(&m);
        let before = m.run.sim.sample();
        let (generation, saved, _) = save::load(dir).unwrap();
        assert_ne!(live.run().sim.sample(), saved.run().sim.sample());
        // Exercise both orderings of completion and the click. In the
        // same frame the click must still reach the displayed Cancel button.
        for already_sent in [false, true] {
            let (_, saved, display) = save::load(dir).unwrap();
            let replacement = Mission::restored(saved, display, false).unwrap();
            let result = Ok(Change::Replace(generation, Box::new(replacement)));
            let send = m.files.delayed_result(Notice::Loading);
            let menu = draw(&mut m, &test_input());
            let cancel = click(&menu, "CANCEL LOAD");
            if already_sent {
                assert!(send.send(result).is_ok());
                draw(&mut m, &cancel);
            } else {
                draw(&mut m, &cancel);
                assert!(send.send(result).is_err());
            }
            assert!(m.menu && m.run.suspended);
            assert_eq!(m.files.notice, Notice::Ready);
            assert_eq!(m.run.sim.sample(), before);
            assert!(writer(&m).snapshot().unwrap() == live.snapshot().unwrap());
        }
        let menu = draw(&mut m, &test_input());
        draw(&mut m, &click(&menu, "LOAD FLIGHT"));
        complete(&mut m, Notice::Loaded(1));
        assert!(m.menu && m.run.suspended);
        assert!(writer(&m).snapshot().unwrap() == saved.snapshot().unwrap());
        assert_eq!(m.run.sim.status, Status::Pad);
    });
}

#[test]
fn t09_parked_flight_restores_the_fractional_warp_stop() {
    store("warp", |dir| {
        let mut e = Editor::default();
        e.load_jets();
        let mut m = Mission::depart(&e, Departure::Orbit(Body::Earth), true).unwrap();
        m.files.dir = Some(dir.into());
        let end = 12.34567;
        m.command(Command::Map(MapAction::Warp(end)));
        wait(&mut m, |m| m.run.warp() == Warp::AtNode);
        m.set_menu(true);
        for key in [b'S', b'L'] {
            let mut input = test_input();
            input.hits[key as usize] = 1;
            draw(&mut m, &input);
            assert_eq!(m.files.notice, Notice::Ready);
        }
        let menu = draw(&mut m, &test_input());
        draw(&mut m, &click(&menu, "SAVE FLIGHT"));
        complete(&mut m, Notice::Saved(1));
        draw(&mut m, &click(&menu, "LOAD FLIGHT"));
        complete(&mut m, Notice::Loaded(1));
        m.set_menu(false);
        wait(&mut m, |m| !m.run.suspended);
        assert!(m.run.paused());
        assert_eq!(m.run.sim.time, end);
        assert_eq!(m.run.warp(), Warp::AtNode);
        m.space();
        wait(&mut m, |m| m.run.sim.time > end);
    });
}

/// Exercise actual command queues and private workers. Count the time on
/// the caller separately from file sync, deserialization and scheduling.
#[test]
#[ignore = "release timing and resident memory, run in isolation"]
fn t09_live_flight_reloads() {
    store("timing", |dir| {
        let sources = [
            (
                "impact",
                &include_bytes!("../benchmarks/mission/impact.kmr")[..],
            ),
            (
                "avoid",
                &include_bytes!("../benchmarks/mission/avoid.kmr")[..],
            ),
            (
                "moon",
                &include_bytes!("../benchmarks/mission/lune.kmr")[..],
            ),
        ];
        let mut m = Mission::depart(&Editor::default(), Departure::Pad, true).unwrap();
        m.files.dir = Some(dir.into());
        m.set_menu(true);
        wait(&mut m, |m| m.run.suspended);
        let count = std::env::var("ASTRAL_EXPLORERS_RELOADS")
            .map(|s| s.parse().unwrap())
            .unwrap_or(100);
        assert!((1..=10_000).contains(&count));
        let mut samples = Vec::new();
        eprintln!("initial_rss={}", platform::resident_bytes());
        for (scene, source) in sources {
            let mut s = Recording::decode(source).unwrap().resume().unwrap();
            s.command(Command::Suspend(true));
            let s = s.checkpoint();
            let view = Mission::from_run(s.run().clone());
            let displayed = save::Display::capture(&view);
            let bytes = save::encode(&s, &displayed).unwrap();
            let mut generation = save::publish(dir, &s, &displayed).unwrap();
            for i in 0..count {
                for op in ["load", "save"] {
                    let begin = Instant::now();
                    if op == "save" {
                        m.save_run();
                        generation += 1;
                    } else {
                        m.load_run();
                    }
                    let request = begin.elapsed();
                    let publish = loop {
                        let before = Instant::now();
                        m.poll_files();
                        if !m.files.notice.busy() {
                            break before.elapsed();
                        }
                        assert!(begin.elapsed() < Duration::from_secs(120));
                        thread::yield_now();
                    };
                    let elapsed = begin.elapsed();
                    assert_eq!(
                        m.files.notice,
                        if op == "save" {
                            Notice::Saved(generation)
                        } else {
                            Notice::Loaded(generation)
                        }
                    );
                    let current = writer(&m);
                    assert_eq!(current.run().sim.sample(), s.run().sim.sample());
                    assert_eq!(m.run.sim.sample(), s.run().sim.sample());
                    assert_eq!(
                        current.run().sim.collision_count,
                        s.run().sim.collision_count
                    );
                    assert_eq!(current.run().sim.last_collision, s.run().sim.last_collision);
                    assert!(current.run().sim.collision_starts().is_empty());
                    let actual = save::encode(&current, &save::Display::capture(&m)).unwrap();
                    assert_eq!(actual, bytes);
                    samples.push((
                        scene,
                        i,
                        op,
                        request,
                        publish,
                        elapsed,
                        platform::resident_bytes(),
                        bytes.len(),
                    ));
                }
            }
        }
        println!("\nscene,iteration,operation,request_ns,publish_ns,total_ns,rss,bytes");
        for (scene, i, op, request, publish, elapsed, rss, size) in samples {
            println!(
                "{scene},{i},{op},{},{},{},{rss},{size}",
                request.as_nanos(),
                publish.as_nanos(),
                elapsed.as_nanos()
            );
        }
    });
}

#[test]
fn practice_restarts_the_selected_scenario_and_keeps_its_own_save_slot() {
    let bay = Editor::default();
    let mut pilot = Editor::default();
    pilot.load_jets();
    let mut slots = std::collections::HashSet::new();
    let mut world = World::default();
    for (departure, approach) in [
        (Departure::Splash, Approach::Closing),
        (Departure::Meteors, Approach::Closing),
        (Departure::Asteroids, Approach::Closing),
        (Departure::Rendezvous, Approach::Closing),
        (Departure::Rendezvous, Approach::Dock),
        (Departure::Rendezvous, Approach::Station),
    ] {
        pilot.set_approach(approach);
        let mut flight = Mission::depart(&pilot, departure, false).unwrap();
        assert!(flight.in_scenario());
        let slot = flight.files.dir.clone().unwrap();
        assert!(slots.insert(slot.clone()));
        assert!(
            slot.starts_with(
                Mission::new(&bay)
                    .unwrap()
                    .files
                    .dir
                    .unwrap()
                    .join("scenarios")
            )
        );
        let initial = flight.run.sim.sample();
        let target = flight.run.sim.target().map(|t| t.sample());
        flight.advance(0.2);
        flight.set_menu(true);
        assert!(world.park(&flight).is_err());
        assert!(world.parked.is_none());
        let frame = draw(&mut flight, &test_input());
        assert!(frame.texts.iter().any(|t| t.text == "RESTART SCENARIO"));
        assert!(
            !frame
                .texts
                .iter()
                .any(|t| matches!(t.text.as_str(), "RESET WORLD" | "RETURN TO SPACE CENTER"))
        );
        for _ in 0..2 {
            flight = flight.retry(&bay).unwrap();
            assert_eq!(flight.files.dir.as_ref(), Some(&slot));
            assert_eq!(flight.run.sim.sample(), initial);
            assert_eq!(flight.run.sim.target().map(|t| t.sample()), target);
            assert!(flight.in_scenario());
        }
    }
}

#[test]
fn saturn_strike_capture_and_replay_stop_on_the_requested_control_tick() {
    use astral_explorers::{
        craft::Craft,
        recording::{Start, StrikeSpeed},
    };
    for (speed, tick) in [(StrikeSpeed::Mps500, 21), (StrikeSpeed::Mps250, 41)] {
        let mut session = Session::recorded(Craft::lunar(), Start::SaturnStrike(speed)).unwrap();
        session.command(Command::Pause);
        for _ in 0..tick {
            session.tick();
        }
        let tape = Recording::decode(&session.recording().unwrap().encode().unwrap()).unwrap();
        let (mut replay, _) = Mission::replay_at(&tape, tick).unwrap();
        let mut capture = Mission::capture_strike(speed, tick).unwrap();
        assert!(capture.run.paused() && !capture.run.suspended);
        assert_eq!(capture.run.sim.time, session.run().sim.time);
        assert_eq!(
            capture.run.sim.collision_count,
            session.run().sim.collision_count
        );
        assert!(capture.run.sim.collision_count > 0);
        assert_eq!(capture.run.sim.sample(), replay.run.sim.sample());
        let mut still = test_input();
        still.dt = 0.;
        draw(&mut capture, &still);
        draw(&mut replay, &still);
        assert!(capture.camera.distance > 200.);
        assert_eq!(capture.camera.distance, replay.camera.distance);
        capture.start_live();
        capture.set_menu(true);
        wait(&mut capture, |m| m.run.suspended);
        let saved = writer(&capture);
        assert_eq!(saved.vessels().len(), 2);
        assert!(saved.practice_craft().is_some());
        assert!(Session::from_snapshot(&saved.snapshot().unwrap()).is_ok());
    }
}

#[test]
fn saturn_strike_live_writer_keeps_both_ships_and_the_pause_across_save_load_restart() {
    use astral_explorers::{
        craft::Craft,
        recording::{Start, StrikeSpeed},
    };
    for speed in [StrikeSpeed::Mps500, StrikeSpeed::Mps250] {
        let slot = format!("saturn-{}", speed.metres_per_second());
        store(&slot, |dir| {
            let mut m = Mission::saturn_strike(speed, true).unwrap();
            assert!(
                m.files
                    .dir
                    .as_ref()
                    .unwrap()
                    .ends_with(format!("scenarios/{slot}"))
            );
            m.files.dir = Some(dir.into());
            let mut direct = Session::recorded(Craft::lunar(), Start::SaturnStrike(speed)).unwrap();
            let initial = m.run.sim.sample();
            for generation in [1, 2] {
                draw(&mut m, &test_input());
                assert!(m.run.paused());
                assert!(m.camera.distance > 200.);
                m.set_menu(true);
                m.save_run();
                complete(&mut m, Notice::Saved(generation));
                assert!(World::default().park(&m).is_err());
                let saved = writer(&m);
                let bytes = saved.snapshot().unwrap();
                assert_eq!(saved.vessels().len(), 2);
                assert_eq!(saved.run().sim.ships().count(), 2);
                assert_eq!(saved.vessels()[1].name, "Saturn V - deck");
                assert!(saved.run().sim.live_target().is_none());
                direct.command(Command::Suspend(true));
                let replay = Recording::decode(&direct.recording().unwrap().encode().unwrap())
                    .unwrap()
                    .resume()
                    .unwrap();
                // KMR replays the launch inputs. Only the live roster has
                // random appearance seeds. Check the remaining fields before
                // comparing full checkpoints with those same pilots.
                let origin = m.origin.as_ref().unwrap();
                for control in [&direct, &replay] {
                    assert_eq!(origin.practice_craft(), control.practice_craft());
                    assert_eq!(origin.vessels().len(), control.vessels().len());
                    for (a, b) in origin.vessels().iter().zip(control.vessels()) {
                        assert_eq!(a.name, b.name);
                        assert_eq!(a.launched, b.launched);
                    }
                    let expected = origin.preview(control.checkpoint().run().clone());
                    assert!(bytes == expected.snapshot().unwrap());
                }
                let skin = m.pilot_skin;
                m.load_run();
                complete(&mut m, Notice::Loaded(generation));
                assert!(bytes == writer(&m).snapshot().unwrap());
                let mut retry = m.retry(&Editor::default()).unwrap();
                assert_eq!(m.pilot_skin, skin);
                assert_eq!(retry.pilot_skin, skin);
                assert!(retry.in_scenario() && retry.run.paused() && !retry.run.suspended);
                assert_eq!(retry.run.sim.sample(), m.run.sim.sample());
                retry.set_menu(true);
                wait(&mut retry, |m| m.run.suspended);
                assert!(bytes == writer(&retry).snapshot().unwrap());

                m.set_menu(false);
                wait(&mut m, |m| !m.run.suspended);
                direct.command(Command::Suspend(false));
                assert!(m.run.paused() && m.run.timing.steps == 0);
                if generation == 1 {
                    assert_eq!(m.run.sim.sample(), initial);
                    m.toggle_pause();
                    wait(&mut m, |m| m.run.timing.steps >= 3);
                    m.toggle_pause();
                    wait(&mut m, |m| m.run.paused());
                    direct.command(Command::Pause);
                    for _ in 0..m.run.timing.steps {
                        direct.tick();
                    }
                    direct.command(Command::Pause);
                    assert!(m.run.sim.collision_count > 0);
                    assert_eq!(direct.run().sim.time, m.run.sim.time);
                }
            }
        });
    }
}

#[test]
fn orbital_scenario_saves_remain_separate_from_orbital_fleet_launches() {
    store("orbit-practice", |dir| {
        let mut pilot = Editor::default();
        pilot.load_jets();
        let mut world = World::default();
        let mut practice = Mission::practice_orbit(&pilot, Body::Titan, true).unwrap();
        let manual = practice.files.dir.as_ref().unwrap().clone();
        assert!(manual.ends_with("scenarios/orbit"));
        practice.files.dir = Some(dir.into());
        practice.set_menu(true);
        practice.save_run();
        complete(&mut practice, Notice::Saved(1));
        let saved = writer(&practice);
        assert!(saved.practice_craft().is_some());
        practice.load_run();
        complete(&mut practice, Notice::Loaded(1));
        assert!(practice.in_scenario());
        assert_eq!(practice.run.sim.body, Body::Titan);
        assert!(world.park(&practice).is_err());
        let mut fleet = world
            .depart(&pilot, Departure::Orbit(Body::Titan), false)
            .unwrap();
        assert_ne!(fleet.files.dir.as_ref(), Some(&manual));
        fleet.set_menu(true);
        world.park(&fleet).unwrap();
        assert_eq!(world.parked.as_ref().unwrap().vessels().len(), 1);
    });
}

#[test]
fn lunar_impact_live_save_replay_retry_and_regular_lunar_orbit() {
    use astral_explorers::recording::{LunarApproach, Start};

    let editor = &mut Editor::default();
    editor.replace(LunarApproach::craft());
    for (angle, slot) in [
        (Some(LunarApproach::Vertical), "lunar-vertical"),
        (Some(LunarApproach::Angled), "lunar-angled"),
        (None, "orbit"),
    ] {
        store(slot, |dir| {
            let mut m = if let Some(a) = angle {
                Mission::lunar_impact(a, true).unwrap()
            } else {
                let mut flight = Mission::practice_orbit(editor, Body::Moon, true).unwrap();
                flight.toggle_pause();
                wait(&mut flight, |m| m.run.paused());
                flight
            };
            assert!(
                m.files
                    .dir
                    .as_ref()
                    .unwrap()
                    .ends_with(format!("scenarios/{slot}"))
            );
            let opening = m.run.sim.sample();
            m.files.dir = Some(dir.into());
            let check = |m: &Mission| {
                let f = &m.run.sim;
                let offset = m.camera.lunar_site(f);
                if angle.is_some() {
                    let up = Vec3::Y.rotated(Vec3::Z, -f.body.angular_speed() * f.time);
                    let ground = f.pos - f.body.position(f.time) + offset.unwrap();
                    let baseline = Terrain::default().height(f.body, up, f.time);
                    assert!((ground - up * (f.body.radius() + baseline)).len() < 1e-6);
                } else {
                    assert!(offset.is_none());
                }
            };
            check(&m);
            check(&m.retry(editor).unwrap());
            if let Some(a) = angle {
                let mut pressed = test_input();
                pressed.hits[b'7' as usize] = 1;
                for tick in 1..=4 {
                    draw(&mut m, &pressed);
                    wait(&mut m, |m| m.run.timing.steps == tick);
                }
                assert!(!m.run.sim.has_control());
                draw(&mut m, &test_input());
                assert!(m.run.sim.terrain().revision() > 0);
                assert_eq!(m.retry(editor).unwrap().run.sim.sample(), opening);
                let mut recorded =
                    Session::recorded(LunarApproach::craft(), Start::LunarImpact(a)).unwrap();
                recorded.command(Command::Pause);
                for _ in 0..4 {
                    recorded.tick();
                }
                let (mut playback, _) =
                    Mission::replay_at(recorded.recording().unwrap(), 4).unwrap();
                let mut capture = Mission::lunar_impact(a, false)
                    .unwrap()
                    .capture_impact(4)
                    .unwrap();
                for other in [&mut capture, &mut playback] {
                    check(other);
                    assert_eq!(other.run.sim.sample(), m.run.sim.sample());
                    draw(other, &test_input());
                    assert_eq!(other.camera.distance, m.camera.distance);
                }
            }
            m.set_menu(true);
            m.save_run();
            complete(&mut m, Notice::Saved(1));
            assert!(World::default().park(&m).is_err());
            let snapshot = writer(&m);
            assert_eq!(snapshot.lunar_approach(), angle);
            let before = snapshot.snapshot().unwrap();
            m.load_run();
            complete(&mut m, Notice::Loaded(1));
            check(&m);
            assert_eq!(writer(&m).lunar_approach(), angle);
            assert!(writer(&m).snapshot().unwrap() == before);
            let mut retry = m.retry(editor).unwrap();
            assert!(retry.run.paused() && !retry.run.suspended);
            assert_eq!(retry.run.sim.sample(), m.run.sim.sample());
            check(&retry);
            retry.set_menu(true);
            wait(&mut retry, |m| m.run.suspended);
            assert!(writer(&retry).snapshot().unwrap() == before);
            m.set_menu(false);
            wait(&mut m, |m| !m.run.suspended);
            if angle.is_some() {
                let mut next = (*snapshot).clone();
                next.command(Command::Suspend(false));
                next.command(Command::Pause);
                next.tick();
                next.command(Command::Pause);
                let mut pressed = test_input();
                pressed.hits[b'7' as usize] = 1;
                draw(&mut m, &pressed);
                wait(&mut m, |m| m.run.timing.steps == 1);
                check(&m);
                m.set_menu(true);
                next.command(Command::Suspend(true));
                assert!(writer(&m).snapshot().unwrap() == next.snapshot().unwrap());
            }
        });
    }
}

#[test]
fn moon_landing_has_its_own_save_and_restarts_at_the_loaded_instant() {
    store("moon-landing", |dir| {
        let mut m = Mission::moon_landing(true).unwrap();
        assert!(
            m.files
                .dir
                .as_ref()
                .unwrap()
                .ends_with("scenarios/moon-landing")
        );
        m.files.dir = Some(dir.into());
        let opening = m.run.sim.sample();
        m.toggle_pause();
        m.command(Command::Gear);
        wait(&mut m, |m| {
            m.run.timing.steps >= 3 && m.run.sim.gear().extending()
        });
        m.toggle_pause();
        wait(&mut m, |m| m.run.paused());
        m.set_menu(true);
        m.save_run();
        complete(&mut m, Notice::Saved(1));
        let saved = writer(&m);
        assert!(saved.run().sim.time > 0.);
        assert!(World::default().park(&m).is_err());
        let editor = Editor::default();
        let fresh = m.retry(&editor).unwrap();
        assert_eq!(fresh.run.sim.sample(), opening);
        assert!(fresh.run.paused());
        m.load_run();
        complete(&mut m, Notice::Loaded(1));
        assert!(m.in_scenario() && m.resumed);
        assert!(writer(&m).snapshot().unwrap() == saved.snapshot().unwrap());
        let retry = m.retry(&editor).unwrap();
        assert!(retry.run.paused() && !retry.run.suspended);
        assert_eq!(retry.files.dir.as_deref(), Some(dir));
        assert_eq!(retry.run.sim.sample(), saved.run().sim.sample());
        assert_eq!(retry.run.sim.gear(), saved.run().sim.gear());
    });
}

#[test]
fn moon_landing_can_be_flown_with_the_keyboard_alone() {
    use astral_explorers::flight::Gear;
    let mut m = Mission::moon_landing(false).unwrap();
    let mut previous = 0;
    // Draw the actual key transitions and advance the quiet intervals
    // without rendering. W pitches out the initial ten degrees.
    for (tick, key, pitch) in [
        (0, Some(b'P'), false),
        (60, None, true),
        (90, Some(b'G'), true),
        (172, None, false),
        (346, Some(b'Z'), false),
        (766, Some(b'X'), false),
    ] {
        m.advance(f64::from(tick - previous) / 60.);
        previous = tick;
        let mut i = test_input();
        i.dt = 0.;
        i.keys[b'W' as usize] = pitch as u8;
        if let Some(key) = key {
            i.hits[key as usize] = 1;
        }
        draw(&mut m, &i);
    }
    m.advance(6.);
    let f = &m.run.sim;
    assert_eq!((f.status, f.gear()), (Status::Landed, Gear::Deployed));
    assert!(f.tilt() < 3. && f.touchdown_speed < 2. && !f.autopilot);
    assert_eq!(f.impact_damage(), [0; 4]);
}
