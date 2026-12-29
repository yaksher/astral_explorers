//! Included only in the disposable observer. With one physics worker the
//! whole accepted clock stays on the test thread. Query distances after
//! flight, so even thread-local direction caches cannot affect the solve.
use super::*;
use std::cell::RefCell;
use std::io::{BufWriter, Write};

thread_local! {
    static LOG: RefCell<Option<Vec<Frame>>> = const { RefCell::new(None) };
}

struct Frame {
    time: f64,
    stage: &'static str,
    rows: Vec<Row>,
    bodies: Vec<BodyState>,
    pushes: Vec<Push>,
}

struct Push {
    ids: [usize; 2],
    index: [usize; 2],
    speed: f64,
    closing: f64,
    impulse: Vec3,
    loss: f64,
}

struct BodyState {
    mass: f64,
    pos: Vec3,
    vel: Vec3,
    spin: Vec3,
    angular: Vec3,
}

struct Row {
    owner: usize,
    slot: usize,
    index: usize,
    source: String,
    section: String,
    name: u16,
    damage: u8,
    dry: f64,
    fuel: f64,
    path: Path,
    velocity: Vec3,
}

fn capture(f: &Flight, stage: &'static str, contacts: &[Constraint]) {
    LOG.with_borrow_mut(|log| {
        let Some(log) = log else { return };
        assert!(log.len() < 100_000, "probe capacity");
        let mut bodies = Vec::new();
        let mut rows = Vec::new();
        for owner in 0..f.body_count() {
            let v = f.collider(owner);
            let angular = if owner == 0 {
                f.angular_momentum()
            } else {
                f.piece(owner).angular_momentum()
            };
            bodies.push(BodyState {
                mass: v.props.mass,
                pos: v.pos,
                vel: v.vel,
                spin: v.spin,
                angular,
            });
            for (index, solid) in v.hull.solids().iter().enumerate() {
                let slot = solid.slot;
                let feature = v.contact_feature(index, slot);
                let Some((path, _)) = v.contact_piece(feature) else {
                    continue;
                };
                let arm = path.piece.bounds().0;
                let velocity = v.vel + v.surface_at(slot, feature, arm);
                let (target, instance, dry, fuel) = if owner == 0 {
                    (
                        false,
                        f.display_group().instances[slot],
                        f.layout
                            .routing
                            .dry_mass_at(f.part_id(slot).unwrap(), f.physical_row()),
                        f.propellants(slot),
                    )
                } else {
                    let d = f.piece(owner);
                    (
                        d.from_target,
                        d.instances()[slot],
                        d.observed_dry(slot),
                        d.propellants(slot),
                    )
                };
                let fold = v.hull.folds().get(slot).copied().unwrap_or_default();
                rows.push(Row {
                    owner,
                    slot,
                    index,
                    source: format!(
                        "{}-{}-{}",
                        usize::from(target),
                        instance.index,
                        instance.column
                    ),
                    section: format!("{:?}", fold.section),
                    name: instance.part.spec().code,
                    damage: v.hull.damage[slot],
                    dry,
                    fuel: fuel.unwrap_or_default().iter().sum(),
                    path,
                    velocity,
                });
            }
        }
        let pushes = contacts
            .iter()
            .filter(|c| c.push > 0.)
            .map(|c| Push {
                ids: c.ids,
                index: c.features.map(|x| x.index()),
                speed: c.before.len(),
                closing: c.closing(),
                impulse: c.impulse(),
                loss: c.loss,
            })
            .collect();
        log.push(Frame {
            time: f.time,
            stage,
            rows,
            bodies,
            pushes,
        });
    });
}

pub(in crate::flight::intercraft) fn sample(
    f: &Flight,
    w: &Workspace,
    stage: &'static str,
    contacts: &[Constraint],
) {
    if w.reserved.is_none() {
        capture(f, stage, contacts)
    }
}

pub(super) fn begin(f: &Flight) {
    assert_eq!(std::env::var("ASTRAL_PHYSICS_THREADS").as_deref(), Ok("1"));
    LOG.set(Some(Vec::new()));
    capture(f, "initial", &[]);
}

pub(super) fn tick(f: &Flight) {
    capture(f, "tick", &[])
}

fn xyz(p: Vec3) -> String {
    format!("{},{},{}", p.x, p.y, p.z)
}

