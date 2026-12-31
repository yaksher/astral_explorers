//! Test-only child of intercraft. No callbacks mutate a trial or a contact.
use super::*;
use std::{
    cell::RefCell,
    fs::File,
    io::{BufWriter, Write},
};

const T: f64 = 0.005843;
const N: Vec3 = Vec3::X;

#[derive(Default)]
struct Log {
    route: Vec<&'static str>,
    live: Vec<String>,
    path: Vec<String>,
    full: bool,
    on: bool,
}
thread_local! {static LOG:RefCell<Log>=RefCell::new(Log::default());}

pub(super) fn mark(tag: &'static str) {
    LOG.with_borrow_mut(|log| {
        if log.on {
            log.route.push(tag)
        }
    });
}

fn route() -> String {
    LOG.with_borrow_mut(|log| std::mem::take(&mut log.route).join("+"))
}

// Only the four unsplit powered calls, before the world is committed.
// Keep point velocities separate from derivatives of the cast interpolant.
pub(super) fn path(
    p: &swing::Pair<'_>,
    dt: f64,
    first: Touch,
    last: Touch,
    start: Vec3,
    end: Vec3,
    coeffs: [Vec3; 4],
) {
    if !LOG.with_borrow(|l| l.full) {
        return;
    }
    let [chord, drift, cubic, quartic] = coeffs.map(|v| v.x);
    let dot = first.normal.dot(last.normal);
    let v0 = start.dot(first.normal);
    let v1 = end.dot(last.normal);
    for j in 0..=64 {
        let [a, b] = p.at(dt * (j as f64 / 64.));
        let (hit, gap) = encounter::support(a, b, encounter::SUPPORT_BAND).unwrap();
        let plane = -a.overlap(b, N);
        LOG.with_borrow_mut(|l| {
            l.path.push(format!(
                "{j},{dt},{chord},{drift},{cubic},{quartic},{dot},{v0},{v1},{plane},{gap},{}",
                hit.normal.x
            ))
        });
    }
}

fn span(f: &Flight) -> f64 {
    f.collider(0).reach(N) + f.collider(1).reach(N * -1.)
}

fn gap(f: &Flight) -> f64 {
    (f.debris[0].pos - f.pos).dot(N) - span(f)
}

// At acceptance, motion has already been committed and the impulse has not
// yet been applied. Measure the actual solids again, including any shape change.
pub(super) fn outer(phase: &str, f: &Flight, w: &Workspace, dt: f64, t: f64) {
    if !LOG.with_borrow(|l| l.on) {
        return;
    }
    let (a, b) = (f.collider(0), f.collider(1));
    let mut depth = f64::NEG_INFINITY;
    let mut nx = 0.;
    for i in 0..a.hull.solids().len() {
        for j in 0..b.hull.solids().len() {
            if let Some((h, d)) =
                encounter::support(a.test_piece(i), b.test_piece(j), encounter::SUPPORT_BAND)
                && -d > depth
            {
                depth = -d;
                nx = h.normal.x;
            }
        }
    }
    let mut speed = f64::NAN;
    let mut row_depth = f64::NAN;
    let mut count = 0;
    for c in &w.contacts {
        if c.ids != [0, 1] {
            continue;
        }
        count += 1;
        let rel = b.vel - a.vel + b.surface_at(c.slots[1], c.features[1], c.hit.arm_b)
            - a.surface_at(c.slots[0], c.features[0], c.hit.arm_a);
        if row_depth.is_nan() || c.hit.penetration > row_depth {
            speed = rel.dot(c.hit.normal);
            row_depth = c.hit.penetration;
        }
    }
    let path = route();
    let values = [
        f.time,
        dt,
        t,
        gap(f),
        depth,
        nx,
        (b.vel - a.vel).x,
        speed,
        row_depth,
        a.spin.len(),
        b.spin.len(),
        a.props.mass,
        b.props.mass,
        a.thrust,
    ];
    let values = values.map(|v| v.to_string()).join(",");
    LOG.with_borrow_mut(|log| {
        log.live.push(format!(
            "{phase},{path},{values},{count},{}",
            w.loaded.len()
        ))
    });
}

fn file(name: &str, header: &str) -> BufWriter<File> {
    let dir = std::path::PathBuf::from(std::env::var("SPAN_OUT").unwrap());
    let mut f = BufWriter::new(File::create_new(dir.join(name)).unwrap());
    writeln!(f, "{header}").unwrap();
    f
}

