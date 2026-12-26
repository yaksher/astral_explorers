//! Compare the displayed position at a fixed replay budget with two
//! independent runs of the solver. Only the eventual host knows future
//! inputs. A fresh replay uses exactly the controls delivered so far.
use super::*;
use crate::flight::Vec3;

const LOCAL: usize = 1;
const TRANSIT: usize = 30;
const LEAD: usize = 2 * TRANSIT + 2;

type Positions = [Vec3; PILOTS];

fn positions(game: &Session) -> Positions {
    std::array::from_fn(|pilot| game.world().ship(game.seats[pilot].ship).unwrap().pos)
}

fn yaw(frame: usize, pilot: usize, turns: bool) -> i8 {
    if !turns {
        return ((frame * 11) % 95) as i8 - 47;
    }
    // Enter a turn, hold it, ease out, release the stick, then turn
    // the other way. Pilots change direction at different times.
    let t = frame + 17 * pilot;
    let travel = match t % 180 {
        i @ 0..45 => 2 * i,
        45..90 => 90,
        i @ 90..135 => 2 * (135 - i),
        _ => 0,
    } as i8;
    if t % 360 < 180 { travel } else { -travel }
}

struct Trace {
    start: Session,
    commands: Vec<Vec<Scheduled>>,
    committed: Vec<(Positions, u64)>,
}

impl Trace {
    fn new(polls: usize, turns: bool) -> Self {
        let craft = Craft::docking_trainer();
        let mut game = Session::new(&craft, Site::Orbit).unwrap();
        for _ in 1..PILOTS {
            game.join(&craft, Site::Orbit).unwrap();
        }
        assert!(game.submit(
            LOCAL,
            Order {
                seen: game.brief(LOCAL).unwrap().seen,
                sequence: 1,
                input: Input::Flight(Command::Sas),
            }
        ));
        let start = game.clone();
        let mut committed = vec![(positions(&game), game.world().collision_count)];
        let mut commands = vec![Vec::new(); polls + LEAD];
        for (tick, inputs) in commands.iter_mut().enumerate() {
            if let Some(frame) = tick.checked_sub(LEAD) {
                for pilot in 1..PILOTS {
                    let mut push = |command| {
                        // The trainer keeps its original controls across
                        // impacts. Stick and throttle do not depend on votes.
                        let order = Order {
                            seen: Stamp {
                                tick: tick as u64,
                                ..start.brief(pilot).unwrap().seen
                            },
                            sequence: game.seats[pilot].sequence + 1,
                            input: Input::Flight(command),
                        };
                        assert!(game.submit(pilot, order.clone()));
                        inputs.push(Scheduled {
                            tick: tick as u64,
                            pilot,
                            order,
                        });
                    };
                    if frame.is_multiple_of(60) {
                        push(Command::Throttle(if frame.is_multiple_of(120) {
                            0.25
                        } else {
                            0.
                        }));
                    }
                    push(Command::Sticks(Sticks {
                        analog: [yaw(frame, pilot, turns), 0],
                        ..Sticks::default()
                    }));
                }
            }
            game.advance();
            committed.push((positions(&game), game.world().collision_count));
        }
        Self {
            start,
            commands,
            committed,
        }
    }

    fn step(&self, game: &mut Session, remote_through: Option<usize>) {
        for input in &self.commands[game.tick() as usize] {
            if input.pilot == LOCAL || remote_through.is_none_or(|t| input.tick as usize <= t) {
                // Only the authoritative trace guarantees acceptance.
                // A speculative contact can change who controls a hull.
                let applied = game.submit(input.pilot, input.order.clone());
                assert!(remote_through.is_some() || applied);
            }
        }
        game.advance();
    }