fn dimensions(p: encounter::Piece) -> String {
    use encounter::CrossSection::*;
    let (c, r) = p.bounds();
    match p.cross_section(c) {
        Disk { axis, radius, .. } => {
            let Disk {
                center: a,
                radius: base,
                ..
            } = p.cross_section(c - axis * (r * 2.))
            else {
                unreachable!()
            };
            let Disk {
                center: b,
                radius: top,
                ..
            } = p.cross_section(c + axis * (r * 2.))
            else {
                unreachable!()
            };
            if base == 0. && top == 0. {
                format!(
                    "sphere,{},{radius},{radius},{},,,,,,",
                    xyz(axis),
                    2. * radius
                )
            } else {
                format!("taper,{},{base},{top},{},,,,,,", xyz(axis), (b - a).len())
            }
        }
        Rectangle { u, v, .. } => {
            let axis = v.cross(u).normalized();
            let length = (p.support(axis) - p.support(axis * -1.)).dot(axis);
            format!("box,{},,,{length},{},{}", xyz(axis), xyz(u), xyz(v))
        }
    }
}

pub(super) fn finish(dir: &std::path::Path, case: &str) {
    let frames = LOG.take().unwrap();
    let origin = frames[0].bodies[0].pos;
    let file = |name: &str| BufWriter::new(std::fs::File::create(dir.join(name)).unwrap());
    let (mut path, mut events, mut bodies) =
        (file("path.csv"), file("events.csv"), file("bodies.csv"));
    writeln!(path,"case,step,start_s,end_s,stage,owner,part,mass,x,y,z,vx,vy,vz,nx,ny,nz,sx,sy,sz,gap_m,depth_m,edited,sample,source_id,slot,index,kind,section,dry,fuel,other,other_index,shape,ax,ay,az,radius,top,length,ux,uy,uz,wx,wy,wz").unwrap();
    writeln!(events,"case,step,start_s,end_s,stage,time_s,lo_s,hi_s,speed_mps,closing_mps,tolerance_m,reason,sample,a,b,ia,ib,jx,jy,jz,loss_j").unwrap();
    writeln!(
        bodies,
        "case,step,sample,time_s,stage,owner,mass,x,y,z,vx,vy,vz,ox,oy,oz,lx,ly,lz"
    )
    .unwrap();
    let (mut step, mut start) = (0, 0.);
    for (sample, frame) in frames.iter().enumerate() {
        let t = frame.time;
        assert!(t >= start);
        let stage = frame.stage;
        let prefix = format!("{case},{step},{start},{t}");
        writeln!(events, "{prefix},{stage},{t},,,,,{SLOP},,{sample},,,,,,,,").unwrap();
        for c in &frame.pushes {
            let [a, b] = c.ids;
            let [ia, ib] = c.index;
            writeln!(
                events,
                "{prefix},push,{t},,,{},{},{SLOP},normal,{sample},{a},{b},{ia},{ib},{},{}",
                c.speed,
                c.closing,
                xyz(c.impulse),
                c.loss
            )
            .unwrap();
        }
        for (owner, b) in frame.bodies.iter().enumerate() {
            writeln!(
                bodies,
                "{case},{step},{sample},{t},{stage},{owner},{},{},{},{},{}",
                b.mass,
                xyz(b.pos - origin),
                xyz(b.vel),
                xyz(b.spin),
                xyz(b.angular)
            )
            .unwrap();
        }
        if stage == "tick" {
            step += 1;
        }
        start = t;
        // Geometry and velocity of each convex piece at this epoch. Keep
        // the closest *other owner*, never its bonded neighbours.
        let mut nearest = vec![None; frame.rows.len()];
        for (i, a) in frame.rows.iter().enumerate() {
            for (j, b) in frame.rows.iter().enumerate().skip(i + 1) {
                if a.owner == b.owner {
                    continue;
                }
                let (hit, gap) = encounter::support(a.path, b.path, f64::INFINITY).unwrap();
                assert!(gap.is_finite());
                for (k, other, n) in [(i, b, hit.normal), (j, a, hit.normal * -1.)] {
                    if nearest[k].is_none_or(|(g, _, _, _)| gap < g) {
                        nearest[k] = Some((gap, n, other.owner, other.index));
                    }
                }
            }
        }
        for (a, near) in frame.rows.iter().zip(nearest) {
            let p = a.path.piece;
            let com = a.path.center - origin;
            let center = xyz(com + p.bounds().0);
            let (witness, opp) = if let Some((gap, n, other, index)) = near {
                (
                    format!(
                        "{},{},{gap},{}",
                        xyz(n),
                        xyz(com + p.support(n)),
                        (-gap).max(0.)
                    ),
                    format!("{other},{index}"),
                )
            } else {
                (",,,,,,,".to_string(), ",".to_string())
            };
            let Row {
                owner,
                slot,
                index,
                source,
                section,
                name,
                damage,
                dry,
                fuel,
                ..
            } = a;
            writeln!(path,"{prefix},{stage},{owner},{source}-{section},{},{center},{},{witness},{damage},{sample},{source},{slot},{index},{name},{section},{dry},{fuel},{opp},{}",dry+fuel,xyz(a.velocity),dimensions(p)).unwrap();
        }
    }
    path.flush().unwrap();
    events.flush().unwrap();
    bodies.flush().unwrap();
}