fn pair(code: &str) -> Flight {
    let target = Craft::decode("KSP7 0 ~FF03a").unwrap();
    let mut f = Flight::try_new(&Craft::decode(code).unwrap()).unwrap();
    f.rendezvous_test(&target, Approach::Formation).unwrap();
    f.set_sas(false);
    f
}

#[derive(Clone, Copy)]
struct Span {
    name: &'static str,
    dt: f64,
    g0: f64,
    g1: f64,
    v0: f64,
    v1: f64,
    q: f64,
}

impl Span {
    fn sample(self, u: f64) -> (f64, f64) {
        let chord = (self.g1 - self.g0) / self.dt;
        let d = self.v0 - chord;
        let c = d + self.v1 - chord;
        let p = d - c * u + self.q * u * (1. - u);
        let k = chord + u.mul_add(-1., 1.) * p;
        (
            self.g0 + self.dt * u * k,
            chord + (1. - 2. * u) * p + u * (1. - u) * (-c + self.q * (1. - 2. * u)),
        )
    }
}

fn decision(c: Cast) -> String {
    match c {
        Cast::Hit(h) => format!("hit,{},{},{}", h.time, h.penetration, h.normal.x),
        Cast::Clear => "clear,,,".to_string(),
        Cast::Unresolved(t) => format!("retry,{t},,"),
    }
}

