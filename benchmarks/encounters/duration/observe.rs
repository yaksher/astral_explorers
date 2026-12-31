//! Inserted in the private intercraft test module only.
use super::*;
use crate::craft::structure::duration::{ADVANCES, LOADED, SOLVES, WIDTH};
use std::{
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

#[derive(Default)]
pub(super) struct Ledger {
    origin: Vec3,
    m: f64,
    p: Vec3,
    l: Vec3,
    energy: f64,
    pending: f64,
    elastic: f64,
    vibration: f64,
    largest: f64,
    couple: f64,
    damage: usize,
    lost: usize,
    joints: usize,
    topology: String,
}

fn totals(f: &Flight, origin: Vec3) -> Ledger {
    let mut s = Ledger {
        origin,
        ..Default::default()
    };
    for id in 0..f.body_count() {
        let view = f.collider(id);
        let pending = if let Some(ship) = f.ship(id) {
            &ship.ground.pending[..ship.display_group().instances.len()]
        } else {
            f.piece(id).duration_tail()
        };
        for p in pending {
            s.largest = s.largest.max(p.force.len());
            s.couple = s.couple.max(p.torque.len());
        }
        let (spin, stress, pending, damage, members, folds, joints) = if let Some(ship) = f.ship(id)
        {
            (
                ship.angular_momentum(),
                ship.stress.clone(),
                ship.pending_work(),
                ship.impact_damage(),
                ship.display_group().instances.as_slice(),
                ship.part_crush(),
                ship.attachment_loads().len(),
            )
        } else {
            let d = f.piece(id);
            (
                d.angular_momentum(),
                d.stress().unwrap_or_default(),
                d.pending_work(),
                d.impact_damage(),
                d.instances(),
                d.part_crush(),
                d.attachment_loads().count(),
            )
        };
        let p = view.vel * view.props.mass;
        s.p = s.p + p;
        s.l = s.l + spin + (view.pos - origin).cross(p);
        s.m += view.props.mass;
        s.energy += 0.5 * (p.dot(view.vel) + spin.dot(view.spin));
        s.elastic += stress.elastic_energy;
        s.vibration += stress.vibration_energy;
        s.pending += pending;
        s.joints += joints;
        s.damage += damage.iter().filter(|&&x| x > 0).count();
        s.lost += damage.iter().filter(|&&x| x == 100).count();
        s.topology.push_str(&format!("|{id}-{joints}"));
        for (i, p) in members.iter().enumerate() {
            let section = folds.get(i).map_or(ShellSection::Whole, |x| x.section);
            s.topology
                .push_str(&format!(" {}:{:?}:{section:?}", p.index, p.part));
        }
    }
    s
}

// Inspect the first loaded intercraft patch before wear can change
// inertia or release panels. Include any simultaneous floor support.
static FIRST: AtomicBool = AtomicBool::new(false);
pub(super) fn begin(f: &Flight, rows: &[Constraint]) -> Option<Ledger> {
    if FIRST.load(Relaxed)
        || !rows
            .iter()
            .any(|c| c.ids[0] < f.body_count() && c.push > 0. && c.closing() > 0.25)
        || std::env::var_os("DURATION_OUT").is_none()
    {
        return None;
    }
    FIRST.store(true, Relaxed);
    Some(totals(f, f.pos))
}

fn output(name: &str) -> File {
    let dir = PathBuf::from(std::env::var_os("DURATION_OUT").unwrap());
    File::create(dir.join(name)).unwrap()
}

pub(super) fn transfer(old: Ledger, f: &Flight, rows: &[Constraint], motion: &[Motion]) {
    let now = totals(f, old.origin);
    let mut external = Vec3::ZERO;
    let mut moment = Vec3::ZERO;
    let mut support = 0.;
    let mut loss = 0.;
    for c in rows {
        let [a, b] = c.ids;
        let j = c.impulse();
        if a >= f.body_count() {
            external = external + j;
            moment = moment + (f.collider(b).pos - old.origin + c.hit.arm_b).cross(j);
            support += j.dot(motion[a].at(c.hit.arm_a, Vec3::ZERO));
        }
        loss += c.loss;
    }
    let dm = now.m - old.m;
    let dp = (now.p - old.p - external).len();
    let dl = (now.l - old.l - moment).len();
    let de = now.energy - old.energy + now.vibration - old.vibration + loss - support;
    let mut log = output("transfer.csv");
    writeln!(
        log,
        "time_s,rows,mass_kg,dm_kg,support_ns,dp_ns,dl_nms,loss_j,support_j,de_j,added_budget_j"
    )
    .unwrap();
    writeln!(
        log,
        "{},{},{},{dm},{},{dp},{dl},{loss},{support},{de},{}",
        f.time,
        rows.len(),
        old.m,
        external.len(),
        now.pending - old.pending
    )
    .unwrap();
}

fn penetration(f: &Flight) -> f64 {
    let mut deepest = 0_f64;
    for a in 0..f.body_count() {
        let va = f.collider(a);
        for b in a + 1..f.body_count() {
            let vb = f.collider(b);
            if (va.pos - vb.pos).len()
                > va.hull.radius(va.props.center) + vb.hull.radius(vb.props.center) + 0.5
            {
                continue;
            }
            let solids = |v: &View<'_>| {
                v.hull
                    .solids()
                    .iter()
                    .enumerate()
                    .filter_map(|(i, p)| {
                        v.contact_piece(v.contact_feature(i, p.slot))
                            .map(|(path, _)| path)
                    })
                    .collect::<Vec<_>>()
            };
            let bs = solids(&vb);
            for x in solids(&va) {
                for &y in &bs {
                    if let Some((_, depth)) = encounter::support(x, y, SLOP) {
                        deepest = deepest.max(-depth);
                    }
                }
            }
        }
    }
    deepest
}

