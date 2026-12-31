//! Private unit test installed as flight::intercraft::spin_entry by run.py.
use super::*;
use std::cell::RefCell;
#[path = "replay.rs"]
mod replay;
type Wrench = (Vec3, Vec3, usize, Vec3, Vec3);

#[derive(Default, Clone, Debug, PartialEq)]
struct Side {
    impulse: Vec3,
    moment: Vec3,
    strikes: usize,
    budget: f64,
    pulse: f64,
    lost: f64,
    damping: f64,
    peak: f64,
    set: f64,
    plastic: f64,
    damage: f64,
    seized: usize,
    clips: usize,
    clip_time: f64,
    first_set: f64,
    internal_j: Vec3,
    internal_m: Vec3,
}

#[derive(Default)]
struct Trace {
    active: bool,
    skip: bool,
    bypassed: usize,
    solves: usize,
    passes: usize,
    attempts: usize,
    accepted: usize,
    handoffs: usize,
    transmitted: usize,
    t: f64,
    release: Option<f64>,
    peak: f64,
    loss: f64,
    side: [Side; 2],
    history: Vec<replay::Step>,
}

struct Seed {
    world: Box<Flight>,
    scratch: Workspace,
    dt: f64,
    sustained: bool,
}

thread_local! {
    static TRACE: RefCell<Trace> = RefCell::default();
    static SEED: RefCell<Option<Seed>> = const { RefCell::new(None) };
}

fn trace(f: impl FnOnce(&mut Trace)) {
    TRACE.with_borrow_mut(|t| {
        if t.active {
            f(t)
        }
    })
}

pub(super) fn resolve(w: &Workspace, world: &Flight, dt: f64, sustained: bool) {
    trace(|t| {
        t.solves += 1;
        if t.solves == 1 {
            assert!(w.reserved.is_none() && w.loaded.is_empty() && w.pressures.is_empty());
            if SEED.with_borrow(|s| s.is_some()) {
                return;
            }
            SEED.with_borrow_mut(|seed| {
                let mut scratch = w.clone();
                scratch.contacts = w.contacts.clone();
                *seed = Some(Seed {
                    world: Box::new(world.clone()),
                    scratch,
                    dt,
                    sustained,
                });
            });
        }
    })
}

pub(super) fn prepared(patch: &[Constraint], f: &Flight) {
    trace(|t| {
        if t.solves != 1 {
            return;
        }
        assert_eq!(patch.len(), 4);
        let first = &patch[0];
        let n = first.hit.normal;
        let a = f.collider(0);
        let b = f.collider(1);
        assert!(a.basis.nose.dot(n) > 0.999999 && b.basis.nose.dot(n) < -0.999999);
        let mut mean = Vec3::ZERO;
        for (k, c) in patch.iter().enumerate() {
            assert_eq!(c.ids, [0, 1]);
            assert_eq!(c.slots, first.slots);
            assert_eq!(c.features, first.features);
            assert_eq!(c.hit.normal, n);
            assert_eq!(c.rebound, 0.);
            let x = c.hit.arm_a;
            let y = c.hit.arm_b;
            assert!((x - y - (b.pos - a.pos)).len() < 1e-10);
            assert!(patch[..k].iter().all(|p| (p.hit.arm_a - x).len() > 1e-4));
            mean = mean + x * 0.25;
            println!(
                "rim,{k},{},{},{},{},{},{},{},{},{},{},{}",
                c.slots[0],
                c.slots[1],
                c.features[0].index,
                c.features[1].index,
                x.x,
                x.y,
                x.z,
                y.x,
                y.y,
                y.z,
                c.closing()
            );
        }
        println!(
            "prepared,{},{},{},{},{},{},{},{},{},{}",
            n.x,
            n.y,
            n.z,
            mean.cross(n).len(),
            (mean - (b.pos - a.pos)).cross(n).len(),
            a.spin.len(),
            b.spin.len(),
            a.spin.dot(n),
            b.spin.dot(n),
            first.rebound
        );
        assert!(mean.cross(n).len() < 1e-4 && (mean - (b.pos - a.pos)).cross(n).len() < 1e-4);
    })
}

pub(super) fn bypass() -> bool {
    TRACE.with_borrow_mut(|t| {
        if t.active && t.skip && t.solves == 1 {
            t.bypassed += 1;
            true
        } else {
            false
        }
    })
}

pub(super) fn clearance() {
    trace(|t| t.passes += 1)
}
pub(super) fn attempt() {
    trace(|t| t.attempts += 1)
}
pub(super) fn handoff() {
    trace(|t| t.handoffs += 1)
}
pub(super) fn transmitted(source: Option<usize>) {
    trace(|t| {
        assert!(source.is_none());
        t.transmitted += 1;
    })
}

