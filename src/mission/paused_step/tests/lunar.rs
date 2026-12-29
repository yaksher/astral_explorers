use super::*;
use astral_explorers::{
    flight::{Flight, LunarApproach},
    pilot::Warp,
};
use std::{fs, path::PathBuf};

fn flight_bytes(f: &Flight) -> Vec<u8> {
    bincode::serialize(f).unwrap()
}

#[test]
fn lunar_impact_steps_follow_the_frozen_ground_cases() {
    for (angle, name, first) in [
        (
            LunarApproach::Vertical,
            "ground-normal",
            0.004531606141816321,
        ),
        (
            LunarApproach::Angled,
            "ground-oblique",
            0.0022475961891135353,
        ),
    ] {
        // Optional independent exports from the unchanged fast_ground test.
        let reference = std::env::var_os("LUNAR_REFERENCE").map(|d| PathBuf::from(d).join(name));
        let mut inspected =
            Session::recorded(LunarApproach::craft(), Start::LunarImpact(angle)).unwrap();
        let mut natural = inspected.clone();
        // Start the live writer with the same pilots as the replay control.
        let mut m = live(inspected.checkpoint());
        reached(&mut m, 0);
        assert_eq!(m.run.warp(), Warp::REALTIME);
        assert!(m.run.can_step_paused());
        natural.command(Command::Pause);
        for tick in 1..=8_u32 {
            let start = natural.run().sim.time;
            let frame = draw(&mut m, &test_input());
            assert!(frame.texts.iter().any(|t| t.text == LABEL));
            let mut toggle = test_input();
            toggle.hits[b'8' as usize] = 1;
            draw(&mut m, &toggle);
            assert!(m.hide_flashes);
            draw(&mut m, &toggle);
            assert!(!m.hide_flashes);
            assert_eq!(m.run.sim.time, start);
            let press = if tick == 2 {
                click(&frame, LABEL)
            } else {
                input()
            };
            draw(&mut m, &press);
            reached(&mut m, u64::from(tick));
            let stopped = natural.tick();
            step(&mut inspected);
            let f = &natural.run().sim;
            assert_eq!(f.status, Status::Crashed);
            assert!(!f.has_control());
            if tick == 1 {
                assert!(stopped);
                assert_eq!(f.time, first);
            }
            assert!(f.time > start && !f.encounters.limited);
            let total = f.mass() + f.debris().iter().map(|d| d.mass()).sum::<f64>();
            assert_eq!(total, 1050.);
            let stats = f.encounters;
            let row = format!(
                "{name},{tick},{start},{},{},{stopped},{:?},{},{},{total},{},{},{},{},{},{}",
                start + 1. / 60.,
                f.time,
                f.status,
                f.terrain().revision(),
                f.debris().len(),
                stats.batches,
                stats.trials,
                stats.casts,
                stats.refinements,
                stats.candidates,
                stats.limited
            );
            eprintln!("{row}");
            let expected = if tick <= 4
                && let Some(dir) = &reference
            {
                let csv = fs::read_to_string(dir.join("ticks.csv")).unwrap();
                assert_eq!(csv.lines().nth(tick as usize).unwrap(), row);
                fs::read(dir.join(format!("tick-{tick}.bin"))).unwrap()
            } else {
                flight_bytes(f)
            };
            let bytes = inspected.recording().unwrap().encode().unwrap();
            let tape = Recording::decode(&bytes).unwrap();
            assert_eq!(tape.ticks(), tick);
            let replay = tape.resume().unwrap();
            assert_eq!(replay.lunar_approach(), Some(angle));
            for (label, state) in [
                ("continuous", f),
                ("step", &inspected.run().sim),
                ("live", &m.run.sim),
                ("KMR", &replay.run().sim),
            ] {
                let observed = flight_bytes(state);
                assert!(
                    observed == expected,
                    "{name} tick {tick} {label} mismatch at {:?}",
                    observed.iter().zip(&expected).position(|(a, b)| a != b)
                );
            }
            if tick == 4
                && let Some(dir) = std::env::var_os("LUNAR_OUTPUT")
            {
                fs::write(PathBuf::from(dir).join(format!("{name}.kmr")), bytes).unwrap();
            }
        }
        let saved = checkpoint(&mut m);
        assert!(saved == snapshot(&inspected));
        m.command(Command::Suspend(false));
        wait(&mut m, |r| !r.suspended);
        let mut play = test_input();
        play.hits[b'P' as usize] = 1;
        draw(&mut m, &play);
        wait(&mut m, |r| r.timing.steps > 8);
        let saved = checkpoint(&mut m);
        for _ in 8..m.run.timing.steps {
            natural.tick();
        }
        natural.command(Command::Suspend(true));
        assert!(saved == natural.checkpoint().snapshot().unwrap());
    }
}