    fn run(&self, direct: bool, budget: u64) {
        let trace = std::env::var_os("ASTRAL_LAN_TRACE").is_some();
        let mut game = self.start.clone();
        let mut branch = Prediction::default();
        branch.confirm(0, checkpoint::digest(&game));
        branch.advance_while(&game, LEAD as u64, |_| true);
        let mut last = LEAD;
        let mut holds = 0;
        let mut backwards = 0;
        let mut contacts = 0;
        let mut clear_error: f64 = 0.;
        let mut lag = 0;
        let mut stale_burns = 0;
        let mut shown_errors = Vec::new();
        let mut fresh_errors = Vec::new();
        let mut stale_errors = Vec::new();
        let mut local_error: f64 = 0.;
        let end = self.commands.len();
        for poll in 0..end {
            let now = poll + LEAD;
            let mut deliver = |age: usize, local: bool, send: fn(&mut Prediction, Scheduled)| {
                if let Some(inputs) = self.commands.get(now - age) {
                    for input in inputs {
                        if (input.pilot == LOCAL) == local {
                            send(&mut branch, input.clone());
                        }
                    }
                }
            };
            deliver(0, true, Prediction::local);
            if direct {
                deliver(TRANSIT, false, Prediction::hint);
            }
            deliver(2 * TRANSIT, false, Prediction::relay);
            self.step(&mut game, None);
            let (digest, bytes) = checkpoint::fingerprint(&game);
            if let Some(image) = branch.confirm(game.tick(), digest) {
                assert!(checkpoint::encode(&image).unwrap() == checkpoint::encode(&game).unwrap());
                branch.recycle(image);
            } else {
                branch.verified(&game, bytes);
            }
            let target = (now + 1).min(end);
            branch.advance_while(&game, target as u64, |step| step < budget);
            let shown = branch.displayed(&game);
            let tick = shown.tick() as usize;
            assert!((poll + 1..=target).contains(&tick));
            if now >= end {
                continue;
            }
            backwards += usize::from(tick < last);
            lag = lag.max(target - tick);
            // Another input may have arrived while the cockpit was
            // holding this tick. Score all polls at every budget.
            holds += usize::from(tick == last);
            last = tick;
            let through = now - if direct { TRANSIT } else { 2 * TRANSIT };
            let mut fresh = game.clone();
            while fresh.tick() < shown.tick() {
                self.step(&mut fresh, Some(through));
            }
            assert_eq!(fresh.world().time, shown.world().time);
            let view = positions(shown);
            let reference = positions(&fresh);
            if budget >= LEAD as u64 {
                // A full rebuild fits inside this poll.
                assert_eq!(tick, target);
                assert_eq!(view, reference);
            }
            let (truth, impacts) = self.committed[tick];
            local_error = local_error.max((view[LOCAL] - truth[LOCAL]).len());
            let remote = |a: Positions, b: Positions| {
                (0..PILOTS)
                    .filter(|p| *p != LOCAL)
                    .map(|p| (a[p] - b[p]).len())
                    .fold(0., f64::max)
            };
            if [
                impacts,
                fresh.world().collision_count,
                shown.world().collision_count,
            ]
            .iter()
            .any(|&n| n != game.world().collision_count)
            {
                contacts += 1;
            } else {
                clear_error = clear_error.max(remote(view, truth));
            }
            let error = remote(view, truth);
            if trace {
                // Compare builds at an identical host boundary. A more
                // current cockpit often shows a different physical tick.
                eprintln!("VIEW,{direct},{budget},{poll},{target},{tick},{digest},{error:.9}");
            }
            shown_errors.push(error);
            fresh_errors.push(remote(reference, truth));
            stale_errors.push(remote(view, reference));
            stale_burns += usize::from((0..PILOTS).any(|p| {
                let throttle = |s: &Session| s.world().ship(s.seats[p].ship).unwrap().throttle;
                p != LOCAL && throttle(shown) != throttle(&fresh)
            }));
        }
        assert_eq!(positions(&game), self.committed[end].0);
        assert!(
            checkpoint::encode(branch.displayed(&game)).unwrap()
                == checkpoint::encode(&game).unwrap()
        );
        let summary = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            format!(
                "{:.6},{:.6}",
                v[(95 * v.len()).div_ceil(100) - 1],
                v.last().unwrap()
            )
        };
        eprintln!(
            "QUALITY,{direct},{budget},{},{holds},{lag},{backwards},{local_error:.6},{stale_burns},{contacts},{clear_error:.6},{},{},{}",
            shown_errors.len(),
            summary(shown_errors),
            summary(fresh_errors),
            summary(stale_errors)
        );
    }
}

#[test]
#[ignore = "release benchmark comparing bounded prediction with fresh replay"]
fn lan_prediction_quality() {
    let polls = std::env::var("ASTRAL_LAN_TICKS").map_or(600, |s| s.parse().unwrap());
    assert!(polls > 0);
    let turns = match std::env::var("ASTRAL_LAN_STEERING").as_deref() {
        Err(_) | Ok("stress") => false,
        Ok("turns") => true,
        Ok(value) => panic!("unknown steering profile {value}"),
    };
    let trace = Trace::new(polls, turns);
    for direct in [false, true] {
        for budget in [2, 3, 4, 5, 6, 8, 12, 24, 36, 64] {
            trace.run(direct, budget);
        }
    }
}

