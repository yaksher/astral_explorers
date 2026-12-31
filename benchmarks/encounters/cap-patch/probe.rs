//! Child of flight::intercraft in the archived test source only.
use super::*;
use crate::pilot::{Command, Run};
use crate::recording::Session;
use std::{cell::RefCell, fs::File, io::Write};

const R: f64 = 0.625;
const H: f64 = 0.85_f32 as f64;

// Only the fresh T-22 fixture can opt in. No pre-existing manifold, other
// participants, thrust, deformation, clamps, ground or pressure history.
pub(super) fn closing_patch(w: &mut Workspace, f: &Flight) -> bool {
    if w.pairs != [[0, 1]]
        || w.reserved.is_some()
        || !w.loaded.is_empty()
        || !w.pressures.is_empty()
        || !f.companions.is_empty()
        || f.debris.len() != 1
        || !f.supports.is_empty()
        || f.compression.is_some()
        || f.manifold.handoff.is_some()
        || f.collision_count != 0
        || f.last_collision.is_some()
    {
        return false;
    }
    let [a, b] = [0, 1].map(|i| f.collider(i));
    for v in [&a, &b] {
        if v.rest
            || v.stationary.is_some()
            || v.thrust != 0.
            || v.gear.moving()
            || v.body != Body::Earth
            || v.pos.len() < ORBIT_TEST_RADIUS - 1.
            || v.hull.damage.as_slice() != [0]
            || v.hull.solids().len() != 1
            || v.hull.member(0).0 != Part::Tank
            || v.props.mass != 2250.
            || v.hull.pose(0) != PartPose::IDENTITY
            || v.field.mode().active()
            || v.hull.pushed_since(0.)
            || v.hull.fold_center_since(0.).is_some()
        {
            return false;
        }
    }
    w.reset_proxies(f);
    for id in [0, 1] {
        w.proxy(id, f, f, 0.);
    }
    let [x, y] = w.solids.as_slice() else {
        return false;
    };
    w.stats.casts += 1;
    let Cast::Hit(h) = encounter::sweep(x.path, y.path, 0.) else {
        return false;
    };
    if h.time != 0. {
        return false;
    }
    let speed =
        |p: Touch| (b.vel - a.vel + b.surface(y, p.arm_b) - a.surface(x, p.arm_a)).dot(p.normal);
    point("static", h, speed(h), Vec3::ZERO, 0., f.time);
    if speed(h) < -CLOSING {
        return false;
    }
    let tol = encounter::TOL;
    let Some(d) = encounter::cap_disk(x.path, y.path, h, tol, encounter::CAP_ALIGNMENT) else {
        return false;
    };
    // Do not treat even a small known positive gap as a closed face.
    let tilt = d.radius * d.slope.len();
    if d.gap + tilt > 0.
        || d.gap.abs() + tilt > tol
        || (d.radius - R).abs() > tol
        || (b.pos - a.pos).cross(d.normal).len() > tol
        || (h.arm_a - d.arm).len() > tol
    {
        return false;
    }
    let rows: Vec<_> = encounter::patch(x.path, y.path, h).collect();
    if rows.len() != 4 {
        return false;
    }
    let mut closing = false;
    for &p in &rows {
        let vn = speed(p);
        point("sample", p, vn, Vec3::ZERO, 0., f.time);
        closing |= vn < -CLOSING;
    }
    if !closing {
        return false;
    }
    w.contacts.clear();
    w.contacts.extend(rows.into_iter().map(|p| Constraint {
        features: [x.feature, y.feature],
        ..Constraint::new([0, 1], [x.slot, y.slot], p)
    }));
    state("selected", f);
    true
}

