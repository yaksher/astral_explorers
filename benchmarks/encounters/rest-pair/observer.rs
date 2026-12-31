//! Diagnostic child module of flight::intercraft, only in a private test archive.
use super::*;
use crate::pilot::{Command, Run, Sticks};
use crate::recording::{Session, Start, StrikeSpeed};
use std::{
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufWriter, Write},
};
#[path = "trace.rs"]
mod trace;

#[derive(Debug, Clone)]
pub(in crate::flight) enum Record {
    State(String),
    Ground(String),
    Row(String),
    Shape(String),
    Selection(String),
    Floor(String),
    Limit(String),
    Grid(String),
}

fn vec(v: Vec3) -> String {
    format!("{},{},{}", v.x, v.y, v.z)
}

fn clearance(terrain: &Terrain, time: f64, at: Vec3) -> String {
    let up = at.normalized();
    let b = Body::Earth;
    let h = at.len() - b.radius();
    let full = h - terrain.levels(b, up, time).floor;
    let substrate = h - terrain.for_contact(true).levels(b, up, time).floor;
    format!(
        "{},{full},{substrate}",
        vec(ground::site_position(at, time))
    )
}

// Sample the displaced barrel independently of the solver's chosen contact.
pub(in crate::flight) fn grid(phase: &str, v: &View<'_>, t: f64, terrain: &Terrain) -> Vec<Record> {
    use encounter::CrossSection::Disk;
    let mut out = Vec::new();
    if !(44.67..44.69).contains(&t) || v.hull.solids().len() != 1 {
        return out;
    }
    let piece = v.test_piece(0).piece;
    let Disk { axis, .. } = piece.cross_section(Vec3::ZERO) else {
        unreachable!()
    };
    let u = axis.cross(Vec3::Y).normalized();
    let w = axis.cross(u);
    let arc = Arc::new(v.body, t, v.pos, v.vel, None);
    let patch = arc
        .contact_patch(v.hull.radius(v.props.center), terrain)
        .unwrap();
    let disk = |p| {
        let Disk { center, radius, .. } = piece.cross_section(p) else {
            unreachable!()
        };
        (center, radius)
    };
    let lo = disk(axis * -100.).0;
    let hi = disk(axis * 100.).0;
    for i in 0..9 {
        let (c, radius) = disk(lo + (hi - lo) * (i as f64 / 8.));
        for j in 0..64 {
            let (s, k) = (std::f64::consts::TAU * (j as f64 / 64.)).sin_cos();
            let at = arc.local.r + (c + (u * k + w * s) * radius);
            out.push(Record::Grid(format!(
                "{t},{phase},{i},{j},{},{}",
                clearance(terrain, t, at),
                patch.tangent(at).1
            )));
        }
    }
    out
}

pub(super) fn limit(v: &View<'_>, arc: Arc, supported: bool, journal: &Terrain) -> Record {
    let gap = |terrain: &Terrain| {
        arc.contact_patch(v.hull.radius(v.props.center), terrain)
            .map_or(f64::INFINITY, |patch| {
                v.hull
                    .clearance(patch, arc.local.r, v.basis, v.props.center, v.gears)
            })
    };
    Record::Limit(format!(
        "{},{supported},{},{}",
        arc.time,
        gap(journal),
        gap(journal.for_contact(true))
    ))
}

pub(in crate::flight) fn sample(phase: &str, v: &View<'_>, t: f64, terrain: &Terrain) -> Record {
    let body = v.body;
    assert_eq!(body, Body::Earth);
    let arc = Arc::new(body, t, v.pos, v.vel, None);
    let r = arc.local.r;
    let rot = body.rotation();
    let fixed = |a| rot.carry(a, -t);
    let p = ground::site_position(r, t);
    let carry = body.surface_velocity(r);
    let speed = arc.local.v - carry;
    let spin = v.spin - rot.spin();
    let mass = v.props.mass;
    let w = v.basis.local(spin);
    let k = 0.5 * mass * speed.dot(speed);
    let s = 0.5 * w.dot(v.props.inertia.body.apply(w));
    let h = r.len() - body.radius();
    let u = mass * h * (body.mu() / body.radius()) / r.len();
    let pad = body.surface_velocity(Vec3::Y * body.radius());
    let cf = -0.5 * mass * (carry.dot(carry) - pad.dot(pad));
    let (gap, n) = arc
        .contact_patch(v.hull.radius(v.props.center), terrain)
        .map_or((f64::INFINITY, Vec3::ZERO), |patch| {
            (
                v.hull.clearance(patch, r, v.basis, v.props.center, v.gears),
                patch.tangent(r).0,
            )
        });
    let bed = terrain.height(body, r.normalized(), t);
    let quiet = ground::quiet(speed, spin);
    let vel = vec(fixed(speed));
    let omega = vec(fixed(spin));
    let nose = vec(fixed(v.basis.nose));
    let right = vec(fixed(v.basis.right));
    let normal = vec(fixed(n));
    Record::State(format!(
        "{t},{phase},{mass},{},{vel},{omega},{nose},{right},{k},{s},{u},{cf},{gap},{normal},{bed},{quiet},{},{},{},{},{}",
        vec(p),
        v.rest,
        v.thrust,
        v.field.mode().active(),
        v.gear.requested(),
        carry.len()
    ))
}