pub(super) fn deliver(id: usize, hit: &Strike) {
    trace(|t| {
        let s = &mut t.side[id];
        s.impulse = s.impulse + hit.impulse;
        s.moment = s.moment + hit.arm.cross(hit.impulse);
        s.budget += hit.joules;
        s.strikes += 1;
    })
}

pub(super) fn sample(f: &Flight) {
    trace(|t| {
        if t.solves == 0 || f.time <= t.t {
            return;
        }
        t.t = f.time;
        for (side, ship) in t.side.iter_mut().zip(f.ships()) {
            let s = &ship.stress;
            side.pulse += s.pulse_work;
            side.lost += s.pulse_loss;
            side.damping += s.damping_loss;
            side.peak = side.peak.max(s.utilization);
            side.set = side.set.max(s.permanent);
            side.plastic = side.plastic.max(s.plastic_energy);
            side.damage = side.damage.max(s.damage);
            side.seized += s.seized.len();
            if s.permanent > 0. && side.first_set == 0. {
                side.first_set = f.time;
            }
            if s.spin_clip > 0 && side.clips == 0 {
                side.clip_time = f.time;
            }
            side.clips += s.spin_clip;
            side.internal_j = side.internal_j + s.spin_j;
            side.internal_m = side.internal_m + s.spin_m;
        }
    });
}

pub(super) fn accepted(f: &Flight, h: f64, normal: f64, loss: f64, loads: [Wrench; 2]) {
    sample(f);
    trace(|t| {
        t.accepted += 1;
        t.peak = t.peak.max(normal);
        t.loss += loss;
        t.history.push(replay::Step {
            end: f.time,
            h,
            normal,
            loads,
        });
        for (s, (force, torque, slot, local, couple)) in t.side.iter_mut().zip(loads) {
            assert_eq!(slot, 0);
            s.internal_j = s.internal_j + local * h;
            s.internal_m = s.internal_m + couple * h;
            s.impulse = s.impulse + force * h;
            s.moment = s.moment + torque * h;
        }
        if !f.compression_active() {
            t.release = Some(f.time);
            record(t, f, "release");
        }
    });
}

fn record(t: &Trace, f: &Flight, phase: &str) {
    if let Some(hit) = f.last_collision {
        println!(
            "state,{phase},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            f.time,
            f.collision_count,
            f.debris.len(),
            t.solves,
            t.bypassed,
            t.passes,
            t.attempts,
            t.accepted,
            t.handoffs,
            t.transmitted,
            t.peak,
            t.loss,
            hit.closing_speed,
            hit.impulse.x,
            hit.impulse.y,
            hit.impulse.z,
            hit.dissipated,
            (f.companions[0].vel - f.vel).dot((f.companions[0].pos - f.pos).normalized())
        );
    }
    for (i, ship) in f.ships().enumerate() {
        let a = &t.side[i];
        let s = &ship.stress;
        let u = a.internal_j;
        let v = a.internal_m;
        println!(
            "internal,{phase},{i},{},{},{},{},{},{},{},{},{}",
            a.clips, a.clip_time, a.first_set, u.x, u.y, u.z, v.x, v.y, v.z
        );
        let j = a.impulse;
        let l = a.moment;
        let tail = ship
            .ground
            .pending
            .iter()
            .fold(Vec3::ZERO, |v, p| v + p.force);
        let count = ship.display_group().instances.len();
        let jam = (0..count).filter(|&k| ship.jammed(k)).count();
        let stored = s.vibration_energy + s.elastic_energy;
        println!(
            "body,{phase},{i},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            ship.mass(),
            count,
            ship.topology_revision(),
            jam,
            s.permanent,
            s.plastic_energy,
            s.damage,
            a.set,
            a.plastic,
            a.damage,
            a.seized,
            a.peak,
            a.strikes,
            j.x,
            j.y,
            j.z,
            l.x,
            l.y,
            l.z,
            a.budget,
            a.pulse,
            a.lost,
            ship.pending_work(),
            tail.len(),
            stored,
            a.damping,
            ship.vel.x,
            ship.vel.y,
            ship.vel.z,
            ship.angular_momentum().x,
            ship.angular_momentum().y,
            ship.angular_momentum().z
        );
    }
}

fn start(skip: bool, t: f64) {
    TRACE.set(Trace {
        active: true,
        skip,
        t,
        ..Trace::default()
    })
}

