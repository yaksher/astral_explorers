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
