//! Injected only into the private, pinned desktop source. No renderer or storage.
use super::{Command, Mission, Run, Session, Start, Sticks, StrikeSpeed, Worker};
use astral_explorers::{craft::Craft, epoch::Epoch, flight::Flight};
use std::{
    cell::Cell,
    fs::File,
    io::{BufWriter, Write as _},
    sync::{OnceLock, mpsc},
    time::{Duration, Instant},
};

#[allow(dead_code)]
#[path = "../examples/saturn_crash.rs"]
mod saturn;

static CASE: OnceLock<(String, u64)> = OnceLock::new();

pub(super) fn case() -> &'static (String, u64) {
    CASE.get().unwrap()
}

pub(super) fn digest(f: &Flight) -> u64 {
    saturn::digest(f)
}

fn fly(craft: &Craft) -> Flight {
    let mut f = Flight::try_new(craft).unwrap();
    f.launch();
    f.set_throttle(1.);
    f.set_sas(true);
    f
}

fn prepare() -> Session {
    let craft = Craft::lunar();
    let session = match case().0.as_str() {
        "fly" => {
            let mut run = Run::new(fly(&craft));
            run.command(Command::Pause);
            Session::unrecorded(run)
        }
        speed => Session::new(
            craft,
            Start::SaturnStrike(if speed == "500" {
                StrikeSpeed::Mps500
            } else {
                StrikeSpeed::Mps250
            }),
        )
        .unwrap(),
    };
    assert!(session.run().paused);
    session
}

fn pitch(session: &mut Session, tick: u64) {
    if tick == 120 && case().0 == "fly" {
        session.command(Command::Sticks(Sticks {
            pitch: 1,
            ..Default::default()
        }));
    }
}

pub(super) fn step(session: &mut Session) -> bool {
    pitch(session, session.run().timing.steps);
    session.tick()
}

fn csv(path: &str, header: &str) -> BufWriter<File> {
    let mut out = BufWriter::new(File::create_new(path).unwrap());
    writeln!(out, "{header}").unwrap();
    out
}

// No Instant reads, wait loop, or host samples in this mode. Compare the
// authoritative flight before publication, since clones drop start batches.
fn verify(arm: &str) {
    let mut session = prepare();
    assert!(session.run().sim.events().is_empty());
    assert_eq!(session.run().sim.collision_count, 0);
    let mut direct = (case().0 == "fly").then(|| {
        (
            fly(&Craft::lunar()),
            BufWriter::new(File::create_new("direct.csv").unwrap()),
            csv("yaw.csv", "tick,byte,example,desktop"),
        )
    });
    let mut route = super::physics_worker::check_route(session.run(), arm != "natural");
    let (send, receive) = mpsc::sync_channel(128);
    let dispatch = |session: &mut Session, command| {
        send.send(super::Writer::Control(command)).unwrap();
        super::physics_worker::Simulation::command(session, receive.try_recv().unwrap());
        assert!(receive.try_recv().is_err());
    };
    dispatch(&mut session, Command::Pause);
    route(&session, true);
    let mut markers = BufWriter::new(File::create_new("markers.csv").unwrap());
    let mut evidence = csv(
        "check.csv",
        "steps,sim_s,stop,hits,trials,refinements,casts,event_id,event_s",
    );
    let mut observed = csv("events.csv", "steps,id,time");
    let mut last_event = 0;
    for tick in 0..case().1 {
        assert!(session.run().running(), "writer parked before tick {tick}");
        // ResumeNode is inert in ordinary real time.
        if arm == "input" {
            dispatch(&mut session, Command::ResumeNode);
            route(&session, tick % 3 == 0);
        }
        let before = session.run().sim.time;
        let stop = step(&mut session);
        session.account_step(Duration::ZERO);
        let f = &session.run().sim;
        assert!(f.time > before && !f.encounters.limited);
        assert!(f.debris().iter().all(|d| d.time == f.time));
        saturn::markers::write(&mut markers, tick as usize, before, f);
        if let Some((raw, reference, yaw)) = &mut direct {
            if tick == 120 {
                raw.steer(1., 0., 0.);
            }
            assert_eq!(raw.time, before);
            raw.step(1. / 60.);
            saturn::markers::write(reference, tick as usize, before, raw);
            if tick < 120 {
                // A neutral desktop stick negates zero yaw. Require one
                // specific sign-bit change, then match the entire payload.
                let a = bincode::serialize(&*raw).unwrap();
                let b = bincode::serialize(f).unwrap();
                assert_eq!(a.len(), b.len());
                let differences: Vec<_> = a
                    .iter()
                    .zip(&b)
                    .enumerate()
                    .filter(|(_, (x, y))| x != y)
                    .map(|(i, _)| i)
                    .collect();
                assert_eq!(differences.len(), 1);
                let i = differences[0];
                assert_eq!(&a[i - 7..=i], &0_f64.to_le_bytes());
                assert_eq!(&b[i - 7..=i], &(-0_f64).to_le_bytes());
                let mut neutral = raw.clone();
                neutral.steer(0., 0., 0.);
                assert_eq!(bincode::serialize(&neutral).unwrap(), b);
                writeln!(yaw, "{tick},{i},{},{}", a[i], b[i]).unwrap();
            }
        }
        route(&session, tick % 5 != 0 || tick + 1 == case().1);
        let e = f.encounters;
        let (id, time) = latest(f);
        writeln!(
            evidence,
            "{},{},{},{},{},{},{},{id},{time}",
            tick + 1,
            f.time,
            u8::from(stop),
            f.collision_count,
            e.trials,
            e.refinements,
            e.casts
        )
        .unwrap();
        for event in f.events().iter().filter(|event| event.id > last_event) {
            writeln!(observed, "{},{},{}", tick + 1, event.id, event.time).unwrap();
        }
        last_event = id;
    }
    if let Some((_, reference, yaw)) = &mut direct {
        reference.flush().unwrap();
        yaw.flush().unwrap();
    }
    markers.flush().unwrap();
    evidence.flush().unwrap();
    observed.flush().unwrap();
}

