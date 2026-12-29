use super::*;

#[test]
fn saturn_strike_steps_follow_continuous_contact_and_resume() {
    use astral_explorers::recording::StrikeSpeed::{Mps250, Mps500};

    // One-based player requests. Benchmark row i is player request i + 1.
    for (speed, first_short, stop_time, fixed) in [
        (Mps500, 21_u32, 0.35034975371799548, &[33, 34][..]),
        (Mps250, 40, 0.67652014103076130, &[46, 102, 103][..]),
    ] {
        let mut inspected = Session::recorded(Craft::lunar(), Start::SaturnStrike(speed)).unwrap();
        let mut natural = inspected.clone();
        // Suspend clears steering, including the sign of zero yaw. Replay
        // the suspend sequence with and without a snapshot round-trip.
        let mut direct = inspected.clone();
        let mut reloaded = direct.clone();
        // Start the live writer with the same pilots as the replay control.
        let mut m = live(inspected.checkpoint());
        assert!(natural.run().can_step_paused());
        assert_eq!(m.run.sim.time, natural.run().sim.time);
        assert_eq!(m.run.sim.collision_count, 0);
        reached(&mut m, 0);
        assert_eq!(m.run.sim.time, 1. / 60.);
        let distance = m.camera.distance;
        let mut orbit = test_input();
        orbit.scroll = 1.;
        orbit.dt = 0.1;
        for _ in 0..3 {
            draw(&mut m, &orbit);
        }
        assert_ne!(distance, m.camera.distance);
        reached(&mut m, 0);
        natural.command(Command::Pause);
        for tick in 1..=181 {
            let before = natural.run().sim.time;
            let frame = draw(&mut m, &test_input());
            assert!(frame.texts.iter().any(|t| t.text == LABEL));
            let press = if tick == 1 {
                click(&frame, LABEL)
            } else {
                input()
            };
            draw(&mut m, &press);
            assert_eq!(m.run.sim.time, before);
            // Isolate the sign of neutral yaw on the final controllable
            // tick. At the crash, control is gone so Suspend cannot reset it.
            let yaw_probe = (speed == Mps500 && tick == first_short).then(|| {
                let mut probe = natural.run().clone();
                assert!(probe.sim.has_control());
                probe.sim.steer(0., 0., 0.);
                probe.tick();
                snapshot(&natural.preview(probe))
            });
            let stop = natural.tick();
            step(&mut inspected);
            step(&mut direct);
            step(&mut reloaded);
            let expected = snapshot(&direct);
            assert!(
                snapshot(&reloaded) == expected,
                "{speed:?} step {tick} after reload"
            );
            assert_eq!(
                direct.run().sim.collision_starts(),
                natural.run().sim.collision_starts()
            );
            // Reload below resets host timing counters after the first step.
            reached(&mut m, if tick == 1 { 1 } else { u64::from(tick - 1) });
            assert_eq!(m.run.sim.sample(), natural.run().sim.sample());
            assert_eq!(m.run.sim.last_collision, natural.run().sim.last_collision);
            assert_eq!(m.run.sim.collision_count, natural.run().sim.collision_count);
            assert_eq!(
                inspected.run().sim.collision_starts(),
                natural.run().sim.collision_starts()
            );
            let a = &m.run.sim;
            let b = &natural.run().sim;
            assert_eq!(a.parts_lost, b.parts_lost);
            assert_eq!(a.debris().len(), b.debris().len());
            assert_eq!(a.terrain().encode(), b.terrain().encode());
            assert_eq!(a.mass(), b.mass());
            let dt = natural.run().sim.time - before;
            if tick < first_short {
                assert!(
                    (dt - 1. / 60.).abs() < 1e-12,
                    "{speed:?} step {tick} dt={dt}"
                );
            }
            if tick == first_short {
                assert!(stop && dt > 0. && dt < 1. / 60.);
                assert_eq!(natural.run().sim.time, stop_time);
                eprintln!("{speed:?} interrupted at step {tick} dt={dt:.17}");
            }
            if tick <= 2 || tick.abs_diff(first_short) <= 1 || fixed.contains(&tick) || tick == 181
            {
                assert!(m.run.sim.collision_count > 0);
                verify_tape(&inspected, &natural, tick);
                let saved = checkpoint(&mut m);
                direct.command(Command::Suspend(true));
                reloaded.command(Command::Suspend(true));
                assert!(saved == expected, "{speed:?} step {tick} suspended writer");
                assert!(reloaded.checkpoint().snapshot().unwrap() == saved);
                let continuous = snapshot(&natural);
                if let Some(probe) = yaw_probe {
                    assert!(!m.run.sim.has_control());
                    assert!(probe == saved);
                    assert_eq!(continuous.len(), saved.len());
                    let offsets: Vec<_> = continuous
                        .iter()
                        .zip(&saved)
                        .enumerate()
                        .filter_map(|(i, (a, b))| (a != b).then_some(i))
                        .collect();
                    assert_eq!(offsets.len(), 1);
                    let end = offsets[0] + 1;
                    assert_eq!(&continuous[end - 8..end], &0_f64.to_le_bytes());
                    assert_eq!(&saved[end - 8..end], &(-0_f64).to_le_bytes());
                    eprintln!("neutral yaw sign at KSS offset {}", end - 1);
                } else {
                    assert!(continuous == saved, "{speed:?} at {tick} continuous");
                }
                if tick == 1 {
                    reloaded = Session::from_snapshot(&expected).unwrap();
                    m = live(Session::from_snapshot(&saved).unwrap());
                    reached(&mut m, 0);
                } else {
                    m.command(Command::Suspend(false));
                    wait(&mut m, |r| !r.suspended);
                    assert!(m.run.can_step_paused());
                }
                direct.command(Command::Suspend(false));
                reloaded.command(Command::Suspend(false));
            }
        }
        // Resume the actual writer and stop at its observed publication.
        let last = m.run.timing.steps;
        m.toggle_pause();
        direct.command(Command::Pause);
        wait(&mut m, |r| r.timing.steps > last);
        let saved = checkpoint(&mut m);
        let advanced = m.run.timing.steps - last;
        for _ in 0..advanced {
            natural.tick();
            direct.tick();
        }
        assert_eq!(m.run.sim.sample(), natural.run().sim.sample());
        direct.command(Command::Suspend(true));
        assert!(saved == direct.checkpoint().snapshot().unwrap());
    }
}