/// Exercise a long stream of controls without wall-clock scheduling noise.
/// The relay is ordered by the host. Earlier copies may be lost, duplicated,
/// retimed or refused. Several clocks can arrive before the next replay poll.
fn check_interrupted_delivery(seed: usize) {
    let lead = [6, 24, 44, 62, 78][seed % 5];
    let capacity = [2, 3, 8, 24, 80][(seed / 5 + 4 - seed % 5) % 5];
    let mut state = seed as u64 + 79065;
    let mut choose = |limit: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 32) as usize % limit
    };
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut host = Session::new(&craft, Site::Orbit).unwrap();
    host.join(&craft, Site::Orbit).unwrap();
    let mut prediction = Prediction::default();
    prediction.confirm(0, checkpoint::digest(&host));
    prediction.size_history(HISTORY_BYTES / capacity);
    prediction.advance_while(&host, lead as u64, |_| true);

    let count = 360 + lead;
    let mut commits = vec![vec![]; count];
    type Deliver = fn(&mut Prediction, Scheduled);
    let mut arrivals: Vec<Vec<(Deliver, Scheduled)>> = vec![vec![]; count];
    let refuse: Deliver = |p, s| p.reject(s.pilot, s.order.seen.lease, s.order.sequence);
    for (tick, accepted) in commits.iter_mut().enumerate().skip(lead) {
        for pilot in 0..2 {
            for axis in 0..2 {
                let command = match axis {
                    0 if choose(8) != 0 => continue,
                    0 => Command::Throttle([0., 0.25, 0.5][choose(3)]),
                    _ => Command::Sticks(Sticks {
                        yaw: choose(3) as i8 - 1,
                        ..Sticks::default()
                    }),
                };
                let order = Order {
                    seen: Stamp {
                        tick: (tick - lead) as u64,
                        ..host.brief(pilot).unwrap().seen
                    },
                    sequence: (tick * 2 + axis + 1) as u64,
                    input: Input::Flight(command),
                };
                let input = Scheduled {
                    pilot,
                    tick: tick as u64,
                    order,
                };
                let refused = choose(17) == 0;
                let relay = tick - choose(lead / 4);
                let mut preview = input.clone();
                if choose(10) == 0 {
                    preview.tick -= 2;
                }
                if pilot == 0 {
                    arrivals[tick - lead].push((Prediction::local, preview));
                } else if choose(4) != 0 {
                    let early = tick - lead / 3 - choose(lead / 3);
                    arrivals[early].push((Prediction::hint, preview.clone()));
                    if choose(3) == 0 {
                        arrivals[(tick + choose(5)).min(count - 1)]
                            .push((Prediction::hint, preview));
                    }
                }
                if refused {
                    arrivals[relay].push((refuse, input));
                } else {
                    arrivals[relay].push((Prediction::relay, input.clone()));
                    accepted.push(input);
                }
            }
        }
    }

    let mut last = lead as u64;
    for (poll, received) in arrivals.into_iter().enumerate() {
        for (deliver, input) in received {
            deliver(&mut prediction, input);
        }
        if choose(4) != 0 || poll + 1 == count {
            prediction.seal_inputs((poll + 1) as u64);
            while host.tick() as usize <= poll {
                for input in &commits[host.tick() as usize] {
                    assert!(host.submit(input.pilot, input.order.clone()));
                }
                host.advance();
                if let Some(image) = prediction.confirm(host.tick(), checkpoint::digest(&host)) {
                    assert!(
                        checkpoint::encode(&image).unwrap() == checkpoint::encode(&host).unwrap(),
                        "promoted a stale image at seed {seed}, poll {poll}"
                    );
                    prediction.recycle(image);
                }
                prediction.size_history(HISTORY_BYTES / capacity);
            }
        }
        let target = (poll + lead + 1).min(count) as u64;
        let budget = [0, 1, 2, 3, 4, 5, 8, 12, 24, 36, 64, 80][choose(12)];
        prediction.advance_while(&host, target, |step| step < budget);
        let shown = prediction.displayed(&host).tick();
        assert!(
            (host.tick().max(last)..=target).contains(&shown),
            "seed {seed}, poll {poll}, budget {budget}, display {last} → {shown}, target {target}"
        );
        last = shown;
    }
    assert!(
        checkpoint::encode(prediction.displayed(&host)).unwrap()
            == checkpoint::encode(&host).unwrap(),
        "failed to drain seed {seed}"
    );
}

#[test]
fn t10_interrupted_prediction_handles_reordering_and_bunched_clocks() {
    let trials = std::env::var("ASTRAL_LAN_TRIALS").map_or(5, |s| s.parse().unwrap());
    assert!(trials > 0);
    for seed in 0..trials {
        check_interrupted_delivery(seed);
    }
}