fn run(seed: &Seed, live: &Flight, skip: bool, hz: usize) -> Trace {
    println!("arm,{skip},{hz}");
    let mut f = seed.world.clone();
    let mut work = seed.scratch.clone();
    work.contacts = seed.scratch.contacts.clone();
    start(skip, f.time);
    work.resolve(&mut f, seed.dt, seed.sustained);
    f.contacts = work;
    let over = seed.world.collider(0).spin.len() > compression::ENTRY_SPIN;
    let joined = f.compression_active();
    trace(|t| {
        t.skip = false;
        record(t, &f, "entry");
        assert_eq!(t.bypassed, usize::from(skip && over));
        if !joined {
            t.release = Some(f.time);
            record(t, &f, "release")
        }
    });
    if !skip || !over {
        assert_eq!(f.last_collision, live.last_collision);
        assert_eq!(joined, live.compression_active());
        for (a, b) in f.ships().zip(live.ships()) {
            assert_eq!(
                (a.pos, a.vel, a.angular_momentum(), a.pending_work()),
                (b.pos, b.vel, b.angular_momentum(), b.pending_work())
            );
        }
    }
    assert_eq!(joined, !over || skip);
    for tick in 1..=hz {
        let end = TRACE.with_borrow(|t| t.release.map_or(f64::INFINITY, |r| r + 0.125));
        let target = (seed.world.time + tick as f64 / hz as f64).min(end);
        f.step_to(target);
        assert_eq!(f.time, target);
        assert_eq!(f.companions[0].time, target);
        assert!(!f.encounters.limited);
        sample(&f);
        if target == end {
            trace(|t| {
                record(t, &f, "tail");
                assert_eq!(t.handoffs, 0);
                assert_eq!(t.transmitted, t.side[0].strikes + t.side[1].strikes);
                assert!((t.side[0].impulse + t.side[1].impulse).len() < 1e-6);
                t.active = false;
            });
            return TRACE.take();
        }
    }
    panic!("no release");
}

#[test]
fn paired_cutoff() {
    let hz = std::env::var("SPIN_HZ").map_or(120, |v| v.parse::<usize>().unwrap());
    for speed in [0.5, 1., 1.8] {
        for spin in [0.0199, 0.0201] {
            if hz > 120 && (spin < compression::ENTRY_SPIN || speed < 1.) {
                continue;
            }
            println!("\ncase,{speed},{spin}");
            let mut live = fleet::workload::closing_pair([500, 50], speed);
            let right = [
                live.attitude.basis.right,
                live.companions[0].attitude.basis.right,
            ];
            for i in 0..2 {
                let ship = live.ship_mut(i).unwrap();
                assert!(!ship.sas() && !ship.rcs());
                let basis = ship.attitude.basis;
                let inertia = ship.airframe.properties(&ship.stages).inertia;
                ship.attitude.momentum =
                    basis.world(inertia.body.apply(basis.local(Vec3::X * spin)));
                ship.displace(Vec3::ZERO);
            }
            start(false, live.time);
            // Base-rate seeks stop on the first live collision while respecting
            // the finite trial budget of a single warp command.
            for tick in 1..=600 {
                let target = tick as f64 / 120.;
                live.time_warp_to(target, 1.);
                if live.last_collision.is_some() {
                    break;
                }
                assert!(
                    live.time == target && !live.encounters.limited,
                    "stopped at {} before {target}: {:?}",
                    live.time,
                    live.encounters
                );
            }
            println!(
                "approach,{},{},{},{}",
                live.time,
                live.collision_count,
                live.compression_active(),
                live.encounters.limited
            );
            let hit = live.last_collision.unwrap();
            assert_eq!(hit.bodies, [0, 1]);
            assert_eq!(hit.time, live.time);
            let high = spin > compression::ENTRY_SPIN;
            assert_eq!(live.compression_active(), !high);
            trace(|t| {
                record(t, &live, "live");
                t.active = false;
            });
            SEED.with_borrow(|s| {
                let seed = s.as_ref().unwrap();
                assert_eq!(seed.world.time, live.time);
                let n = seed.scratch.contacts[0].hit.normal;
                for (i, initial) in right.iter().enumerate() {
                    let v = seed.world.collider(i);
                    let angle = initial
                        .cross(v.basis.right)
                        .dot(n)
                        .atan2(initial.dot(v.basis.right));
                    println!(
                        "pose,{i},{},{},{},{},{},{},{},{},{},{}",
                        seed.world.time,
                        angle,
                        spin * seed.world.time,
                        v.spin.x,
                        v.spin.y,
                        v.spin.z,
                        v.pos.x,
                        v.pos.y,
                        v.pos.z,
                        v.spin.dot(n)
                    );
                    assert!((v.spin - Vec3::X * spin).len() < 1e-6);
                    assert_eq!(v.spin.len() > compression::ENTRY_SPIN, high);
                    assert!((angle - spin * seed.world.time).abs() < 1e-5);
                }
                record(&Trace::default(), &seed.world, "initial");
                let ordinary = run(seed, &live, false, hz);
                let pressure = run(seed, &live, true, hz);
                if std::env::var_os("SPIN_MATCH").is_some() {
                    replay::compare(seed, &live, &ordinary, &pressure, hz);
                }
            });
            SEED.set(None);
        }
    }
}