#[derive(Default)]
struct Trace {
    enabled: bool,
    trial: bool,
    route: Vec<&'static str>,
    records: Vec<(usize, String)>,
}
thread_local! {static TRACE: RefCell<Trace> = RefCell::new(Trace::default());}
pub(super) fn trial() -> bool {
    TRACE.with_borrow(|l| l.trial)
}
fn active() -> bool {
    TRACE.with_borrow(|l| l.enabled)
}
pub(super) fn tag(name: &'static str) {
    TRACE.with_borrow_mut(|l| {
        if l.enabled {
            l.route.push(name)
        }
    });
}
fn log(file: usize, line: String) {
    TRACE.with_borrow_mut(|l| {
        assert!(l.records.len() < 10000, "unexpected non-progress");
        l.records.push((file, line))
    });
}
fn xyz(v: Vec3) -> String {
    format!("{},{},{}", v.x, v.y, v.z)
}
fn point(kind: &str, h: Touch, speed: f64, j: Vec3, loss: f64, t: f64) {
    log(
        0,
        format!(
            "{kind},{t},{},{},{},{},{},{speed},{},{loss}",
            h.time,
            h.penetration,
            xyz(h.normal),
            xyz(h.arm_a),
            xyz(h.arm_b),
            xyz(j)
        ),
    );
}
pub(super) fn initial(h: Touch, velocity: &impl Fn(Touch) -> Vec3, a: Path, b: Path) {
    if !active() {
        return;
    }
    point(
        "seed",
        h,
        velocity(h).dot(h.normal),
        Vec3::ZERO,
        0.,
        f64::NAN,
    );
    for p in encounter::patch(a, b, h) {
        point(
            "available",
            p,
            velocity(p).dot(p.normal),
            Vec3::ZERO,
            0.,
            f64::NAN,
        );
    }
}
pub(super) fn solved(time: f64, rows: &[Constraint]) {
    if !active() {
        return;
    }
    for c in rows {
        assert_eq!(c.ids, [0, 1]);
        point(
            "solved",
            c.hit,
            c.before.dot(c.hit.normal),
            c.impulse(),
            c.loss,
            time,
        );
    }
}
pub(super) fn cast(start: f64, dt: f64, c: &Cast) {
    if !active() {
        return;
    }
    let route = TRACE.with_borrow_mut(|l| std::mem::take(&mut l.route).join("+"));
    let (kind, t) = match c {
        Cast::Clear => ("clear", f64::NAN),
        Cast::Hit(h) => ("hit", h.time),
        Cast::Unresolved(t) => ("unresolved", *t),
    };
    log(1, format!("{route},{start},{dt},{kind},{t}"));
}

pub(super) fn state(phase: &str, f: &Flight) {
    if !active() {
        return;
    }
    let [a, b] = [0, 1].map(|id| f.collider(id));
    let mut values = vec![
        phase.to_owned(),
        f.time.to_string(),
        xyz(b.pos - a.pos),
        xyz(a.vel),
        xyz(b.vel),
    ];
    for (v, n, momentum) in [
        (&a, Vec3::X, f.angular_momentum()),
        (&b, Vec3::X * -1., f.debris[0].angular_momentum()),
    ] {
        assert!(!v.rest && v.thrust == 0. && v.props.mass == 2250. && v.hull.solids().len() == 1);
        let p = v.test_piece(0);
        let encounter::CrossSection::Disk {
            axis,
            center,
            radius,
        } = p.piece.cross_section(n * 5.)
        else {
            unreachable!()
        };
        assert_eq!(radius, R);
        assert!((axis * H - center).len() < 1e-12 && axis.dot(n) > 0.999);
        values.extend([xyz(axis), xyz(v.spin), xyz(momentum)]);
    }
    let event = f.last_collision;
    values.extend([
        f.collision_count.to_string(),
        event.map_or(-1., |c| c.time).to_string(),
        xyz(event.map_or(Vec3::ZERO, |c| c.impulse)),
        event.map_or(0., |c| c.dissipated).to_string(),
    ]);
    log(2, values.join(","));
}

