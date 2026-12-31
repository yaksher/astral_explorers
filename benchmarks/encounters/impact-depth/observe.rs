// Private module added to intercraft.rs only in a source archive.
use super::*;
use std::{
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufWriter, Write},
    path::PathBuf,
    sync::Mutex,
};

type Log = BufWriter<File>;
static RECORD: Mutex<Option<Trace>> = Mutex::new(None);
struct Trace {
    tick: usize,
    seq: usize,
    detailed: Vec<usize>,
    clock: Log,
    shapes: Log,
    near: Log,
    rows: Log,
    joints: Log,
    floor: Log,
    tanks: Log,
}

fn vector(p: Vec3) -> String {
    format!("{} {} {}", p.x, p.y, p.z)
}

pub(in crate::flight) fn sample(f: &Flight, phase: &str, dt: f64, rows: &[Constraint]) {
    // The host can move onto a pool thread between step() and propagate().
    let mut guard = RECORD.lock().unwrap();
    let Some(s) = guard.as_mut() else { return };
    let tick = s.tick;
    let detail = phase == "initial" || s.detailed.contains(&tick);
    if !detail && !matches!(phase, "cut" | "publish" | "accepted") {
        return;
    }
    assert_eq!(f.ships().count(), 2); // excludes advance_apart's private pilot path
    let common = f.ships().all(|b| b.time == f.time) && f.debris.iter().all(|b| b.time == f.time);
    s.seq += 1;
    let seq = s.seq;
    let n = f.body_count();
    writeln!(
        s.clock,
        "{seq},{tick},{},{phase},{dt},{n},{common},{detail}",
        f.time
    )
    .unwrap();
    if !common {
        return;
    }
    for c in rows {
        let [a, b] = c.ids;
        let [i, j] = c.features.map(|x| x.index());
        let [u, v] = c.slots;
        writeln!(
            s.rows,
            "{seq},{a},{i},{u},{b},{j},{v},{},{},{},{},{},{},{},{}",
            c.hit.penetration,
            c.closing(),
            c.push,
            c.loss,
            vector(c.hit.normal),
            vector(c.hit.arm_a),
            vector(c.hit.arm_b),
            vector(c.impulse())
        )
        .unwrap();
    }
    if matches!(phase, "carried" | "solve") {
        return;
    }
    let views: Vec<_> = (0..n).map(|id| f.collider(id)).collect();
    let mut solids = Vec::new();
    let mut radius = Vec::new();
    for (id, view) in views.iter().enumerate() {
        if phase == "accepted" || phase == "uncut" {
            for log in &view.hull.projections {
                let extra = if f.ship(id).is_some() { ",,,," } else { "" };
                writeln!(s.floor, "{seq},{id},{log}{extra}").unwrap();
            }
        }
        if !detail && phase == "accepted" {
            continue;
        }
        let mut pieces = Vec::new();
        radius.push(view.hull.radius(view.props.center));
        let (members, folds) = if let Some(ship) = f.ship(id) {
            (ship.display_group().instances.as_slice(), ship.part_crush())
        } else {
            (f.piece(id).instances(), f.piece(id).part_crush())
        };
        if detail {
            if f.ship(id).is_none() {
                let d = f.piece(id);
                for (slot, member) in members.iter().enumerate() {
                    let fuel = d.propellants(slot).unwrap_or_default();
                    let state = d.ruptures().find(|x| x.0 == slot).map(|x| x.1);
                    writeln!(
                        s.tanks,
                        "{seq},{id},{slot},{:?},{},{},{},{},{},{},{},{},{}",
                        member.part,
                        d.born_at(),
                        view.props.mass,
                        fuel[0],
                        fuel[1],
                        fuel[2],
                        format!("{state:?}").replace(',', ""),
                        vector(view.hull.fuel_shift),
                        vector(view.props.center),
                        vector(view.pos)
                    )
                    .unwrap();
                }
            }
            let mut joint = |slots: [usize; 2], wear: f64| {
                writeln!(s.joints, "{seq},{id},{},{},{wear}", slots[0], slots[1]).unwrap();
            };
            if let Some(ship) = f.ship(id) {
                for x in ship.attachment_loads() {
                    joint(x.slots, x.damage);
                }
            } else {
                for x in f.piece(id).attachment_loads() {
                    joint(x.slots, x.damage);
                }
            }
        }
        for (i, solid) in view.hull.solids().iter().enumerate() {
            let feature = view.contact_feature(i, solid.slot);
            let Some((path, slot)) = view.contact_piece(feature) else {
                continue;
            };
            pieces.push((i, path));
            if !detail {
                continue;
            }
            let member = &members[slot];
            let fold = folds.get(slot).copied().unwrap_or_default();
            assert_eq!(member.part, view.hull.member(slot).0);
            writeln!(
                s.shapes,
                "{seq},{id},{i},{slot},{},{:?},{:?},{},{:?},{},{},{},{},{},{},{},{},{},{},{}",
                member.index,
                member.part,
                fold.section,
                view.hull.damage[slot],
                feature.fin,
                fold.axial,
                fold.inset[0],
                fold.inset[1],
                vector(path.center),
                vector(path.velocity),
                vector(path.spin),
                vector(view.basis.right),
                vector(view.basis.nose),
                vector(view.props.center),
                path.piece.witness(),
                format!("{:?}", view.hull.pose(slot)).replace(',', "")
            )
            .unwrap();
        }
        solids.push(pieces);
    }
    if !detail && phase == "accepted" {
        return;
    }
    for a in 0..n {
        for b in a + 1..n {
            if (views[a].pos - views[b].pos).len() > radius[a] + radius[b] + 0.5 {
                continue;
            }
            for &(i, x) in &solids[a] {
                for &(j, y) in &solids[b] {
                    if let Some((touch, gap)) = encounter::support(x, y, SLOP) {
                        writeln!(
                            s.near,
                            "{seq},{a},{i},{b},{j},{gap},{},{},{}",
                            vector(touch.normal),
                            vector(touch.arm_a),
                            vector(touch.arm_b)
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
}

#[test]
#[ignore = "private untimed shape witness"]
fn impact_depth() {
    assert_eq!(
        env!("CARGO_MANIFEST_DIR"),
        std::env::var("IMPACT_ROOT").unwrap()
    );
    let craft = Craft::lunar();
    let mut f = Flight::try_new(&craft).unwrap();
    parked(
        &mut f,
        &craft,
        std::env::var("IMPACT_SPEED").unwrap().parse().unwrap(),
    )
    .unwrap();
    let dir = PathBuf::from(std::env::var_os("IMPACT_OUT").unwrap());
    let log = |name: &str, header: &str| {
        let mut out = BufWriter::new(File::create(dir.join(name)).unwrap());
        if !header.is_empty() {
            writeln!(out, "{header}").unwrap();
        }
        out
    };
    let mut history = log("markers.csv", "");
    let mut starts = log("starts.csv", "tick,time,a,b,x,y,closing,impulse,loss");
    *RECORD.lock().unwrap() = Some(Trace {
        tick: 0,
        seq: 0,
        detailed: std::env::var("IMPACT_TICKS")
            .unwrap()
            .split(',')
            .map(|x| x.parse().unwrap())
            .collect(),
        clock: log("clock.csv", "seq,tick,time,phase,dt,bodies,common,detail"),
        shapes: log(
            "shapes.csv",
            "seq,id,i,slot,instance,part,section,damage,fin,axial,inset_x,inset_z,center,velocity,spin,right,nose,com,shape,pose",
        ),
        near: log("near.csv", "seq,a,i,b,j,gap,normal,arm_a,arm_b"),
        rows: log(
            "rows.csv",
            "seq,a,i,slot_a,b,j,slot_b,depth,closing,push,loss,normal,arm_a,arm_b,impulse",
        ),
        floor: log(
            "floor.csv",
            "seq,id,time,dt,gap,touching,damaged,continuous,rim,buildings,before,proposed,applied,v_before,v_after,impulse,normal,height,floor,water,revision,mass,com,right,nose,points,separating,samples,min_floor,arm,high_energy,coast_set,coast_same,journal",
        ),
        tanks: log(
            "tanks.csv",
            "seq,id,slot,part,birth,mass,fuel,oxidizer,local,rupture,fuel_shift,com,center",
        ),
        joints: log("joints.csv", "seq,id,slot_a,slot_b,damage"),
    });
    sample(&f, "initial", 0., &[]);
    for tick in 0..181 {
        RECORD.lock().unwrap().as_mut().unwrap().tick = tick;
        let before = f.time;
        f.step(DT);
        assert!(f.time > before && !f.encounters.limited);
        assert!(f.ships().all(|b| b.time == f.time) && f.debris.iter().all(|b| b.time == f.time));
        sample(&f, "publish", f.time - before, &[]);
        markers::write(&mut history, tick, before, &f);
        for c in f.collision_starts() {
            writeln!(
                starts,
                "{tick},{},{},{},{:?},{:?},{},{},{}",
                c.time,
                c.bodies[0],
                c.bodies[1],
                c.parts[0],
                c.parts[1],
                c.closing_speed,
                vector(c.impulse),
                c.dissipated
            )
            .unwrap();
        }
    }
    let t = RECORD.lock().unwrap().take().unwrap();
    for mut out in [
        t.clock, t.shapes, t.near, t.rows, t.joints, t.floor, t.tanks, history, starts,
    ] {
        out.flush().unwrap();
    }
}