// A main sweep can accept many smaller advances before publication.
// Skip any locally reserved coast whose pilot has no common pose here.
#[derive(Default)]
struct Screen {
    sampled: usize,
    skipped: usize,
    max: f64,
    when: f64,
}
thread_local! {
    static SCREEN: std::cell::RefCell<Option<Screen>> = const { std::cell::RefCell::new(None) };
}
pub(super) fn boundary(f: &Flight) {
    SCREEN.with_borrow_mut(|slot| {
        let Some(s) = slot else { return };
        if f.ships().any(|b| b.time != f.time) || f.debris.iter().any(|b| b.time != f.time) {
            s.skipped += 1;
            return;
        }
        s.sampled += 1;
        let depth = penetration(f);
        if depth > s.max {
            s.max = depth;
            s.when = f.time;
        }
    });
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Save(#[serde(with = "crate::flight::fleet_snapshot")] Flight);

#[test]
#[ignore = "private untimed observer"]
fn duration_capture() {
    assert_eq!(
        std::env::var("DURATION_SOURCE").unwrap(),
        env!("CARGO_MANIFEST_DIR")
    );
    let case = std::env::var("DURATION_CASE").unwrap();
    let aligned = std::env::var_os("DURATION_ALIGN").is_some();
    let restore = std::env::var_os("DURATION_RESTORE").is_some();
    let craft = Craft::lunar();
    let mut f = Flight::try_new(&craft).unwrap();
    let n = if case == "fly" {
        f.launch();
        f.set_throttle(1.);
        f.set_sas(true);
        1200
    } else {
        parked(&mut f, &craft, case.parse().unwrap()).unwrap();
        181
    };
    let origin = f.pos;
    let initial = f.time;
    let mut log = output("series.csv");
    let mut markers = output("markers.csv");
    let mut history = output("topology.txt");
    let mut events = output("starts.csv");
    let mut births = output("births.csv");
    let mut topology = String::new();
    let mut resumed = false;
    writeln!(log,"tick,end_s,calls,trials,refinements,casts,coupled_steps,batches,solves,width,advances,loaded,debris,edits,hits,parts_lost,damaged,destroyed,joints,shape,depth_m,mass_kg,px,py,pz,lx,ly,lz,kinetic_j,elastic_j,vibration_j,pending_j,release_j,loss_j,status,largest_ns,largest_nms,sampled,skipped,worst_m,worst_s").unwrap();
    writeln!(
        events,
        "tick,time_s,a,b,part_a,part_b,closing_m_s,jx,jy,jz,loss_j"
    )
    .unwrap();
    writeln!(births, "tick,time_s,index,members").unwrap();
    for tick in 0..n {
        if case == "fly" && tick == 120 {
            f.steer(1., 0., 0.);
        }
        let target = initial + (tick + 1) as f64 * CONTROL_DT;
        let mut stats = [0usize; 6];
        let mut release = 0.;
        let mut loss = 0.;
        SCREEN.set(Some(Screen::default()));
        for counter in [&SOLVES, &WIDTH, &ADVANCES, &LOADED] {
            counter.store(0, Relaxed);
        }
        loop {
            let before = f.time;
            let pieces = f.debris.len();
            f.step(if aligned { target - before } else { CONTROL_DT });
            boundary(&f);
            let w = f.encounters;
            assert!(
                f.time > before
                    && !w.limited
                    && f.ships().all(|s| s.time == f.time)
                    && f.debris.iter().all(|d| d.time == f.time)
            );
            if !aligned {
                markers::write(&mut markers, tick, before, &f);
            }
            for hit in f.collision_starts() {
                let [a, b] = hit.bodies;
                let [x, y] = hit.parts;
                let j = hit.impulse;
                writeln!(
                    events,
                    "{tick},{},{a},{b},{x:?},{y:?},{},{},{},{},{}",
                    hit.time, hit.closing_speed, j.x, j.y, j.z, hit.dissipated
                )
                .unwrap();
                loss += hit.dissipated;
            }
            for (index, d) in f.debris.iter().enumerate().skip(pieces) {
                writeln!(
                    births,
                    "{tick},{},{index},{}",
                    d.born_at(),
                    d.instances().len()
                )
                .unwrap();
            }
            for (sum, i) in stats.iter_mut().zip([
                1,
                w.trials,
                w.refinements,
                w.casts,
                w.coupled_steps,
                w.batches,
            ]) {
                *sum += i;
            }
            release += w.release.released;
            if !aligned || f.time >= target - 1e-13 {
                break;
            }
            assert!(stats[0] < 32);
        }
        if aligned {
            assert!((f.time - target).abs() < 1e-12);
        }
        let s = totals(&f, origin);
        if s.topology != topology {
            writeln!(history, "{tick} {} {}", f.time, s.topology).unwrap();
            topology.clone_from(&s.topology);
        }
        let mut h = DefaultHasher::new();
        topology.hash(&mut h);
        let shape = h.finish();
        let [calls, trials, refinements, casts, coupled, batches] = stats;
        let [solves, width, advances, loaded] =
            [&SOLVES, &WIDTH, &ADVANCES, &LOADED].map(|v| v.load(Relaxed));
        let screen = SCREEN.take().unwrap();
        writeln!(log,"{tick},{},{calls},{trials},{refinements},{casts},{coupled},{batches},{solves},{width},{advances},{loaded},{},{},{},{},{},{},{},{shape:016x},{},{},{},{},{},{},{},{},{},{},{},{},{release},{loss},{:?},{},{},{},{},{},{}",
            f.time,f.debris.len(),f.terrain().revision(),f.collision_count,f.parts_lost,s.damage,s.lost,s.joints,penetration(&f),
            s.m,s.p.x,s.p.y,s.p.z,s.l.x,s.l.y,s.l.z,s.energy,s.elastic,s.vibration,s.pending,f.status,
            s.largest,s.couple,screen.sampled,screen.skipped,screen.max,screen.when).unwrap();
        if restore && !resumed && s.pending > 0. && !f.collision_starts().is_empty() {
            let save = Save(f);
            let bytes = bincode::serialize(&save).unwrap();
            let restored: Save = bincode::deserialize(&bytes).unwrap();
            assert!(bincode::serialize(&restored).unwrap() == bytes);
            f = restored.0;
            resumed = true;
            eprintln!("restored tick {tick} time {} pending {}", f.time, s.pending);
        }
    }
    assert!(!restore || resumed);
}

// A deliberately unbroken 20-member input to the same tail updater.
// One member carries a 32 MN s impulse and a 100 MN m s couple.
// The updater may move wrench, never spend or regenerate work.
#[test]
fn duration_residual_preserves_impulse_and_couple_on_subdivision() {
    let mut pending = vec![Impact::default(); 20];
    pending[3] = Impact {
        force: Vec3::Y * 32e6,
        torque: Vec3::X * 100e6,
        joules: 300e6,
    };
    let source = pending[3];
    let mut sent = Vec3::ZERO;
    let mut turn = Vec3::ZERO;
    let mut active = true;
    for tick in 1..=12 {
        let pieces = if tick % 2 == 0 { 16 } else { 1 };
        let dt = CONTROL_DT / pieces as f64;
        for _ in 0..pieces {
            let mut part = vec![crate::airframe::Loads::default(); pending.len()];
            let load = ground::transmit(&mut pending, &mut active, &mut part, dt);
            assert_eq!(load, part[3].force);
            sent = sent + load * dt;
            turn = turn + part[3].torque * dt;
        }
        assert!(active);
        assert!((sent + pending[3].force - source.force).len() < 1e-6);
        assert!((turn + pending[3].torque - source.torque).len() < 1e-6);
        assert_eq!(pending[3].joules, source.joules);
        if tick == 1 {
            pending = bincode::deserialize(&bincode::serialize(&pending).unwrap()).unwrap();
        }
        eprintln!(
            "RESIDUAL {tick} {} {} {} {}",
            sent.y, pending[3].force.y, turn.x, pending[3].torque.x
        );
    }
}