fn pause(f: Flight, resume: bool) -> Flight {
    let mut run = Run::new(f);
    run.command(Command::Suspend(true));
    if resume {
        let bytes = Session::unrecorded(run).snapshot().unwrap();
        let resumed = Session::from_snapshot(&bytes).unwrap();
        assert!(bytes == resumed.snapshot().unwrap());
        run = resumed.run().clone();
    }
    run.command(Command::Suspend(false));
    run.sim
}

fn launch(
    mut f: Flight,
    end: f64,
    mode: &str,
    trial: bool,
    checkpoint: Option<bool>,
) -> (Flight, Trace) {
    TRACE.with_borrow_mut(|l| {
        l.trial = trial;
        l.enabled = true;
    });
    state("start", &f);
    let split = mode == "split";
    let cut = 0.00025;
    if let Some(resume) = checkpoint
        && !split
    {
        f = pause(f, resume);
    }
    for t in [cut, end].into_iter().skip(usize::from(!split)) {
        if mode == "tick" {
            let mut run = Run::new(f);
            run.tick();
            f = run.sim;
        } else {
            f.step_to(t);
        }
        state("publish", &f);
        let stats = f.encounters;
        log(
            3,
            format!(
                "{},{},{},{},{},{},{},{},{},{},{}",
                f.time,
                f.contacts.first_push.unwrap_or(-1.),
                f.collision_starts().len(),
                stats.batches,
                stats.candidates,
                stats.trials,
                stats.casts,
                stats.refinements,
                stats.curved_intervals,
                stats.coupled_steps,
                stats.limited
            ),
        );
        assert_eq!(f.time, t);
        assert_eq!(f.debris[0].time, t);
        assert!(!stats.limited && !f.compression_active());
        if let Some(resume) = checkpoint
            && split
            && t == cut
        {
            f = pause(f, resume);
        }
    }
    (f, TRACE.with_borrow_mut(std::mem::take))
}

fn fixture(base: &Flight, id: usize, axis: Vec3, rate: f64, speed: f64, gap: f64) -> Flight {
    let mut f = base.clone();
    let span = f.collider(0).reach(Vec3::X) + f.collider(1).reach(Vec3::X * -1.);
    assert_eq!(span, 2. * H);
    let shift = f.pos + Vec3::X * (span + gap) - f.debris[0].pos;
    f.debris[0].displace(shift);
    f.debris[0].vel = f.vel + Vec3::X * speed;
    let v = f.collider(id);
    let turn = v
        .basis
        .world(v.props.inertia.body.apply(v.basis.local(axis * rate)));
    if id == 0 {
        f.attitude.momentum = turn;
    } else {
        f.debris[0].add_turn(turn);
    }
    assert!((f.collider(id).spin - axis * rate).len() < 1e-12);
    assert!(f.supports.is_empty() && f.time == 0.);
    // Check the actual two zero-duration query orders separately from
    // live canonical body order. This diagnostic never enters the solver.
    if gap == 0. {
        for [i, j] in [[0, 1], [1, 0]] {
            let [a, b] = [i, j].map(|k| f.collider(k).test_piece(0));
            let Cast::Hit(h) = encounter::sweep(a, b, 0.) else {
                panic!("flush pair")
            };
            assert!(h.time == 0. && h.penetration < 1e-12);
            let speed_at = |p: Touch| {
                (b.velocity - a.velocity + b.spin.cross(p.arm_b) - a.spin.cross(p.arm_a))
                    .dot(p.normal)
            };
            assert!((speed_at(h) - speed).abs() < 1e-12);
            let arms = encounter::patch(a, b, h).map(speed_at).collect::<Vec<_>>();
            assert_eq!(arms.len(), 4);
            let expected = speed - rate.abs() * 0.97 * R * axis.y.abs().max(axis.z.abs());
            assert!((arms.into_iter().fold(f64::INFINITY, f64::min) - expected).abs() < 1e-12);
        }
    }
    f
}