const IDS: [usize; 2] = [10, 11];

fn shape(f: &Flight, phase: &str) -> Record {
    let [a, b] = IDS.map(|id| f.collider(id));
    let mut best = f64::INFINITY;
    let mut data = String::new();
    let mut count = 0;
    for (i, x) in a.hull.solids().iter().enumerate() {
        let Some((pa, _)) = a.contact_piece(a.contact_feature(i, x.slot)) else {
            continue;
        };
        for (j, y) in b.hull.solids().iter().enumerate() {
            let Some((pb, _)) = b.contact_piece(b.contact_feature(j, y.slot)) else {
                continue;
            };
            count += 1;
            if let Some((hit, d)) = encounter::support(pa, pb, SLOP)
                && d < best
            {
                best = d;
                let n = hit.normal;
                let delta = pb.center - pa.center;
                let point = hit.arm_a;
                let v = b.vel - a.vel
                    + b.surface_at(y.slot, b.contact_feature(j, y.slot), point - delta)
                    - a.surface_at(x.slot, a.contact_feature(i, x.slot), point);
                let fixed = |v| a.body.rotation().carry(v, -f.time);
                data = format!(
                    "{i},{j},{:?},{:?},{},{},{},{},{},{},{:?}|{:?}",
                    a.hull.member(x.slot).0,
                    b.hull.member(y.slot).0,
                    -v.dot(n),
                    vec(fixed(n)),
                    vec(fixed(point)),
                    vec(delta),
                    vec(n),
                    a.hull.damage[x.slot],
                    pa.piece,
                    pb.piece
                );
            }
        }
    }
    Record::Shape(format!("{},{phase},{count},{best},{data}", f.time))
}

pub(super) fn after(f: &mut Flight, phase: &str) {
    for id in IDS {
        let s = sample(phase, &f.collider(id), f.time, &f.terrain);
        f.piece_mut(id).trace.as_mut().unwrap().push(s);
    }
    if phase != "kick" {
        let sh = shape(f, phase);
        f.piece_mut(10).trace.as_mut().unwrap().push(sh);
    }
}

pub(super) fn before(
    w: &Workspace,
    f: &mut Flight,
    mutual: usize,
    dt: f64,
    sustained: bool,
) -> bool {
    if f.body_count() <= 11
        || f.ship(10).is_some()
        || f.piece(10).trace.is_none()
        || !(w.frames[10].involved || w.frames[11].involved)
    {
        return false;
    }
    after(f, "solve");
    let rot = Body::Earth.rotation();
    let t = f.time;
    let fixed = |v| rot.carry(v, -t);
    for (i, c) in w.contacts.iter().enumerate() {
        let [a, b] = c.ids;
        if !IDS.contains(&a) && !IDS.contains(&b) {
            continue;
        }
        let n = c.hit.normal;
        let (impulse, work, _) = c.result(&w.motion);
        let rel = c.relative(&w.motion);
        let kind = if i < mutual { "pair" } else { "floor" };
        if i >= mutual {
            let v = f.collider(b);
            let arc = Arc::new(v.body, t, v.pos, v.vel, None);
            let at = arc.local.r + c.hit.arm_b;
            let patch = arc
                .contact_patch(v.hull.radius(v.props.center), &f.terrain)
                .unwrap();
            let log = Record::Floor(format!(
                "{t},{b},{},{},{}",
                c.push,
                clearance(&f.terrain, t, at),
                patch.tangent(at).1
            ));
            f.piece_mut(10).trace.as_mut().unwrap().push(log);
        }
        let row = Record::Row(format!(
            "{},{dt},{sustained},{kind},{a},{b},{},{},{},{},{},{work},{},{},{},{},{},{},{},{},{},{},{},{}",
            f.time,
            c.hit.penetration,
            c.closing(),
            rel.dot(n),
            c.rebound,
            c.push,
            c.loss,
            c.drive.len(),
            vec(fixed(impulse)),
            vec(fixed(n)),
            vec(fixed(c.hit.arm_b)),
            vec(fixed(c.before)),
            vec(fixed(rel)),
            c.features[0].index(),
            c.features[1].index(),
            c.axes[0].len(),
            c.axes[1].len(),
            c.slide.len()
        ));
        f.piece_mut(10).trace.as_mut().unwrap().push(row);
    }
    true
}