#[test]
#[ignore = "exports exact span controls"]
fn prescribed() {
    let mut raw = file(
        "pair.csv",
        "case,pieces,index,reverse,prior,until,dt,g0,g1,v0,v1,chord,drift,cubic,quartic,nx0,nx1,alignment,path_error,branch,decision,time,depth,nx",
    );
    let mut sweep = file(
        "sweep.csv",
        "case,pieces,index,reverse,prior,supported,dt,g0,g1,v0,v1,drift,burn,projected,branch,decision,time,contacts,depth,nx",
    );
    let base = pair("KSP7 0 ~FF03a");
    LOG.with_borrow_mut(|l| l.on = true);
    prefix(&base);
    let mut cases = vec![];
    for (d, mono, back) in [
        (20e-6, "quad20", "return20"),
        (200e-6, "quad200", "return200"),
    ] {
        cases.push(Span {
            name: mono,
            dt: T,
            g0: 0.,
            g1: -d,
            v0: 0.,
            v1: -2. * d / T,
            q: 0.,
        });
        cases.push(Span {
            name: back,
            dt: T,
            g0: 0.,
            g1: 0.,
            v0: 0.,
            v1: 0.,
            q: -16. * d / T,
        });
    }
    cases.extend([
        Span {
            name: "fast",
            dt: T,
            g0: 0.,
            g1: -0.05 * T,
            v0: -0.05,
            v1: -0.05,
            q: 0.,
        },
        // Scalar endpoint stress cases only. No actual 27/29 shapes, motion or terrain.
        Span {
            name: "stress53",
            dt: 0.0058426434562076635,
            g0: -0.0000499997583869316,
            g1: -0.3820613592062667,
            v0: 0.0051839788852295,
            v1: -67.8610197259089,
            q: 0.,
        },
        Span {
            name: "stress56",
            dt: 0.005912917889631997,
            g0: -1.3021138329511384,
            g1: -1.5580491116537107,
            v0: -4.304173337188466e-12,
            v1: -32.14286465920172,
            q: 0.,
        },
        Span {
            name: "stress58",
            dt: 0.004769289730144344,
            g0: -0.0020217906296573496,
            g1: -1.0790690407190462,
            v0: 12.026708655775142,
            v1: 15.296015547063378,
            q: 0.,
        },
    ]);
    for s in cases {
        for pieces in [1usize, 2, 4] {
            if pieces > 1 && !s.name.starts_with("quad") && !s.name.starts_with("return") {
                continue;
            }
            let h = 1. / pieces as f64;
            let dt = s.dt * h;
            for index in 0..pieces {
                let u = index as f64 * h;
                let (g0, v0) = s.sample(u);
                let (g1, v1) = s.sample(u + h);
                for reverse in [false, true] {
                    // Reverse the two cap arguments while retaining normal A -> B.
                    let ids = if reverse { [1, 0] } else { [0, 1] };
                    let n = if reverse { N * -1. } else { N };
                    let mut a = base.clone();
                    a.vel = Vec3::ZERO;
                    a.pos.x = 0.;
                    a.debris[0].pos = a.pos + N * (span(&a) + g0);
                    a.debris[0].vel = N * v0;
                    let mut b = a.clone();
                    b.time = dt;
                    b.debris[0].time = dt;
                    b.debris[0].pos = b.pos + N * (span(&a) + g1);
                    b.debris[0].vel = N * v1;
                    let mut w = Workspace::default();
                    w.candidates(&a, dt);
                    assert_eq!(w.pairs, vec![[0, 1]]);
                    w.pairs[0] = ids;
                    w.reset_proxies(&a);
                    for id in 0..2 {
                        w.proxy(id, &a, &b, dt);
                    }
                    let [i, j] = ids;
                    let [av, bv] = ids.map(|k| a.collider(k));
                    let [ae, be] = ids.map(|k| b.collider(k));
                    assert_eq!(av.spin.len() + bv.spin.len(), 0.);
                    assert_eq!(w.solids.len(), 2);
                    let (x, y) = (&w.solids[i], &w.solids[j]);
                    let features = [x.feature, y.feature];
                    let chord = (g1 - g0) / dt;
                    let drift = v0 - chord;
                    let cubic = drift + v1 - chord;
                    let quartic = s.q * h.powi(3);
                    let sweeps = [&w.sweeps[i], &w.sweeps[j]];
                    let p = swing::Pair::new(
                        [x, y],
                        [&av, &bv],
                        &b,
                        ids,
                        dt,
                        sweeps,
                        [n * cubic, n * quartic],
                    );
                    let mut error = 0_f64;
                    for k in 0..=64 {
                        let z = k as f64 / 64.;
                        let [left, right] = p.at(z * dt);
                        let actual = -left.overlap(right, n);
                        error = error.max((actual - s.sample(u + z * h).0).abs());
                    }
                    assert!(error < 1e-11, "{} {error}", s.name);
                    let witness = |t| {
                        let [l, r] = p.at(t);
                        encounter::support(l, r, encounter::SUPPORT_BAND).unwrap().0
                    };
                    let (first, last) = (witness(0.), witness(dt));
                    let start = |hit: Touch| {
                        bv.vel - av.vel + bv.surface(y, hit.arm_b) - av.surface(x, hit.arm_a)
                    };
                    let end = |hit: Touch| {
                        be.vel - ae.vel + be.surface(y, hit.arm_b) - ae.surface(x, hit.arm_a)
                    };
                    assert!((start(first).dot(first.normal) - v0).abs() < 1e-10);
                    assert!((end(last).dot(last.normal) - v1).abs() < 1e-10);
                    for prior in [false, true] {
                        for until in [0.25, 0.5, 0.8, 1.] {
                            route();
                            let hit = p.first([dt, until * dt], || prior.then_some(n), start, end);
                            writeln!(raw,"{},{pieces},{index},{reverse},{prior},{until},{dt},{g0},{g1},{v0},{v1},{chord},{drift},{cubic},{quartic},{},{},{},{error},{},{}",s.name,first.normal.x,last.normal.x,first.normal.dot(last.normal),route(),decision(hit)).unwrap();
                        }
                    }
                    for prior in [false, true] {
                        w.loaded.clear();
                        if prior {
                            w.loaded.push(Loaded {
                                time: a.time,
                                ids,
                                features,
                                normal: n,
                            });
                        }
                        for supported in [false, true] {
                            route();
                            let result = w.first_sweep(&a, &b, dt, supported, false, &mut None);
                            let (label, time) = match result {
                                Ok(t) if w.contacts.is_empty() => ("clear", t),
                                Ok(t) => ("hit", t),
                                Err(t) => ("retry", t),
                            };
                            let [l, r] = [&w.sweeps[i], &w.sweeps[j]];
                            let d = (r.drift - l.drift).dot(n);
                            let c = (r.burn - l.burn).dot(n);
                            let (depth, nx) =
                                w.contacts.first().map_or((f64::NAN, f64::NAN), |row| {
                                    (row.hit.penetration, row.hit.normal.x)
                                });
                            writeln!(sweep,"{},{pieces},{index},{reverse},{prior},{supported},{dt},{g0},{g1},{v0},{v1},{d},{c},{},{},{label},{time},{},{depth},{nx}",s.name,l.projected||r.projected,route(),w.contacts.len()).unwrap();
                        }
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "exports ordinary game motion with no synthetic path coefficients"]
fn powered() {
    let mut path = file(
        "path.csv",
        "ship,initial,j,dt,chord,drift,cubic,quartic,dot,v0,v1,plane,gap,nx",
    );
    let mut out = file(
        "live.csv",
        "ship,initial,pieces,index,phase,branch,time,dt,decision,gap,static_depth,nx,centre_velocity,point_velocity,row_depth,spin_a,spin_b,mass_a,mass_b,thrust,rows,loaded",
    );
    for code in ["BaDa", "Ga"] {
        let mut base = pair(&format!("KSP7 0 {code}"));
        base.set_throttle(1.);
        base.step_to(CONTROL_DT);
        for initial in [0., -0.05] {
            for pieces in [1, 2, 4, 8] {
                let mut f = base.clone();
                let shift = f.pos + N * span(&f) - f.debris[0].pos;
                f.debris[0].displace(shift);
                f.debris[0].vel = f.vel + N * initial;
                let t = f.time;
                LOG.with_borrow_mut(|l| {
                    l.on = true;
                    l.full = pieces == 1;
                });
                route();
                for index in 0..pieces {
                    let w = Workspace::default();
                    outer("start", &f, &w, 0., 0.);
                    let target = t + T * (index + 1) as f64 / pieces as f64;
                    f.step_to(target);
                    assert!(
                        f.time == target && f.debris[0].time == target && !f.encounters.limited
                    );
                    outer("publish", &f, &w, 0., 0.);
                    for row in LOG.with_borrow_mut(|l| std::mem::take(&mut l.live)) {
                        writeln!(out, "{code},{initial},{pieces},{index},{row}").unwrap();
                    }
                }
                LOG.with_borrow_mut(|l| {
                    l.on = false;
                    l.full = false;
                    for row in l.path.drain(..) {
                        writeln!(path, "{code},{initial},{row}").unwrap();
                    }
                });
            }
        }
    }
}

// A disjoint pair hits before the original trial deadline. Only the
// shortened interval would be replayed by the caller. Inputs here are
// prescribed poses, not an integrated four-vehicle trajectory.
fn prefix(base: &Flight) {
    let mut out = file(
        "prefix.csv",
        "depth,until,prior,order,branch,decision,time,slots,focus,at_choice",
    );
    for d in [20e-6, 200e-6] {
        for until in [0.25, 0.5, 0.8] {
            let mut a = base.clone();
            a.pos.x = 0.;
            a.vel = Vec3::ZERO;
            let width = span(&a);
            a.debris[0].pos = a.pos + N * (width + T * until);
            a.debris[0].vel = N * -1.;
            for x in [0., width] {
                let mut cap = a.debris[0].clone();
                cap.pos = a.pos + N * x + Vec3::Z * 30.;
                cap.vel = Vec3::ZERO;
                a.debris.push(cap);
            }
            let mut b = a.clone();
            b.time = T;
            for p in &mut b.debris {
                p.time = T;
            }
            b.debris[0].pos.x -= T;
            b.debris[2].pos.x -= d;
            b.debris[2].vel = N * (-2. * d / T);
            for prior in [false, true] {
                for order in ["other-first", "focus-first"] {
                    let mut w = Workspace::default();
                    w.candidates(&a, T);
                    w.pairs.sort_unstable();
                    assert_eq!(w.pairs, vec![[0, 1], [2, 3]]);
                    if order == "focus-first" {
                        w.pairs.reverse();
                    }
                    if prior {
                        w.loaded.push(Loaded {
                            time: a.time,
                            ids: [2, 3],
                            features: [2, 3].map(|id| a.collider(id).contact_feature(0, 0)),
                            normal: N,
                        });
                    }
                    route();
                    let result = w.first_sweep(&a, &b, T, false, false, &mut None);
                    let (choice, t) = match result {
                        Ok(t) => ("ok", t),
                        Err(t) => ("retry", t),
                    };
                    let focus = w.contacts.iter().filter(|c| c.ids == [2, 3]).count();
                    writeln!(
                        out,
                        "{d},{until},{prior},{order},{},{choice},{t},{},{focus},{}",
                        route(),
                        w.contacts.len(),
                        d * (t / T).powi(2)
                    )
                    .unwrap();
                }
            }
        }
    }
}