#[test]
#[ignore = "isolated flush cap experiment"]
fn cap_patch_trial() {
    let out = std::path::PathBuf::from(std::env::var("CAP_OUT").unwrap());
    let mut files=[
        ("points","kind,at,toi,depth,nx,ny,nz,ax,ay,az,bx,by,bz,opening,jx,jy,jz,loss"),
        ("casts","route,start,dt,kind,toi"),
        ("poses","phase,time,dx,dy,dz,vax,vay,vaz,vbx,vby,vbz,nax,nay,naz,wax,way,waz,lax,lay,laz,nbx,nby,nbz,wbx,wby,wbz,lbx,lby,lbz,events,event_time,jx,jy,jz,loss"),
        ("work","time,first_push,starts,batches,candidates,trials,casts,retries,curved,coupled,limited"),
    ].map(|(name,header)|{
        let mut file=File::create_new(out.join(format!("{name}.csv"))).unwrap();
        writeln!(file,"case,owner,rate,speed,gap,end,mode,arm,seq,{header}").unwrap();
        file
    });
    let tank = Craft::decode("KSP7 0 Ba").unwrap();
    let mut base = Flight::try_new(&tank).unwrap();
    base.rendezvous_test(&tank, Approach::Formation).unwrap();
    base.set_sas(false);
    for id in [0, 1] {
        for sign in [-1., 1.] {
            for (name, axis, rate, speed, gap) in [
                ("aligned", Vec3::Z, sign, 0., 0.),
                ("diagonal", (Vec3::Y + Vec3::Z).normalized(), sign, 0., 0.),
                ("stationary", Vec3::Z, 0., 0., 0.),
                ("axial", Vec3::X, sign, 0., 0.),
                ("opening", Vec3::Z, sign, 1., 0.),
                ("incoming", Vec3::Z, sign, -0.05, 0.),
                ("slow", Vec3::Z, sign * 0.02, 0., 0.),
                ("gap", Vec3::Z, sign, 0., 0.0001),
                ("tiny_gap", Vec3::Z, sign, 1., 25e-9),
            ] {
                if rate == 0. && sign < 0. {
                    continue;
                }
                let f = fixture(&base, id, axis, rate, speed, gap);
                for (end, mode) in [
                    (0.0001, "direct"),
                    (0.00025, "direct"),
                    (0.005843, "direct"),
                    (CONTROL_DT, "direct"),
                    (0.005843, "split"),
                    (CONTROL_DT, "split"),
                    (CONTROL_DT, "tick"),
                ] {
                    let target = matches!(name, "aligned" | "diagonal");
                    if !target && mode != "direct" {
                        continue;
                    }
                    if gap > 0. && end > 0.00025 {
                        continue;
                    }
                    let mut stock = None;
                    for trial in [false, true] {
                        let arm = if trial { "patch" } else { "stock" };
                        let key = format!("{name},{id},{rate},{speed},{gap},{end},{mode},{arm}");
                        let (mut finish, tr) = launch(f.clone(), end, mode, trial, None);
                        let (paused, pt) = launch(f.clone(), end, mode, trial, Some(false));
                        let (restored, rt) = launch(f.clone(), end, mode, trial, Some(true));
                        assert!(
                            bincode::serialize(&paused).unwrap()
                                == bincode::serialize(&restored).unwrap(),
                            "{key} restore"
                        );
                        assert!(
                            tr.records == pt.records && pt.records == rt.records,
                            "{key} restored trace"
                        );
                        if !target {
                            if trial {
                                finish.encounters.casts -= 1;
                                assert!(
                                    stock.take().unwrap() == bincode::serialize(&finish).unwrap(),
                                    "{key} changed control"
                                );
                            } else {
                                stock = Some(bincode::serialize(&finish).unwrap());
                            }
                        }
                        for (seq, (k, line)) in tr.records.into_iter().enumerate() {
                            writeln!(files[k], "{key},{seq},{line}").unwrap();
                        }
                    }
                }
            }
        }
    }
}
