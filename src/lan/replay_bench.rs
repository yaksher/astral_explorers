//! Matched-output comparison of the guest's complete control-tick work.
//! Use the same authoritative log and hint timing in both binaries. Socket
//! scheduling and per-poll budgets must not let a slower build skip frames.
use super::*;

fn orders(game: &Session, count: u64) -> Vec<Vec<Scheduled>> {
    (0..count)
        .map(|tick| {
            (1..game.seats.len())
                .filter_map(|pilot| {
                    let command = if tick.is_multiple_of(60) {
                        Command::Throttle(if tick.is_multiple_of(120) { 0.25 } else { 0. })
                    } else if (tick + pilot as u64).is_multiple_of(4) {
                        Command::Sticks(Sticks {
                            analog: [((tick * 11) % 95) as i8 - 47, 0],
                            ..Sticks::default()
                        })
                    } else {
                        return None;
                    };
                    let mut seen = game.brief(pilot).unwrap().seen;
                    seen.tick = tick;
                    Some(Scheduled {
                        pilot,
                        tick,
                        order: Order {
                            sequence: tick + 1,
                            seen,
                            input: Input::Flight(command),
                        },
                    })
                })
                .collect()
        })
        .collect()
}

fn trial(players: usize, ms: u64, direct: bool, n: u64) {
    let lag = (ms * 60).div_ceil(1000);
    let lead = 2 * lag + 2;
    let warmup = 120;
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut writer = Writer::new(&craft, Site::Orbit).unwrap();
    for pilot in 1..players {
        let mut hello = TAG.to_vec();
        hello.extend([pilot as u8; 16]);
        wire::craft(&mut hello, &craft, Site::Orbit);
        assert_eq!(writer.join(&hello).unwrap(), pilot);
    }
    writer.history.clear();
    let mut replay = Replay {
        game: Some(writer.game.clone()),
        cursor: writer.cursor,
        verified: true,
        ..Replay::default()
    };
    let inputs = orders(&writer.game, warmup + n + lead);
    let mut work = Work::default();
    let mut visible = u32::MAX;
    for tick in 0..warmup + n {
        if tick == warmup {
            work = Work::default();
        }
        for input in &inputs[tick as usize] {
            assert!(writer.submit(input.pilot, input.order.clone()).unwrap());
        }
        writer.game.advance();
        let clock = wire::Clock {
            tick: tick + 1,
            cursor: writer.cursor,
            digest: checkpoint::digest(&writer.game),
            ..Default::default()
        };
        clock.frame(&mut writer.history);
        let target = tick + lead;
        work.measure(|| {
            // P2 sees its own control immediately. Other guests' controls
            // arrive over TCP after two legs, optionally preceded by UDP.
            for transit in [0, lag, 2 * lag] {
                for input in &inputs[(target - 1 - transit) as usize] {
                    if (input.pilot == 1) == (transit == 0) && (transit != lag || direct) {
                        replay.prediction.hint(input.clone());
                    }
                }
            }
            let mut log = writer.history.as_slice();
            while !log.is_empty() {
                let size = u32::from_le_bytes(take(&mut log).unwrap()) as usize;
                assert!(replay.queue(&log[..size]));
                log = &log[size..];
                while !replay.apply(&mut 30, Instant::now()).unwrap() {}
            }
            let base = replay.game.as_ref().unwrap();
            while replay.prediction.view(base).tick() < target {
                replay.prediction.advance(base, target, Instant::now());
            }
        });
        writer.history.clear();
        assert!(replay.verified);
        assert_eq!(replay.cursor, writer.cursor);
        let base = replay.game.as_ref().unwrap();
        assert!(checkpoint::encode(base).unwrap() == checkpoint::encode(&writer.game).unwrap());
        let view = replay.prediction.view(base);
        assert_eq!(view.tick(), target);
        visible =
            crate::checkpoint::checksum_update(visible, &checkpoint::digest(view).to_le_bytes());
    }
    eprintln!(
        "REPLAY,{players},{ms},{direct},{visible},{}",
        work.comparison()
    );
}

// A mismatch in a combined forecast checksum does not identify the first
// differing simulation boundary. Compare these rows from the two builds
// before involving prediction, socket scheduling or checkpoint repair.
#[test]
#[ignore = "write a cross-build flight trace"]
fn lan_checkpoint_trace() {
    let n = std::env::var("ASTRAL_LAN_TICKS").map_or(3000, |s| s.parse::<u64>().unwrap());
    assert!(n > 0);
    for (name, craft) in [
        ("small", Craft::decode("KSP7 0 AaBaDa").unwrap()),
        ("trainer", Craft::docking_trainer()),
        ("default", Craft::default()),
    ] {
        for pilots in 2..=PILOTS {
            let mut game = Session::new(&craft, Site::Orbit).unwrap();
            for _ in 1..pilots {
                game.join(&craft, Site::Orbit).unwrap();
            }
            let emit = |game: &Session| {
                let (digest, bytes) = checkpoint::fingerprint(game);
                eprintln!("COMMIT,{name},{pilots},{},{digest},{bytes}", game.tick());
            };
            emit(&game);
            for inputs in orders(&game, n) {
                for mut sample in inputs {
                    sample.order.seen = game.brief(sample.pilot).unwrap().seen;
                    assert!(game.submit(sample.pilot, sample.order));
                }
                game.advance();
                emit(&game);
            }
            assert_eq!(game.tick(), n);
        }
    }
}

#[test]
#[ignore = "release benchmark of matched control ticks"]
fn lan_replay_matrix() {
    let n = std::env::var("ASTRAL_LAN_TICKS").map_or(360, |s| s.parse::<u64>().unwrap());
    for (players, direct) in [(2, false), (4, false), (4, true)] {
        for ms in [20, 80, 180, 500] {
            trial(players, ms, direct, n);
        }
    }
}
