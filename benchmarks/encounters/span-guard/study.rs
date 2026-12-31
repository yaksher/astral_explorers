// Private library test pin. Single writer, including when hosted on a pool thread.
use super::*;
use crate::{
    pilot::{Command, Run},
    recording::{Session, Start, StrikeSpeed},
};
use std::{
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufWriter, Write},
    path::PathBuf,
    sync::Mutex,
};
type Log = BufWriter<File>;
#[derive(Default)]
struct Budget {
    count: usize,
    epoch: Option<f64>,
    streak: usize,
    retry: bool,
    next: Option<(f64, f64, u64)>,
    halted: bool,
    tests: usize,
    planes: usize,
    failures: usize,
}
struct Trace {
    tick: usize,
    seq: usize,
    from: f64,
    ids: [usize; 2],
    casts: Log,
    motion: Log,
    retry: Log,
    work: Log,
    impulse: Log,
    paths: Log,
    shapes: Log,
}
static B: Mutex<Option<Budget>> = Mutex::new(None);
static TRACE: Mutex<Option<Trace>> = Mutex::new(None);

pub(in crate::flight) fn begin() {
    *B.lock().unwrap() = Some(Budget::default());
}
pub(super) fn trial(world: &Flight, dt: f64) {
    let mut b = B.lock().unwrap();
    let b = b.get_or_insert_default();
    if let Some((start, former, hash)) = b.next.take() {
        assert_eq!(world.time, start);
        assert!(dt < former && dt > 0., "{dt} {former}");
        assert_eq!(hash, digest(world), "retry changed committed state");
    }
    b.retry = false;
    if let Some(t) = TRACE.lock().unwrap().as_mut() {
        t.seq += 1;
    }
}
pub(super) fn retrying() -> bool {
    B.lock().unwrap().as_ref().is_some_and(|b| b.retry)
}
pub(super) fn retry(world: &Flight, dt: f64, next: f64, unsafe_span: bool) -> f64 {
    let start = world.time;
    let mut b = B.lock().unwrap();
    let b = b.get_or_insert_default();
    b.retry = true;
    if b.epoch != Some(start) {
        b.epoch = Some(start);
        b.streak = 0;
    }
    let why = if b.count >= 32 {
        "request"
    } else if b.streak >= 8 {
        "epoch"
    } else if !(start + next > start && start + next < start + dt) {
        "precision"
    } else {
        "retry"
    };
    let hash = digest(world);
    if why == "retry" {
        b.streak += 1;
        b.count += 1;
        b.next = Some((start, dt, hash));
    } else {
        b.halted = true;
    }
    if let Some(t) = TRACE.lock().unwrap().as_mut() {
        writeln!(
            t.retry,
            "{},{},{start},{dt},{next},{unsafe_span},{},{},{hash:016x},{why}",
            t.tick, t.seq, b.streak, b.count
        )
        .unwrap();
    }
    if b.halted { 0. } else { next }
}

pub(super) fn decision(
    world: &Flight,
    dt: f64,
    until: f64,
    [i, j]: [usize; 2],
    [x, y]: [usize; 2],
    p: swing::Proof,
    prior: bool,
    supported: bool,
    projected: bool,
) -> bool {
    let mut b = B.lock().unwrap();
    let b = b.get_or_insert_default();
    b.tests += 1;
    b.planes += p.planes;
    b.failures += usize::from(!p.safe);
    let mut trace = TRACE.lock().unwrap();
    let Some(t) = trace.as_mut() else { return true };
    let start = world.time;
    let active = start >= t.from;
    if [i, j] == [27, 29]
        && [0.8995344002190967, 0.9416287427675042, 0.9819117016021458].contains(&start)
    {
        let dir = PathBuf::from(std::env::var_os("GUARD_OUT").unwrap());
        let path = dir.join(format!("{}.ter", t.tick));
        let journal = world.terrain().encode();
        if path.exists() {
            assert_eq!(std::fs::read(path).unwrap(), journal);
        } else {
            std::fs::write(path, journal).unwrap();
        }
    }
    if !p.safe || [i, j] == t.ids {
        writeln!(t.casts,"{},{},{start},{dt},{until},{i},{j},{x},{y},{prior},{supported},{projected},{active},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            t.tick,t.seq,p.route,p.initial,p.last,p.speed[0],p.speed[1],p.align,p.fast,p.limit,
            p.planes,p.splits,p.stops,p.through,p.safe).unwrap();
    }
    active
}

