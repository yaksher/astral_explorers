//! Diagnostic-only child of intercraft in a private test archive.
use super::*;
use std::{cell::RefCell, fs::File, io::Write};

#[derive(Default)]
struct Log {
    enabled: bool,
    route: Vec<&'static str>,
    records: Vec<(usize, String)>,
}
thread_local! {static LOG: RefCell<Log> = RefCell::new(Log::default());}

pub(super) fn mark(tag: &'static str) {
    LOG.with_borrow_mut(|l| {
        if l.enabled {
            l.route.push(tag)
        }
    });
}
fn write(kind: usize, record: String) {
    LOG.with_borrow_mut(|l| {
        assert!(l.records.len() < 10000, "unbounded case");
        l.records.push((kind, record));
    })
}
fn numbers(values: &[f64]) -> String {
    values
        .iter()
        .map(f64::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn point(kind: &str, h: Touch, velocity: Vec3, impulse: Vec3, at: f64) {
    let (a, b, n) = (h.arm_a, h.arm_b, h.normal);
    write(
        0,
        format!(
            "{kind},{}",
            numbers(&[
                at,
                h.time,
                h.penetration,
                n.x,
                n.y,
                n.z,
                a.x,
                a.y,
                a.z,
                b.x,
                b.y,
                b.z,
                velocity.dot(n),
                impulse.dot(n),
                impulse.x,
                impulse.y,
                impulse.z
            ])
        ),
    );
}

pub(super) fn initial(a: Path, b: Path, h: Touch, relative: &impl Fn(Touch) -> Vec3) {
    if !LOG.with_borrow(|l| l.enabled) {
        return;
    }
    point("first", h, relative(h), Vec3::ZERO, f64::NAN);
    // Counterfactual only. No point added to the solver.
    for p in encounter::patch(a, b, h) {
        point("available", p, relative(p), Vec3::ZERO, f64::NAN);
    }
}

pub(super) fn solved(time: f64, rows: &[Constraint]) {
    if !LOG.with_borrow(|l| l.enabled) {
        return;
    }
    for c in rows {
        assert_eq!(c.ids, [0, 1]);
        point("solved", c.hit, c.before, c.impulse(), time);
    }
}

pub(super) fn cast(dt: f64, result: &Cast) {
    if !LOG.with_borrow(|l| l.enabled) {
        return;
    }
    let path = LOG.with_borrow_mut(|l| std::mem::take(&mut l.route).join("+"));
    let (label, t, d) = match result {
        Cast::Hit(h) => ("hit", h.time, h.penetration),
        Cast::Clear => ("clear", f64::NAN, f64::NAN),
        Cast::Unresolved(t) => ("retry", *t, f64::NAN),
    };
    write(1, format!("{path},{label},{dt},{t},{d}"));
}

pub(super) fn state(label: &str, f: &Flight, dt: f64, t: f64) {
    if !LOG.with_borrow(|l| l.enabled) {
        return;
    }
    let [a, b] = [0, 1].map(|k| f.collider(k));
    let [x, y] = [&a, &b].map(|v| {
        assert!(v.hull.solids().len() == 1 && !v.rest && v.thrust == 0.);
        v.test_piece(0)
    });
    let disk = |p: Path, n: Vec3| {
        let encounter::CrossSection::Disk {
            axis,
            radius,
            center,
        } = p.piece.cross_section(n * 5.)
        else {
            panic!("cylinder")
        };
        (axis, radius, center)
    };
    let (na, ra, ca) = disk(x, Vec3::X);
    let (nb, rb, cb) = disk(y, Vec3::X * -1.);
    let delta = b.pos - a.pos;
    let dv = b.vel - a.vel;
    let depth = encounter::support(x, y, encounter::SUPPORT_BAND).map_or(f64::NAN, |(_, g)| -g);
    let data = numbers(&[
        f.time,
        dt,
        t,
        delta.x,
        delta.y,
        delta.z,
        dv.x,
        dv.y,
        dv.z,
        a.spin.z,
        b.spin.z,
        a.props.mass,
        b.props.mass,
        ra,
        rb,
        na.x,
        na.y,
        na.z,
        nb.x,
        nb.y,
        nb.z,
        ca.x,
        ca.y,
        ca.z,
        cb.x,
        cb.y,
        cb.z,
        depth,
        x.overlap(y, Vec3::X),
    ]);
    write(2, format!("{label},{data}"));
}

fn forced(f: &Flight, dt: f64, reverse: bool) {
    let [mut a, mut b] = [0, 1].map(|k| f.collider(k).test_piece(0));
    b.center = b.center - a.center;
    b.velocity = b.velocity - a.velocity;
    a.center = Vec3::ZERO;
    a.velocity = Vec3::ZERO;
    if reverse {
        std::mem::swap(&mut a, &mut b);
    }
    let velocity =
        |h: Touch| b.velocity - a.velocity + b.spin.cross(h.arm_b) - a.spin.cross(h.arm_a);
    mark("forced");
    let result = first_contact(
        &UniformSweep::new(&a, &b),
        [dt; 2],
        true,
        || None,
        velocity,
        velocity,
    );
    cast(dt, &result);
}

#[test]
#[ignore = "fixed T-22 spin diagnostic"]
fn rotating_caps() {
    let root = std::path::PathBuf::from(std::env::var("CAP_OUT").unwrap());
    let mut files=[
        ("points","kind,at,toi,depth,nx,ny,nz,ax,ay,az,bx,by,bz,opening,push,jx,jy,jz"),
        ("casts","route,result,dt,toi,depth"),
        ("states","phase,time,dt,decision,dx,dy,dz,vx,vy,vz,spin_a,spin_b,ma,mb,ra,rb,nax,nay,naz,nbx,nby,nbz,cax,cay,caz,cbx,cby,cbz,depth,axis_x")
    ].map(|(name,header)|{
        let mut file=File::create_new(root.join(format!("{name}.csv"))).unwrap();
        writeln!(file,"id,spin,speed,request,mode,seq,{header}").unwrap();
        file
    });
    let tank = Craft::decode("KSP7 0 Ba").unwrap();
    let mut base = Flight::try_new(&tank).unwrap();
    base.rendezvous_test(&tank, Approach::Formation).unwrap();
    base.set_sas(false);
    let distance = base.collider(0).reach(Vec3::X) + base.collider(1).reach(Vec3::X * -1.);
    let shift = base.pos + Vec3::X * distance - base.debris[0].pos;
    base.debris[0].displace(shift);
    assert!(base.supports.is_empty() && base.time == 0. && (distance - 1.7).abs() < 1e-6);
    for id in [0, 1] {
        for (spin, speed) in [
            (-1., 0.),
            (1., 0.),
            (0., 0.),
            (-1., 1.),
            (1., 1.),
            (-1., -0.05),
            (1., -0.05),
        ] {
            for dt in [0.005843, 0.0001, 0.00025] {
                if dt < 0.005 && (speed != 0. || spin == 0.) {
                    continue;
                }
                let mut f = base.clone();
                f.debris[0].vel = f.vel + Vec3::X * speed;
                let v = f.collider(id);
                let turn = v
                    .basis
                    .world(v.props.inertia.body.apply(v.basis.local(Vec3::Z * spin)));
                if id == 0 {
                    f.attitude.momentum = turn;
                } else {
                    f.debris[0].add_turn(turn);
                }
                assert!((f.collider(id).spin - Vec3::Z * spin).len() < 1e-12);
                for mode in ["forward", "reverse", "live"] {
                    LOG.with_borrow_mut(|l| l.enabled = true);
                    if mode == "live" {
                        state("start", &f, 0., 0.);
                        f.step_to(dt);
                        state("publish", &f, 0., 0.);
                        assert_eq!(f.time, dt);
                        assert!(f.debris[0].time == dt && !f.encounters.limited);
                    } else {
                        forced(&f, dt, mode == "reverse");
                    }
                    let log = LOG.with_borrow_mut(std::mem::take);
                    for (seq, (index, line)) in log.records.into_iter().enumerate() {
                        writeln!(files[index], "{id},{spin},{speed},{dt},{mode},{seq},{line}")
                            .unwrap();
                    }
                }
            }
        }
    }
}
