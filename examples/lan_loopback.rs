//! Optional four-process T10 check. The same executable runs the host
//! and three independent guests on an ephemeral loopback port.
//! cargo run --frozen --no-default-features --release --example lan_loopback
//! Pass --guest-bin PATH to run the three guests from a second build.
//! Set ASTRAL_LAN_STEER_TICKS to run sustained manual flight instead of warp.
use astral_explorers::{
    craft::Craft,
    flight::Site,
    pilot::{
        Command, Sticks, WarpMode,
        multiplayer::{
            Brief, Input, Order, PILOTS, Session,
            lan::{Guest, Host, Ticket},
        },
    },
};
use std::{
    env, io,
    net::SocketAddr,
    process::{Command as Process, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Summary {
    pilot: usize, // one-based as displayed by the game
    tick: u64,
    rate: f64,
}

impl Summary {
    fn verified(s: &Session, b: Brief) -> Self {
        Self {
            pilot: b.pilot + 1,
            tick: s.tick(),
            rate: b.rate,
        }
    }

    fn line(self) -> String {
        format!("FINAL P{} {} {}", self.pilot, self.tick, self.rate)
    }
}

fn invalid(why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

// Each guest prints readiness separately, but must emit exactly one
// final report. The coordinator validates these reports independently
// of the process exit statuses.
fn summary(output: &str) -> io::Result<Summary> {
    let mut found = None;
    for line in output.lines() {
        let mut fields = line.split_whitespace();
        if fields.next() != Some("FINAL") {
            continue;
        }
        let pilot = fields
            .next()
            .and_then(|s| s.strip_prefix('P'))
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|p| (1..=PILOTS).contains(p))
            .ok_or_else(|| invalid("Invalid final pilot ID"))?;
        let tick = fields
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or_else(|| invalid("Invalid final tick"))?;
        let rate = fields
            .next()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|r| r.is_finite())
            .ok_or_else(|| invalid("Invalid final warp rate"))?;
        if fields.next().is_some() || found.is_some() {
            return Err(invalid("Extra final summary data"));
        }
        found = Some(Summary { pilot, tick, rate });
    }
    found.ok_or_else(|| invalid("Missing final pilot summary"))
}

fn agree(reports: &[Summary], expected_rate: f64) -> io::Result<u64> {
    if reports.len() != PILOTS {
        return Err(invalid("Missing or extra pilot summaries"));
    }
    let tick = reports[0].tick;
    let mut seen = [false; PILOTS];
    for report in reports {
        let Some(index) = report.pilot.checked_sub(1).filter(|&i| i < PILOTS) else {
            return Err(invalid("Invalid final pilot ID"));
        };
        if std::mem::replace(&mut seen[index], true) {
            return Err(invalid("Duplicate final pilot ID"));
        }
        if report.tick != tick {
            return Err(invalid("Final pilot ticks disagree"));
        }
        if report.rate != expected_rate {
            return Err(invalid("Unexpected final pilot warp rate"));
        }
    }
    if seen.iter().any(|v| !v) {
        return Err(invalid("Missing final pilot ID"));
    }
    Ok(tick)
}

fn order(b: Brief, sequence: u64, cmd: Command) -> Order {
    Order {
        seen: b.seen,
        sequence,
        input: Input::Flight(cmd),
    }
}

fn tick(start: Instant, ticks: u64) {
    assert!(
        start.elapsed() < Duration::from_secs(15 + ticks.div_ceil(15)),
        "flight stalled"
    );
    thread::sleep(Duration::from_secs_f64(1. / 60.));
}

// Count verified control ticks only after all ships have joined. A slow
// process can see several clocks in one poll, or the same clock twice.
#[derive(Default)]
struct Steering {
    start: Option<u64>,
    last: Option<u64>,
    burn: Option<bool>,
    observed: u8,
    sequence: u64,
    released: usize,
}

enum Action {
    Wait,
    Send(Order),
    Finish(Summary),
}

impl Steering {
    fn update(&mut self, s: &Session, b: Brief, ticks: u64, rejected: u64) -> io::Result<Action> {
        if rejected != 0 {
            return Err(invalid("A manual control was refused"));
        }
        if b.piloting != 0b1111 {
            return if self.start.is_none() {
                Ok(Action::Wait)
            } else {
                Err(invalid("A pilot left before the final boundary"))
            };
        }
        if self.last.replace(s.tick()) == Some(s.tick()) {
            return Ok(Action::Wait);
        }
        let age = s.tick() - *self.start.get_or_insert(s.tick());
        let throttle = |id: usize| (id + 1) as f64 / 32.;
        for (i, ship) in s.world().ships().enumerate() {
            if ship.throttle == throttle(i) {
                self.observed |= 1 << i;
            }
        }
        let cmd = if age < ticks {
            let burning = (age / 60).is_multiple_of(2);
            if self.burn.replace(burning) != Some(burning) {
                Command::Throttle(if burning { throttle(b.pilot) } else { 0. })
            } else {
                let phase = age + 17 * b.pilot as u64;
                Command::Sticks(Sticks {
                    roll: ((phase / 30) % 3) as i8 - 1,
                    analog: [
                        ((phase * 11) % 95) as i8 - 47,
                        ((phase * 7) % 47) as i8 - 23,
                    ],
                    ..Sticks::default()
                })
            }
        } else {
            // This sample cannot occur in the alternating steering above.
            // Require its exact verified value, then its verified release.
            let probe = Sticks {
                roll: -1,
                analog: [127 - b.pilot as i8, -127],
                ..Sticks::default()
            };
            let held = s
                .held_sticks(b.pilot)
                .ok_or_else(|| invalid("Lost control"))?;
            let cmd = match self.released {
                0 => Command::Throttle(0.),
                1 => Command::Sticks(probe),
                2 if held != probe => return Ok(Action::Wait),
                2 => Command::Sticks(Sticks::default()),
                3 if held != Sticks::default() => return Ok(Action::Wait),
                // Freeze at the first clock which includes all four SAS edges.
                3 => Command::Sas,
                _ if s.world().ships().any(|f| f.sas() || f.throttle != 0.)
                    || (0..PILOTS).any(|i| s.held_sticks(i) != Some(Sticks::default())) =>
                {
                    return Ok(Action::Wait);
                }
                _ if self.observed != 0b1111 => {
                    return Err(invalid("Missing a verified engine command"));
                }
                _ => {
                    println!(
                        "P{} sent {} controls over {age} ticks",
                        b.pilot + 1,
                        self.sequence
                    );
                    return Ok(Action::Finish(Summary::verified(s, b)));
                }
            };
            self.released += 1;
            cmd
        };
        self.sequence += 1;
        Ok(Action::Send(order(b, self.sequence, cmd)))
    }
}

fn vernier() -> Craft {
    Craft::decode(include_str!("vernier.craft")).unwrap()
}

// Each guest toggles its own SAS once it observes the unilateral brake.
// The host stops advancing at the first boundary with all three changes.
// A guest can only exit after it verifies that same clock and checksum.
fn arrived(s: &Session, b: Brief) -> bool {
    b.active == 0b1111
        && b.rate == 10.
        && s.world().sas()
        && s.world().ships().skip(1).all(|f| !f.sas())
}

fn step(up: bool) -> Command {
    Command::WarpStep { up, physics: false }
}

fn guest(addr: SocketAddr, n: usize, ticks: u64) -> io::Result<()> {
    assert!(addr.ip().is_loopback());
    let craft = if n == 1 && ticks == 0 {
        vernier()
    } else {
        Craft::decode("KSP7 0 AaBaDa").unwrap()
    };
    let start = Instant::now();
    let mut guest = Guest::connect(addr, Ticket::new()?, &craft, Site::Orbit)?;
    let mut ready = false;
    let mut braked = false;
    let mut offered = None;
    let mut sequence = 0;
    let mut steering = Steering::default();
    loop {
        tick(start, ticks);
        guest.poll(Instant::now())?;
        if guest.checkpoints_started() > 1 {
            return Err(invalid("Unexpected repair during an unimpaired flight"));
        }
        let Some((s, id)) = guest.current() else {
            continue;
        };
        let b = s.brief(id).unwrap();
        if !ready {
            println!(
                "P{} confirmed tick {} after {} ms",
                id + 1,
                s.tick(),
                start.elapsed().as_millis()
            );
            ready = true;
        }
        if ticks > 0 {
            match steering.update(s, b, ticks, guest.last_rejection())? {
                Action::Send(input) => guest.send(input)?,
                Action::Wait => {}
                Action::Finish(result) => {
                    println!("{}", result.line());
                    return Ok(());
                }
            }
        } else if sequence == 0 && b.vote.is_some() {
            assert_eq!(b.rate, 1.);
            let seen = *offered.get_or_insert_with(Instant::now);
            if seen.elapsed() >= Duration::from_millis([0, 20, 80, 500][id]) {
                sequence += 1;
                guest.send(order(b, sequence, step(true)))?;
            }
        } else if sequence == 1 && b.rate == 50. && id == 3 {
            sequence += 1;
            guest.send(order(b, sequence, step(false)))?;
        } else if !braked && b.rate == 10. {
            assert!(sequence > 0);
            guest.send(order(b, sequence + 1, Command::Sas))?;
            braked = true;
        } else if braked && arrived(s, b) {
            println!("{}", Summary::verified(s, b).line());
            return Ok(());
        }
    }
}

fn main() -> io::Result<()> {
    let ticks = match env::var_os("ASTRAL_LAN_STEER_TICKS") {
        None => 0,
        Some(value) => value
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|&n| n >= 120)
            .map(u64::from)
            .ok_or_else(|| invalid("Allow at least 120 ticks for one burn and coast"))?,
    };
    let mut args = env::args_os().skip(1);
    let usage = || invalid("Usage: lan_loopback [--guest-bin PATH]");
    let guest_bin = match args.next() {
        None => env::current_exe()?,
        Some(flag) if flag == "--guest-bin" => {
            let path = args.next().ok_or_else(usage)?;
            if args.next().is_some() {
                return Err(usage());
            }
            std::fs::canonicalize(path)?
        }
        Some(address) => {
            let addr = address
                .to_str()
                .and_then(|s| s.parse().ok())
                .ok_or_else(usage)?;
            let n = args
                .next()
                .and_then(|arg| arg.to_str()?.parse().ok())
                .ok_or_else(usage)?;
            return guest(addr, n, ticks);
        }
    };
    let craft = if ticks == 0 {
        vernier()
    } else {
        Craft::decode("KSP7 0 AaBaDa").unwrap()
    };
    let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &craft, Site::Orbit)?;
    for _ in 0..360 {
        host.poll(Instant::now())?;
    }
    let mut children = Vec::new();
    for n in 1..=3 {
        children.push(
            Process::new(&guest_bin)
                .arg(host.address()?.to_string())
                .arg(n.to_string())
                .stdout(Stdio::piped())
                .spawn()?,
        );
    }
    let start = Instant::now();
    let mut proposal = None;
    let mut accelerated = false;
    let mut steering = Steering::default();
    let host_report = loop {
        tick(start, ticks);
        host.poll(Instant::now())?;
        let s = host.session();
        let b = s.brief(0).unwrap();
        if ticks > 0 {
            match steering.update(s, b, ticks, host.last_rejection())? {
                Action::Send(input) => host.send(input)?,
                Action::Wait => {}
                Action::Finish(report) => break report,
            }
        } else if proposal.is_none() && b.active == 0b1111 {
            proposal = Some(Instant::now());
            host.send(order(b, 1, Command::Select(WarpMode::Time, 3)))?;
        } else if b.vote.is_some() {
            assert_eq!(b.rate, 1.);
        } else if !accelerated && b.rate == 50. {
            let wait = proposal.unwrap().elapsed();
            assert!(wait >= Duration::from_millis(500));
            println!("unanimous 50x after {} ms", wait.as_millis());
            accelerated = true;
        } else if accelerated && arrived(s, b) {
            break Summary::verified(s, b);
        }
    };
    println!("{}", host_report.line());
    let mut reports = vec![host_report];
    for child in children {
        let output = child.wait_with_output()?;
        if !output.status.success() {
            return Err(io::Error::other("Loopback guest failed"));
        }
        let text = std::str::from_utf8(&output.stdout)
            .map_err(|_| invalid("Invalid guest summary text"))?;
        print!("{text}");
        reports.push(summary(text)?);
    }
    let rate = if ticks == 0 { 10. } else { 1. };
    let tick = agree(&reports, rate)?;
    println!("All {PILOTS} pilots verified tick {tick} at {rate}x");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steering_waits_for_the_exact_axes_and_their_release() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut s = Session::new(&craft, Site::Orbit).unwrap();
        let mut flight = Steering::default();
        let pilot = 1;
        assert_eq!(s.held_sticks(pilot), None);
        for _ in 1..PILOTS {
            s.join(&craft, Site::Orbit).unwrap();
        }
        let mut poll = |s: &Session| flight.update(s, s.brief(pilot).unwrap(), 2, 0).unwrap();
        for _ in 0..3 {
            let Action::Send(input) = poll(&s) else {
                panic!()
            };
            assert!(s.submit(pilot, input));
            assert!(matches!(poll(&s), Action::Wait));
            s.advance();
        }
        let Action::Send(probe) = poll(&s) else {
            panic!()
        };
        s.advance();
        assert!(matches!(poll(&s), Action::Wait));
        assert!(s.submit(pilot, probe));
        s.advance();
        assert_eq!(s.held_sticks(pilot).unwrap().analog, [126, -127]);
        let Action::Send(release) = poll(&s) else {
            panic!()
        };
        s.advance();
        assert!(matches!(poll(&s), Action::Wait));
        assert!(s.submit(pilot, release));
        s.advance();
        assert_eq!(s.held_sticks(pilot), Some(Sticks::default()));
        assert!(matches!(
            poll(&s),
            Action::Send(Order {
                input: Input::Flight(Command::Sas),
                ..
            })
        ));
        assert!(flight.update(&s, s.brief(pilot).unwrap(), 2, 7).is_err());
        s.leave(pilot);
        assert_eq!(s.held_sticks(pilot), None);
    }

    #[test]
    fn final_summary_rejects_missing_duplicate_and_malformed_lines() {
        let expected = Summary {
            pilot: 2,
            tick: 385,
            rate: 10.,
        };
        let good = format!("P2 confirmed tick 370 after 120 ms\n{}\n", expected.line());
        assert_eq!(summary(&good).unwrap(), expected);
        for malformed in [
            "",
            "P2 confirmed tick 370 after 120 ms",
            "FINAL",
            "FINAL P0 385 10",
            "FINAL P5 385 10",
            "FINAL 2 385 10",
            "FINAL P2 -1 10",
            "FINAL P2 385",
            "FINAL P2 385 NaN",
            "FINAL P2 385 inf",
            "FINAL P2 385 10 extra",
            "FINAL P2 385 10\nFINAL P2 385 10",
        ] {
            assert!(summary(malformed).is_err(), "{malformed:?}");
        }
    }

    #[test]
    fn final_agreement_demands_every_unique_pilot_same_tick_and_rate() {
        let reports = std::array::from_fn::<_, PILOTS, _>(|i| Summary {
            pilot: i + 1,
            tick: 385,
            rate: 10.,
        });
        assert_eq!(agree(&reports, 10.).unwrap(), 385);
        assert!(agree(&reports[..PILOTS - 1], 10.).is_err());
        let mut duplicate = reports;
        duplicate[3].pilot = 2;
        assert!(agree(&duplicate, 10.).is_err());
        let mut invalid_pilot = reports;
        invalid_pilot[3].pilot = 0;
        assert!(agree(&invalid_pilot, 10.).is_err());
        let mut different_tick = reports;
        different_tick[2].tick += 1;
        assert!(agree(&different_tick, 10.).is_err());
        let mut different_rate = reports;
        different_rate[1].rate = 50.;
        assert!(agree(&different_rate, 10.).is_err());
        let all_wrong_rate = reports.map(|mut r| {
            r.rate = 50.;
            r
        });
        assert!(agree(&all_wrong_rate, 10.).is_err());
    }
}
