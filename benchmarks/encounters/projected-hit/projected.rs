// Private companion of the old span-guard recorder. Write from the
// solver thread only. Worker-side data travels with each trial hull.
use super::super::*;
use crate::terrain::Terrain;
use std::{
    fs::{self, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

static KEY: AtomicUsize = AtomicUsize::new(0);
static JOURNAL: Mutex<()> = Mutex::new(());

fn key() -> usize {
    KEY.load(Ordering::Relaxed)
}
pub(in crate::flight) fn live() -> bool {
    key() != 0
}

pub(in crate::flight) fn watch(mass: f64) -> bool {
    live() && (mass == 23450.73 || (440000.0..650000.0).contains(&mass))
}

fn folder() -> PathBuf {
    std::env::var_os("GUARD_OUT").unwrap().into()
}

fn line(s: String) {
    writeln!(
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(folder().join("trace.csv"))
            .unwrap(),
        "{},{s}",
        key()
    )
    .unwrap();
}

pub(in crate::flight) fn arm(world: &Flight) {
    let seq = match world.time {
        0.891628742767504 => 2,
        0.9855438243066778 => 19,
        0.9855505960771068 => 20,
        0.985557381729755 => 21,
        _ => 0,
    };
    KEY.store(seq, Ordering::Relaxed);
    if seq != 0 {
        state(world, "start");
    }
}

pub(in crate::flight) fn v(x: Vec3) -> String {
    format!("{} {} {}", x.x, x.y, x.z)
}

pub(in crate::flight) fn journal(terrain: &Terrain) -> String {
    let raw = terrain.encode();
    let mut h = DefaultHasher::new();
    raw.hash(&mut h);
    let name = format!("{}-{:016x}", terrain.revision(), h.finish());
    let _lock = JOURNAL.lock().unwrap();
    let file = folder().join(format!("{name}.bed"));
    if file.exists() {
        assert_eq!(fs::read(file).unwrap(), raw)
    } else {
        fs::write(file, &raw).unwrap()
    }
    name
}

pub(in crate::flight) fn edits(world: &Flight, phase: &str) {
    if (0.888..0.895).contains(&world.time) || (0.981..1.006).contains(&world.time) {
        line(format!(
            "edit,{phase},{},{},{}",
            world.time,
            journal(world.terrain()),
            world.earthworks_pending()
        ));
    }
}

pub(in crate::flight) fn radial(
    full: &Terrain,
    selected: &Terrain,
    time: f64,
    r: Vec3,
    p: encounter::Piece,
) -> String {
    let mut best = [(f64::INFINITY, Vec3::ZERO); 2];
    p.sample_wall(|arm| {
        let x = r + arm;
        for (record, terrain) in best.iter_mut().zip([full, selected]) {
            let gap = x.len()
                - Body::Earth.radius()
                - terrain.levels(Body::Earth, x.normalized(), time).floor;
            if gap < record.0 {
                *record = (gap, arm);
            }
        }
    });
    format!(
        "{},{},{},{}",
        best[0].0,
        v(best[0].1),
        best[1].0,
        v(best[1].1)
    )
}

pub(in crate::flight) fn pose(p: Path, b: Basis, props: Properties) -> String {
    let r = p.center;
    let body = Body::Earth;
    let carry = body.surface_velocity(r);
    let m = props.mass;
    let u = p.velocity - carry;
    let w = b.local(p.spin - body.rotation().spin());
    let k = 0.5 * (m * u.dot(u) + w.dot(props.inertia.body.apply(w)));
    let phi = m
        * ((r.len() - body.radius()) * (body.mu() / body.radius()) / r.len()
            - 0.5 * carry.dot(carry));
    format!(
        "{m},{},{},{},{},{},{},{k},{phi},{}",
        v(r),
        v(p.velocity),
        v(p.spin),
        v(b.right),
        v(b.nose),
        v(props.center),
        p.piece.witness()
    )
}

pub(in crate::flight) fn state(f: &Flight, stage: &str) {
    if !live() {
        return;
    }
    let time = f.time;
    line(format!(
        "state,{stage},{time},{:016x},{},{},{}",
        super::digest(f),
        journal(f.terrain()),
        f.earthworks_pending(),
        f.body_count()
    ));
    for id in [27, 29] {
        let a = f.collider(id);
        assert_eq!(a.hull.solids().len(), 1);
        let p = a.test_piece(0);
        line(format!(
            "pose,{stage},{id},{},{},{},{}",
            a.hull.onset(),
            a.hull.push_epoch(),
            a.hull.damage[0],
            pose(p, a.basis, a.props)
        ));
        if matches!(stage, "proposal" | "short") || stage.starts_with('p') && stage != "post" {
            for row in &a.hull.history {
                line(format!("history,{stage},{id},{row}"))
            }
        }
    }
    if matches!(stage, "short" | "start" | "proposal" | "p1" | "p2") {
        for id in 0..f.body_count() {
            if id == 27 || id == 29 {
                continue;
            }
            let a = f.collider(id);
            for (i, s) in a.hull.solids().iter().enumerate() {
                let Some((p, _)) = a.contact_piece(a.contact_feature(i, s.slot)) else {
                    continue;
                };
                let (off, size) = p.piece.bounds();
                line(format!(
                    "neighbor,{stage},{id},{i},{},{},{size},{}",
                    v(p.center),
                    v(off),
                    p.piece.witness()
                ));
            }
        }
    }
    let [x, y] = [27, 29].map(|id| f.collider(id).test_piece(0));
    if let Some((hit, gap)) = encounter::support(x, y, encounter::SUPPORT_BAND) {
        line(format!(
            "fresh,{stage},{gap},{},{},{}",
            v(hit.normal),
            v(hit.arm_a),
            v(hit.arm_b)
        ));
    } else {
        line(format!("clear,{stage}"));
    }
}

pub(in crate::flight) fn predict(
    start: &Flight,
    end: &Flight,
    dt: f64,
    h: Touch,
    curve: Option<&swing::Pair<'_>>,
    paths: [Path; 2],
) {
    let t = h.time;
    let lock = super::TRACE.lock().unwrap();
    let trace = lock.as_ref().unwrap();
    assert_eq!(trace.seq, key());
    line(format!(
        "cast,{},{},{dt},{t},{},{},{},{},{}",
        trace.tick,
        start.time,
        h.penetration,
        v(h.normal),
        v(h.arm_a),
        v(h.arm_b),
        curve.is_some()
    ));
    drop(lock);
    for (stage, u) in [("start", 0.), ("half", t * 0.5), ("hit", t), ("end", dt)] {
        let p = curve.map_or_else(|| paths.map(|p| p.at(u)), |p| p.at(u));
        for (s, id) in p.iter().zip([27, 29]) {
            line(format!(
                "predicted,{stage},{id},{u},{},{}",
                v(s.center - p[0].center),
                s.piece.witness()
            ));
        }
    }
    state(end, "proposal");
}

pub(in crate::flight) fn rows(stage: &str, cs: &[Constraint]) {
    if !live() {
        return;
    }
    for c in cs {
        let [i, j] = c.ids;
        if ![i, j].iter().any(|&id| id == 27 || id == 29) {
            continue;
        }
        line(format!(
            "row,{stage},{i},{j},{},{},{},{},{},{},{},{},{},{},{},{}",
            c.features[0].index,
            c.features[1].index,
            c.hit.time,
            c.hit.penetration,
            v(c.hit.normal),
            v(c.hit.arm_a),
            v(c.hit.arm_b),
            c.closing(),
            c.push,
            v(c.impulse()),
            c.loss,
            c.rebound
        ));
    }
}

pub(in crate::flight) fn reached(
    f: &Flight,
    c: &Constraint,
    pushed: bool,
    projected: bool,
    kept: bool,
) {
    if live() && c.ids == [27, 29] {
        let [a, b] = c.ids.map(|id| f.collider(id).test_piece(0));
        let gap = a.overlap(b, c.hit.normal);
        let speed = (b.velocity - a.velocity + b.spin.cross(c.hit.arm_b)
            - a.spin.cross(c.hit.arm_a))
        .dot(c.hit.normal);
        line(format!("reached,{pushed},{projected},{kept},{gap},{speed}"));
    }
}

// Same participants and same replay policy as forward(). No call to
// accept_motion, resolve or the outer sweep from these probes.
pub(in crate::flight) fn probes(w: &mut Workspace, original: &Flight, t: f64, warp: Option<usize>) {
    let keep = w.stats;
    let digest = super::digest(original);
    let target = original.time + t;
    let mut test = |i: usize, at: f64| {
        let mut end = at;
        let mut trial = Box::new(original.clone());
        let step = w.pair_step(original, &mut end);
        w.advance_trial(original, &mut trial, step, warp, false)
            .unwrap();
        assert_eq!(trial.time, at);
        assert_eq!(super::digest(original), digest);
        state(&trial, &format!("p{i}"));
        let a = original.collider(27);
        let d = trial.collider(27).pos - a.pos - a.vel * (at - original.time);
        line(format!(
            "probe,p{i},{},{at},{},{}",
            original.time,
            d.len(),
            v(d)
        ));
        d.len() > 0.5
    };
    let half = original.time + 0.5 * t;
    let middle = test(1, half);
    let full = test(2, target);
    if key() == 20 && full {
        let (mut lo, mut hi) = if middle {
            (original.time, half)
        } else {
            (half, target)
        };
        for i in 3..=12 {
            let mid = lo + 0.5 * (hi - lo);
            if test(i, mid) { hi = mid } else { lo = mid }
        }
        line(format!("bracket,{lo},{hi}"));
    }
    w.stats = keep;
}
