//! Optional four-process T10 check. The same executable runs the host
//! and three independent guests on an ephemeral loopback port.
//! cargo run --frozen --no-default-features --release --example lan_loopback
//! Pass --guest-bin PATH to run the three guests from a second build.
use astral_explorers::{
    craft::Craft,
    flight::Site,
    pilot::{
        Command, WarpMode,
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

fn agree(reports: &[Summary]) -> io::Result<u64> {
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
        if report.rate != 10. {
            return Err(invalid("Final pilot warp rate is not 10x"));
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

fn tick(start: Instant) {
    assert!(start.elapsed() < Duration::from_secs(15), "flight stalled");
    thread::sleep(Duration::from_secs_f64(1. / 60.));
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

fn guest(addr: SocketAddr, n: usize) -> io::Result<()> {
    assert!(addr.ip().is_loopback());
    let craft = if n == 1 {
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
    loop {
        tick(start);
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
        if sequence == 0 && b.vote.is_some() {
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
            return guest(addr, n);
        }
    };
    let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &vernier(), Site::Orbit)?;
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
    let host_report = loop {
        tick(start);
        host.poll(Instant::now())?;
        let s = host.session();
        let b = s.brief(0).unwrap();
        if proposal.is_none() && b.active == 0b1111 {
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
    let tick = agree(&reports)?;
    println!("Agreement: all {PILOTS} pilots verified tick {tick} at 10x");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(agree(&reports).unwrap(), 385);
        assert!(agree(&reports[..PILOTS - 1]).is_err());
        let mut duplicate = reports;
        duplicate[3].pilot = 2;
        assert!(agree(&duplicate).is_err());
        let mut invalid_pilot = reports;
        invalid_pilot[3].pilot = 0;
        assert!(agree(&invalid_pilot).is_err());
        let mut different_tick = reports;
        different_tick[2].tick += 1;
        assert!(agree(&different_tick).is_err());
        let mut different_rate = reports;
        different_rate[1].rate = 50.;
        assert!(agree(&different_rate).is_err());
        let all_wrong_rate = reports.map(|mut r| {
            r.rate = 50.;
            r
        });
        assert!(agree(&all_wrong_rate).is_err());
    }
}