fn latest(f: &Flight) -> (u64, f64) {
    f.events()
        .last()
        .map_or((0, 0.), |event| (event.id, event.time))
}

pub(super) struct Write {
    pub steps: u64,
    pub sim: f64,
    pub hits: u64,
    pub due: Instant,
    pub start: Option<Instant>,
    pub finish: Option<Instant>,
    pub publish: Instant,
    pub exchange: Instant,
    pub published: Instant,
    pub stop: bool,
    pub epoch: Instant,
    pub old_tick: u64,
    pub tick: u64,
    pub overwritten: bool,
    pub commands: usize,
}

pub(super) struct ResultLog {
    pub writes: Vec<Write>,
    pub commands: Vec<Instant>,
    pub digest: u64,
}

impl ResultLog {
    pub fn new() -> Self {
        Self {
            writes: Vec::with_capacity(1250),
            commands: Vec::with_capacity(32),
            digest: 0,
        }
    }
}

thread_local! {
    static READ: Cell<Option<(Instant, bool)>> = const { Cell::new(None) };
}
pub(super) fn read(hit: bool) {
    READ.set(Some((Instant::now(), hit)));
}

fn offset(n: u64) -> Duration {
    Epoch::tick_offset(n, 60).unwrap()
}

fn measure(arm: &str, quarter: u64) {
    assert!(matches!(quarter, 1 | 3));
    assert!(matches!(arm, "natural" | "trace" | "input"));
    let session = prepare();
    let mut mission = Mission::from_session(&session);
    let (send, recv) = mpsc::channel();
    mission.worker =
        Some(Worker::bench_start(&mission.run, session, arm != "natural", send).unwrap());
    let mut reads = Vec::with_capacity(4000);
    let mut commands = Vec::with_capacity(32);
    let mut events = Vec::with_capacity(16384);
    let mut last_event = 0;
    let mut probes = [0, 4, 20, 31, 40, 60, 100, 140, 630, 633, 760, 900, 1122]
        .into_iter()
        .filter(|&slot| slot < case().1)
        .peekable();
    let origin = Instant::now();
    mission.command(Command::Pause);
    commands.push((-1, origin, Instant::now()));
    let phase = origin + Epoch::tick_offset(quarter, 240).unwrap();
    let mut slot = 0;
    loop {
        let due = phase + offset(slot);
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        let begin = Instant::now();
        mission.refresh(None);
        let (consumed, hit) = READ.take().unwrap();
        let finish = Instant::now();
        let f = &mission.run.sim;
        let t = mission.run.timing;
        let (id, _) = latest(f);
        if id > last_event {
            for event in f
                .events()
                .iter()
                .rev()
                .take_while(|event| event.id > last_event)
            {
                events.push((slot, event.id, event.time));
            }
            last_event = id;
        }
        reads.push((
            slot,
            due,
            begin,
            consumed,
            finish,
            hit,
            t.steps,
            t.elapsed,
            f.time,
            f.collision_count,
            id,
        ));
        if t.steps == case().1 {
            break;
        }
        assert!(
            t.steps < case().1 && slot < 3600,
            "writer stalled or overshot"
        );
        if arm == "input" {
            while probes.peek().is_some_and(|&p| p <= slot) {
                let scheduled = probes.next().unwrap();
                let sent = Instant::now();
                mission.command(Command::ResumeNode);
                commands.push((scheduled as i64, sent, Instant::now()));
            }
        }
        slot += 1;
        let now = Instant::now();
        while phase + offset(slot) < now {
            slot += 1;
        }
    }
    mission.worker.take().unwrap().bench_finish();
    let result = recv.recv().unwrap();
    let ns = |x: Instant| x.checked_duration_since(origin).unwrap().as_nanos();
    let mut out = csv(
        "reads.csv",
        "slot,due,begin,consumed,finish,hit,steps,service,sim_s,hits,last_id",
    );
    for (slot, due, begin, consumed, finish, hit, steps, elapsed, sim, hits, id) in reads {
        writeln!(
            out,
            "{slot},{},{},{},{},{},{steps},{},{sim},{hits},{id}",
            ns(due),
            ns(begin),
            ns(consumed),
            ns(finish),
            u8::from(hit),
            elapsed.as_nanos()
        )
        .unwrap();
    }
    out.flush().unwrap();
    let mut out = csv("events.csv", "slot,id,time");
    for (slot, id, time) in events {
        writeln!(out, "{slot},{id},{time}").unwrap();
    }
    out.flush().unwrap();
    let mut out = csv("inputs.csv", "slot,sent,returned,dispatch");
    if arm != "natural" {
        assert_eq!(commands.len(), result.commands.len());
    }
    for (i, (slot, sent, returned)) in commands.into_iter().enumerate() {
        writeln!(
            out,
            "{slot},{},{},{}",
            ns(sent),
            ns(returned),
            result.commands.get(i).copied().map(ns).unwrap_or(0)
        )
        .unwrap();
    }
    out.flush().unwrap();
    let mut out = csv(
        "writes.csv",
        "gen,steps,sim_s,hits,due,start,finish,publish,exchange,published,stop,epoch,old_tick,tick,overwritten,commands",
    );
    for (i, w) in result.writes.iter().enumerate() {
        writeln!(
            out,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            i + 1,
            w.steps,
            w.sim,
            w.hits,
            if i == 0 { 0 } else { ns(w.due) },
            w.start.map(ns).unwrap_or(0),
            w.finish.map(ns).unwrap_or(0),
            ns(w.publish),
            ns(w.exchange),
            ns(w.published),
            u8::from(w.stop),
            ns(w.epoch),
            w.old_tick,
            w.tick,
            u8::from(w.overwritten),
            w.commands
        )
        .unwrap();
    }
    out.flush().unwrap();
    println!("{:016x}", result.digest);
}

pub(crate) fn run() {
    astral_explorers::craft::load_parts().unwrap();
    let mut args = std::env::args().skip(1);
    let arm = args.next().unwrap();
    let name = args.next().unwrap();
    assert!(matches!(name.as_str(), "500" | "250" | "fly"));
    let ticks = if name == "fly" { 1200 } else { 181 };
    CASE.set((name, ticks)).unwrap();
    if arm == "verify" {
        let variant = args.next().unwrap();
        assert!(matches!(variant.as_str(), "natural" | "trace" | "input"));
        verify(&variant);
    } else {
        assert_eq!(std::env::var("WRITER_WINDOW").as_deref(), Ok("granted"));
        measure(&arm, args.next().unwrap().parse().unwrap());
    }
}