pub(super) fn path(
    start: f64,
    dt: f64,
    ids: [usize; 2],
    p: Cast,
    curved: bool,
    supported: bool,
    projected: bool,
) {
    let mut trace = TRACE.lock().unwrap();
    let Some(t) = trace.as_mut() else { return };
    if ids != t.ids || start < t.from {
        return;
    }
    let (cast, time, depth) = match p {
        Cast::Clear => ("clear", dt, 0.),
        Cast::Unresolved(s) => ("unresolved", s, 0.),
        Cast::Hit(h) => ("hit", h.time, h.penetration),
    };
    writeln!(
        t.paths,
        "{},{},{start},{dt},{curved},{supported},{projected},{cast},{time},{depth}",
        t.tick, t.seq
    )
    .unwrap();
}
pub(super) fn sample(f: &Flight, phase: &str) {
    let mut trace = TRACE.lock().unwrap();
    let Some(t) = trace.as_mut() else { return };
    let [i, j] = t.ids;
    if j >= f.body_count() || (j == 29 && !(0.85..1.10).contains(&f.time)) {
        return;
    }
    let a = f.collider(i);
    let b = f.collider(j);
    if j == 29 && matches!(phase, "motion" | "cut" | "separate") && f.time >= t.from && t.from > 0.
    {
        for (id, view) in [(i, &a), (j, &b)] {
            assert_eq!(view.hull.solids().len(), 1);
            let path = view.test_piece(0);
            writeln!(
                t.shapes,
                "{},{},{phase},{},{id},{} {} {},{}",
                t.tick,
                t.seq,
                f.time,
                path.center.x,
                path.center.y,
                path.center.z,
                path.piece.witness()
            )
            .unwrap();
        }
    }
    let mut peak = f64::NEG_INFINITY;
    for x in 0..a.hull.solids().len() {
        for y in 0..b.hull.solids().len() {
            if let Some((_, g)) =
                encounter::support(a.test_piece(x), b.test_piece(y), encounter::SUPPORT_BAND)
            {
                peak = peak.max(-g);
            }
        }
    }
    writeln!(
        t.motion,
        "{},{},{phase},{},{peak},{},{},{},{},{},{}",
        t.tick, t.seq, f.time, a.pos.x, a.pos.y, a.pos.z, b.pos.x, b.pos.y, b.pos.z
    )
    .unwrap();
}
pub(super) fn impulses(f: &Flight, rows: &[Constraint]) {
    let mut trace = TRACE.lock().unwrap();
    let Some(t) = trace.as_mut() else { return };
    for row in rows.iter().filter(|r| r.ids == t.ids) {
        writeln!(
            t.impulse,
            "{},{},{},{},{},{},{}",
            t.tick,
            t.seq,
            f.time,
            row.hit.penetration,
            row.closing(),
            row.push,
            row.loss
        )
        .unwrap();
    }
}
fn resume(f: &Flight) -> Flight {
    // A generic unrecorded run has one roster entry. The strike has two.
    let source =
        Session::recorded(Craft::lunar(), Start::SaturnStrike(StrikeSpeed::Mps500)).unwrap();
    let mut session = source.preview(Run::new(f.clone()));
    assert_eq!(session.vessels().len(), f.ships().count());
    session.command(Command::Suspend(true));
    let bytes = session.snapshot().unwrap();
    let cold = Session::from_snapshot(&bytes).unwrap();
    assert_eq!(bytes, cold.snapshot().unwrap());
    cold.run().sim.clone()
}
fn powered(which: &str) -> Flight {
    let (ship, speed) = which.split_once('_').unwrap();
    let craft = Craft::decode(&format!("KSP7 0 {ship}")).unwrap();
    let cap = Craft::decode("KSP7 0 ~FF03a").unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.rendezvous_test(&cap, Approach::Formation).unwrap();
    f.set_sas(false);
    f.set_throttle(1.);
    f.step_to(DT);
    let width = f.collider(0).reach(Vec3::X) + f.collider(1).reach(Vec3::X * -1.);
    let shift = f.pos + Vec3::X * width - f.debris[0].pos;
    f.debris[0].displace(shift);
    f.debris[0].vel = f.vel + Vec3::X * speed.parse::<f64>().unwrap();
    f
}
#[test]
#[ignore = "private application of the bounded retry"]
fn replay() {
    let dir = PathBuf::from(std::env::var_os("GUARD_OUT").unwrap());
    let case = std::env::var("GUARD_CASE").unwrap();
    let from = std::env::var("GUARD_FROM").unwrap().parse::<f64>().unwrap();
    let ticks = std::env::var("GUARD_TICKS")
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let save = std::env::var("GUARD_SAVE")
        .ok()
        .map(|x| x.parse::<usize>().unwrap());
    let mut f = if case.starts_with("pair-") {
        let (scene_name, gap) = case.split_once(':').unwrap();
        let mut f = scene(scene_name);
        let reach = f.collider(0).reach(Vec3::X) + f.collider(1).reach(Vec3::X * -1.);
        f.debris[0].pos.x = f.pos.x + (reach + gap.parse::<f64>().unwrap());
        f
    } else if case.contains('_') {
        powered(&case)
    } else {
        let craft = Craft::lunar();
        let mut f = Flight::try_new(&craft).unwrap();
        if case == "fly" {
            f.launch();
            f.set_throttle(1.);
            f.set_sas(true);
        } else {
            parked(&mut f, &craft, case.parse().unwrap()).unwrap();
        }
        f
    };
    let log = |name: &str, header: &str| {
        let mut w = BufWriter::new(File::create_new(dir.join(name)).unwrap());
        if !header.is_empty() {
            writeln!(w, "{header}").unwrap();
        }
        w
    };
    let mut history = log("markers.csv", "");
    *TRACE.lock().unwrap() = Some(Trace {
        tick: 0,
        seq: 0,
        from,
        ids: if case.contains('_') { [0, 1] } else { [27, 29] },
        casts: log(
            "casts.csv",
            "tick,seq,start,dt,until,i,j,x,y,prior,supported,projected,active,route,initial,last,v0,v1,alignment,fast,limit,planes,splits,stops,through,safe",
        ),
        retry: log(
            "retry.csv",
            "tick,seq,start,dt,next,rejected,streak,added,hash,action",
        ),
        motion: log("motion.csv", "tick,seq,phase,time,depth,ax,ay,az,bx,by,bz"),
        paths: log(
            "paths.csv",
            "tick,seq,start,dt,curved,supported,projected,cast,time,depth",
        ),
        shapes: log("shapes.csv", "tick,seq,phase,time,id,center,shape"),
        impulse: log("impulse.csv", "tick,seq,time,depth,closing,push,loss"),
        work: log(
            "work.csv",
            "tick,trials,refinements,casts,checks,planes,unproven,retries,halted,hits",
        ),
    });
    for tick in 0..ticks {
        if save == Some(tick) {
            f = resume(&f);
        }
        {
            let mut t = TRACE.lock().unwrap();
            let t = t.as_mut().unwrap();
            t.tick = tick;
            t.seq = 0;
        }
        if case == "fly" && tick == 120 {
            f.steer(1., 0., 0.);
        }
        let start = f.time;
        f.step(if tick == 0 && case.contains('_') {
            0.005843
        } else {
            DT
        });
        let stats = f.encounters;
        assert!(f.ships().all(|b| b.time == f.time) && f.debris.iter().all(|b| b.time == f.time));
        sample(&f, "publish");
        markers::write(&mut history, tick, start, &f);
        let b = B.lock().unwrap();
        let b = b.as_ref().unwrap();
        let mut t = TRACE.lock().unwrap();
        let t = t.as_mut().unwrap();
        writeln!(
            t.work,
            "{tick},{},{},{},{},{},{},{},{},{}",
            stats.trials,
            stats.refinements,
            stats.casts,
            b.tests,
            b.planes,
            b.failures,
            b.count,
            b.halted,
            f.collision_count
        )
        .unwrap();
        assert!(!b.halted || stats.limited);
        if stats.limited {
            break;
        }
        assert!(f.time > start);
    }
    TRACE.lock().unwrap().take();
}