fn digest(f: &Flight) -> u64 {
    let mut hash = DefaultHasher::new();
    for ship in f.ships() {
        bincode::serialize(ship).unwrap().hash(&mut hash);
        trace::digest(ship).hash(&mut hash);
    }
    f.terrain().encode().hash(&mut hash);
    hash.finish()
}

fn prepare(case: &str) -> Run {
    let craft = Craft::lunar();
    let mut f = Flight::try_new(&craft).unwrap();
    if case == "fly" {
        f.launch();
        f.set_throttle(1.);
        f.set_sas(true);
    } else {
        f.set_autopilot(false);
        f.launch();
        f.set_throttle(0.);
        f.set_sas(false);
        f.step(CONTROL_DT);
        assert_eq!(f.status, Status::Landed);
        let up = f.pos.normalized();
        let height = f64::from(craft.check().size.height());
        let id = f.add_ship(&craft, Site::Apron).unwrap();
        f.focus_ship(id).unwrap();
        f.nose_test();
        let nose = f.center_altitude() - f.altitude();
        f.pos = up * (Body::Earth.radius() + height + nose + 1.);
        f.vel = f.body.surface_velocity(f.pos) - up * case.parse::<f64>().unwrap();
    }
    Run::new(f)
}

#[test]
#[ignore = "records a requested control or the late contact sequence"]
fn follow() {
    let var = |s| std::env::var(s).unwrap();
    let out = std::path::PathBuf::from(var("REST_OUT"));
    let mode = var("REST_MODE");
    let case = var("REST_CASE");
    let ticks = var("REST_TICKS").parse::<usize>().unwrap();
    let file = |name: &str, header: &str| {
        let mut log = BufWriter::new(File::create_new(out.join(name)).unwrap());
        writeln!(log, "{header}").unwrap();
        log
    };
    let mut calls = file(
        "calls.csv",
        "tick,call,start,request,end,trials,refinements,casts,batches,candidates,starts,edits,debris,parked,hits,state",
    );
    let mut events = file("events.csv", "tick,call,time,a,b,closing,impulse,joules");
    let mut state = file(
        "states.csv",
        "tick,call,id,time,phase,mass,x,y,z,vx,vy,vz,wx,wy,wz,nx,ny,nz,rx,ry,rz,k,spin,u,cf,gap,tx,ty,tz,bed,quiet,parked,thrust,mode,gear,carry",
    );
    let mut bed = file(
        "bed.csv",
        "tick,call,id,time,dt,touch,speed,restitution,supported,points,separating,continuous,slow,wall,buildings,raw,project,direct,substrate,tangent",
    );
    let mut rows = file(
        "rows.csv",
        "tick,call,time,dt,sustained,kind,a,b,depth,closing,end,rebound,push,work,loss,drive,jx,jy,jz,nx,ny,nz,x,y,z,bx,by,bz,ax,ay,az,i,j,mode_a,mode_b,slide",
    );
    let mut shapes = file(
        "shapes.txt",
        "tick,call,time,phase,count,gap,i,j,part_a,part_b,closing,fx,fy,fz,px,py,pz,dx,dy,dz,nx,ny,nz,damage_a,shapes",
    );
    let mut selection = file(
        "selection.csv",
        "tick,call,id,start,time,high,full,same,revs,base_revs",
    );
    let mut floor = file(
        "floor.csv",
        "tick,call,time,id,push,x,y,z,direct,substrate,tangent",
    );
    let mut limits = file("limits.csv", "tick,call,id,time,supported,full,substrate");
    let mut grid = file(
        "grid.csv",
        "tick,call,id,time,phase,ring,azimuth,x,y,z,direct,substrate,tangent",
    );
    let mut run = prepare(&case);
    let mut first = 0;
    if let Some(path) = std::env::var_os("REST_SEED") {
        assert!(mode == "common" && case == "500");
        first = var("REST_BEGIN").parse().unwrap();
        let bytes = std::fs::read(path).unwrap();
        let session = Session::from_snapshot(&bytes).unwrap();
        assert_eq!(session.snapshot().unwrap(), bytes);
        run = session.run().clone();
        run.suspended = false;
        let expected = (0..=first).fold(0., |t, _| t + CONTROL_DT);
        assert_eq!(run.sim.time, expected);
    }
    let mut target = run.sim.time;
    for tick in first..ticks {
        if mode == "common"
            && case == "500"
            && first == 0
            && matches!(tick, 600 | 2675 | 3004 | 3658 | 4816 | 7190)
        {
            // Use the matching two-vessel roster without drawing cosmetic seeds.
            let base = Session::recorded(Craft::lunar(), Start::SaturnStrike(StrikeSpeed::Mps500))
                .unwrap();
            let mut saved = run.clone();
            saved.suspended = true;
            let bytes = base.preview(saved).snapshot().unwrap();
            assert_eq!(
                Session::from_snapshot(&bytes).unwrap().snapshot().unwrap(),
                bytes
            );
            std::fs::write(out.join(format!("{tick}.kss")), bytes).unwrap();
        }
        if case == "fly" && tick == 120 {
            if mode == "game" {
                run.command(Command::Sticks(Sticks {
                    pitch: 1,
                    ..Default::default()
                }));
            } else {
                run.sim.steer(1., 0., 0.);
            }
        }
        target = if mode == "common" {
            target
        } else {
            run.sim.time
        } + CONTROL_DT;
        let mut call = 0;
        loop {
            let start = run.sim.time;
            let active = case == "500" && mode == "common" && tick >= 600;
            if active {
                for id in IDS {
                    let p = run.sim.piece_mut(id);
                    assert!(p.trace.replace(Vec::new()).is_none());
                }
                after(&mut run.sim, "start");
            }
            if mode == "game" {
                run.tick();
            } else {
                run.sim.step_to(target);
            }
            let f = &mut run.sim;
            let e = f.encounters;
            assert!(start < f.time && f.time <= target && !e.limited);
            assert!(
                f.ships().all(|s| s.time == f.time) && f.debris().iter().all(|d| d.time == f.time)
            );
            let parked = f.debris().iter().filter(|d| d.parked()).count();
            writeln!(
                calls,
                "{tick},{call},{start},{target},{},{},{},{},{},{},{},{},{},{parked},{},{:016x}",
                f.time,
                e.trials,
                e.refinements,
                e.casts,
                e.batches,
                e.candidates,
                f.collision_starts().len(),
                f.terrain().revision(),
                f.debris().len(),
                f.collision_count,
                digest(f)
            )
            .unwrap();
            for c in f.collision_starts() {
                assert!((start..=f.time).contains(&c.time));
                let [a, b] = c.bodies;
                writeln!(
                    events,
                    "{tick},{call},{},{a},{b},{},{},{}",
                    c.time,
                    c.closing_speed,
                    c.impulse.len(),
                    c.dissipated
                )
                .unwrap();
            }
            if active {
                after(f, "publish");
                for id in IDS {
                    for record in f.piece_mut(id).trace.take().unwrap() {
                        match record {
                            Record::State(s) => writeln!(state, "{tick},{call},{id},{s}"),
                            Record::Ground(s) => writeln!(bed, "{tick},{call},{id},{s}"),
                            Record::Row(s) => writeln!(rows, "{tick},{call},{s}"),
                            Record::Shape(s) => writeln!(shapes, "{tick},{call},{s}"),
                            Record::Selection(s) => writeln!(selection, "{tick},{call},{id},{s}"),
                            Record::Floor(s) => writeln!(floor, "{tick},{call},{s}"),
                            Record::Limit(s) => writeln!(limits, "{tick},{call},{id},{s}"),
                            Record::Grid(s) => writeln!(grid, "{tick},{call},{id},{s}"),
                        }
                        .unwrap();
                    }
                }
            }
            if mode != "common" || f.time == target {
                break;
            }
            call += 1;
            assert!(call < 32);
        }
    }
    std::fs::write(out.join("last.ter"), run.sim.terrain().encode()).unwrap();
}
