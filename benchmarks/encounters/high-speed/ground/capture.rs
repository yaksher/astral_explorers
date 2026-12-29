//! Copied into the test-only checkout by run.py. Trail entries follow the
//! existing trial clones and swaps. Only read them after Run::tick returns.
use super::*;
use crate::encounter::{self, CrossSection, Piece};
use std::{
    io::BufWriter,
    sync::{
        Arc as Shared,
        atomic::{AtomicU64, Ordering},
    },
};

type Output = BufWriter<fs::File>;
pub(in crate::flight) type Trail = Vec<Shared<Sample>>;
static ORDER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
struct Solid {
    index: usize,
    source: usize,
    section: ShellSection,
    mass: f64,
    piece: Piece,
    drift: Vec3,
    turn: Vec3,
}

#[derive(Clone, Debug)]
struct Pose {
    arc: Arc,
    spin: Vec3,
    gap: f64,
    solids: Vec<Solid>,
}

#[derive(Debug)]
pub(in crate::flight) struct Sample {
    order: u64,
    start: f64,
    time: f64,
    stage: &'static str,
    terrain: Terrain,
    poses: Vec<Pose>,
}

fn patch(arc: Arc, terrain: &Terrain) -> GroundPatch {
    let h = arc.local.r.len()
        - arc.body.radius()
        - terrain
            .levels(arc.body, arc.local.r.normalized(), arc.time)
            .floor;
    GroundPatch::at(arc.into(), h, terrain)
}

fn pose(
    view: intercraft::View<'_>,
    arc: Arc,
    terrain: &Terrain,
    instances: &[crate::craft::Instance],
) -> Pose {
    let hull = view.hull;
    let gap = hull.clearance(
        patch(arc, terrain),
        arc.local.r,
        view.basis,
        view.props.center,
        view.gears,
    );
    let solids = hull
        .solids()
        .iter()
        .enumerate()
        .map(|(index, s)| {
            let instance = instances[s.slot];
            let source = match instance.part {
                crate::craft::Part::Capsule => 1,
                crate::craft::Part::Tank => 2,
                _ => panic!("unexpected vehicle"),
            };
            let piece = intercraft::placed(
                hull.member_piece(s, view.gears.at(s.slot)),
                hull.pose(s.slot),
                view.props.center,
                view.basis,
            );
            let section = hull
                .folds()
                .get(s.slot)
                .map_or(ShellSection::Whole, |f| f.section);
            let mass = instance.dry() * section.dry_share(instance.hardware());
            Solid {
                index,
                source,
                section,
                mass,
                piece,
                drift: view.basis.world(view.field.at(s.slot, view.props.center)),
                turn: view.basis.world(view.field.angular_rate(s.slot)),
            }
        })
        .collect();
    Pose {
        arc,
        spin: view.spin,
        gap,
        solids,
    }
}

fn sample(terrain: &Terrain, start: f64, stage: &'static str, poses: Vec<Pose>) -> Sample {
    let time = poses[0].arc.time;
    assert!(poses.iter().all(|p| p.arc.time == time));
    Sample {
        order: ORDER.fetch_add(1, Ordering::Relaxed),
        start,
        time,
        stage,
        terrain: terrain.clone(),
        poses,
    }
}

pub(in crate::flight) fn pilot(f: &Flight, dt: f64, high: bool) -> Sample {
    let terrain = f.terrain.for_contact(high);
    sample(
        terrain,
        f.time - dt,
        "motion",
        vec![pose(
            f.collider(0),
            f.arc(),
            terrain,
            &f.display_group().instances,
        )],
    )
}

pub(in crate::flight) fn after_pilot(f: &mut Flight, mut before: Sample) {
    let touched = f.ground.last_touch == f.time;
    if touched {
        before.stage = "arrival";
    }
    f.probe.push(Shared::new(before));
    if touched {
        let mut after = pilot(f, 0., false);
        after.stage = "response";
        f.probe.push(Shared::new(after));
    }
}

pub(in crate::flight) fn loose(d: &Debris, arc: Arc, terrain: &Terrain, dt: f64) -> Sample {
    sample(
        terrain,
        arc.time - dt,
        "motion",
        vec![pose(d.collider(), arc, terrain, d.instances())],
    )
}

pub(in crate::flight) fn after_loose(
    d: &mut Debris,
    mut before: Sample,
    arc: Arc,
    terrain: &Terrain,
) {
    let touched = before.poses[0].arc.local.v != arc.local.v;
    if touched {
        before.stage = "arrival";
    }
    d.probe.push(Shared::new(before));
    if touched {
        let mut after = loose(d, arc, terrain, 0.);
        after.stage = "response";
        d.probe.push(Shared::new(after));
    }
}

pub(in crate::flight) fn world(f: &mut Flight, stage: &'static str) {
    let mut poses = vec![pose(
        f.collider(0),
        f.arc(),
        &f.terrain,
        &f.display_group().instances,
    )];
    for d in f.debris() {
        let arc = Arc::new(d.body, d.time, d.pos, d.vel, None);
        poses.push(pose(d.collider(), arc, &f.terrain, d.instances()));
    }
    f.probe
        .push(Shared::new(sample(&f.terrain, f.time, stage, poses)));
}

fn triple(v: Vec3) -> String {
    format!("{},{},{}", v.x, v.y, v.z)
}

struct Frustum {
    center: Vec3,
    axis: Vec3,
    length: f64,
    base: f64,
    top: f64,
}

impl Frustum {
    fn from(piece: Piece) -> Self {
        let (center, size) = piece.bounds();
        let disk = |p| match piece.cross_section(p) {
            CrossSection::Disk {
                center,
                axis,
                radius,
            } => (center, axis, radius),
            _ => panic!("fixture requires a circular profile"),
        };
        let (_, axis, _) = disk(center);
        let (bottom, _, base) = disk(center - axis * (2. * size));
        let (end, _, top) = disk(center + axis * (2. * size));
        Self {
            center,
            axis,
            length: (end - bottom).len(),
            base,
            top,
        }
    }

    // Independent point samples on the material, including the two cap
    // centres. Do not mistake this for a maximum over every point on a rim.
    fn terrain(&self, arc: Arc, terrain: &Terrain, witness: Vec3) -> (f64, f64, Vec3) {
        let old = Terrain::default();
        let point = |q: Vec3, t: &Terrain| {
            let p = arc.local.r + q;
            p.len() - arc.body.radius() - t.levels(arc.body, p.normalized(), arc.time).floor
        };
        let mut current = point(witness, terrain);
        let mut natural = point(witness, &old);
        let mut site = witness;
        if current.abs().min(natural.abs()) < 6. {
            let u = self
                .axis
                .cross(if self.axis.z.abs() < 0.9 {
                    Vec3::Z
                } else {
                    Vec3::X
                })
                .normalized();
            let v = self.axis.cross(u);
            let close = current.abs() < 0.5;
            let mut visit = |q| {
                let h = point(q, terrain);
                if h < current {
                    site = q;
                    current = h;
                }
                natural = natural.min(if terrain.revision() == 0 {
                    current
                } else {
                    point(q, &old)
                });
            };
            for (sign, r) in [(-1., self.base), (1., self.top)] {
                let c = self.center + self.axis * (0.5 * sign * self.length);
                visit(c);
                let count = if close { 128 } else { 32 };
                for i in 0..count {
                    let (s, c0) =
                        (std::f64::consts::TAU * f64::from(i) / f64::from(count)).sin_cos();
                    let radial = u * c0 + v * s;
                    visit(c + radial * r);
                    if close && i % 4 == 0 {
                        visit(c + radial * (0.5 * r));
                        if sign < 0. {
                            for t in [0.25, 0.5, 0.75] {
                                visit(
                                    c + self.axis * (t * self.length)
                                        + radial * (r + t * (self.top - r)),
                                );
                            }
                        }
                    }
                }
            }
        }
        (current, natural, site)
    }
}

// Local geometric zero of the posed tapers against a moving patch.
// The unpowered, unspun lunar approach allows a separate Kepler propagation
// from release. Air loads and fracture preclude that on Earth, so use the
// incoming pre-response twist over a narrow interval only, labelled as such.
fn crossing(release: &Pose, incoming: &Sample) -> [Sample; 2] {
    let body = release.arc.body;
    let coast = Coast {
        initial: release.arc.local,
        epoch: 0.,
        mu: body.mu(),
    };
    let evaluate = |t: f64| {
        let mut p = if body == Body::Moon {
            let mut p = release.clone();
            p.arc.local = coast.at(t).unwrap();
            p
        } else {
            let mut p = incoming.poses[0].clone();
            let dt = t - incoming.time;
            p.arc.local.r = p.arc.local.r + p.arc.local.v * dt;
            for s in &mut p.solids {
                s.piece = s
                    .piece
                    .rotated(p.spin + s.turn, dt)
                    .translated(s.drift * dt);
            }
            p
        };
        p.arc.time = t;
        let (normal, h) = patch(p.arc, &incoming.terrain).tangent(p.arc.local.r);
        let r = body.radius();
        let center = normal * (-r - h);
        p.gap = p
            .solids
            .iter()
            .map(|s| s.piece.nearest(center).0 - r)
            .fold(f64::INFINITY, f64::min);
        p
    };
    let window = if body == Body::Moon { 2e-6 } else { 1e-7 };
    let mut lo = evaluate(incoming.time - window);
    let mut hi = evaluate(incoming.time + window);
    assert!(
        lo.gap > 0. && hi.gap <= 0.,
        "missed bracket {} {}",
        lo.gap,
        hi.gap
    );
    while hi.arc.time - lo.arc.time > 1e-11 {
        let mid = evaluate((hi.arc.time + lo.arc.time) * 0.5);
        if mid.gap > 0. {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    [("free-lo", lo), ("free-hi", hi)]
        .map(|(stage, p)| sample(&incoming.terrain, p.arc.time, stage, vec![p]))
}

pub(super) struct Observer {
    name: String,
    origin: Vec3,
    release: Pose,
    bracket: Option<(f64, f64)>,
    path: Output,
    events: Output,
    pairs: Output,
    tick: usize,
    step: usize,
    last: f64,
    toi: Option<f64>,
    targets: usize,
}

impl Observer {
    pub(super) fn new(dir: &std::path::Path, name: &str, origin: Vec3, f: &mut Flight) -> Self {
        let create = |name, header: &str| {
            let mut stream = BufWriter::new(fs::File::create(dir.join(name)).unwrap());
            writeln!(stream, "{header}").unwrap();
            stream
        };
        let mut frame = create(
            "frame.csv",
            "case,body,origin_x,origin_y,origin_z,body_radius_m",
        );
        writeln!(
            frame,
            "{name},{:?},{},{}",
            f.body,
            triple(origin),
            f.body.radius()
        )
        .unwrap();
        frame.flush().unwrap();
        let path = create(
            "path.csv",
            "case,step,start_s,end_s,stage,owner,part,mass,x,y,z,vx,vy,vz,nx,ny,nz,sx,sy,sz,gap_m,depth_m,edited,gx,gy,gz,source_id,index,kind,ax,ay,az,length,radius,top,body_radius_m,revision,hull_gap_m,terrain_gap_m,natural_gap_m,tick,scope,rx,ry,rz",
        );
        let events = create(
            "events.csv",
            "case,step,start_s,end_s,stage,time_s,lo_s,hi_s,speed_mps,closing_mps,tolerance_m,reason,owner,tick,revision,requested_s,density",
        );
        let pairs = create(
            "pairs.csv",
            "case,step,time_s,stage,a,b,index_a,index_b,depth_m,tick,gap_lower_m",
        );
        let mut result = Self {
            name: name.into(),
            origin,
            release: pilot(f, 0., false).poses.remove(0),
            bracket: None,
            path,
            events,
            pairs,
            tick: 0,
            step: 0,
            last: 0.,
            toi: None,
            targets: 0,
        };
        world(f, "initial");
        result.drain(f);
        result
    }

    fn write(&mut self, row: &Sample, owner: Option<usize>, requested: Option<(f64, f64)>) {
        let step = self.step;
        let time = row.time;
        let name = &self.name;
        let stage = row.stage;
        let start = if let Some((from, _)) = requested {
            from
        } else if owner.is_some() {
            row.start
        } else {
            self.last
        };
        let revision = row.terrain.revision();
        let mut shapes = vec![];
        for (i, p) in row.poses.iter().enumerate() {
            let id = owner.unwrap_or(i);
            let arc = p.arc;
            let r = arc.body.radius();
            let position = arc.local.r - self.origin;
            let (normal, h) = patch(arc, &row.terrain).tangent(arc.local.r);
            let delta = normal * (-r - h);
            let relative = |offset: Vec3| {
                arc.local.v + p.spin.cross(offset) - arc.body.surface_velocity(arc.local.r + offset)
            };
            let mut nearest = f64::INFINITY;
            let mut motion = (0., 0.);
            for s in &p.solids {
                let velocity = |arm| relative(arm) + s.drift + s.turn.cross(arm);
                let (distance, down) = s.piece.nearest(delta);
                let arm = delta - down * distance;
                let n = down * (-1.);
                let gap = distance - r;
                if gap < nearest {
                    nearest = gap;
                    motion = (velocity(arm).len(), -velocity(arm).dot(n));
                }
                let form = Frustum::from(s.piece);
                let support = position + arm;
                let (bed, natural, site) = form.terrain(arc, &row.terrain, arm);
                let scope = if stage.starts_with("free-") {
                    "free"
                } else if owner.is_some() {
                    "body"
                } else {
                    "world"
                };
                writeln!(self.path,"{name},{step},{start},{time},{stage},{id},{}-{:?},{},{},{},{},{},{gap},{},{},{},{},{},taper,{},{},{},{},{r},{revision},{},{bed},{natural},{},{scope},{}",
                    s.source,s.section,s.mass,triple(position+form.center),triple(velocity(form.center)),triple(n),triple(support),
                    (-gap).max(0.),u8::from(revision>0),triple(support-n*gap),s.source,s.index,
                    triple(form.axis),form.length,form.base,form.top,p.gap,self.tick,triple(position+site)).unwrap();
                shapes.push((
                    id,
                    s.index,
                    encounter::Path {
                        piece: s.piece,
                        center: position,
                        velocity: arc.local.v,
                        spin: p.spin,
                    },
                ));
            }
            let target = requested.map(|(_, x)| x.to_string()).unwrap_or_default();
            let reason = if stage.starts_with("free-") {
                if arc.body == Body::Moon {
                    "coast"
                } else {
                    "local-twist"
                }
            } else if stage == "arrival" {
                "ground"
            } else if stage == "target" {
                "shortened"
            } else {
                ""
            };
            let bounds = self
                .bracket
                .map(|(lo, hi)| format!("{lo},{hi}"))
                .unwrap_or(",".into());
            writeln!(self.events,"{name},{step},{start},{time},{stage},{time},{bounds},{},{},{},{reason},{id},{},{revision},{target},{}",motion.0,motion.1,contact::SKIN,self.tick,air_density(arc.body,arc.local.r.len()-r)).unwrap();
        }
        if owner.is_none() {
            for (i, &(a, ia, pa)) in shapes.iter().enumerate() {
                for &(b, ib, pb) in &shapes[..i] {
                    if a == b {
                        continue;
                    }
                    let depth = encounter::support(pa, pb, 0.)
                        .map_or(0., |(hit, _)| hit.penetration.max(0.));
                    let (_, gap) = pa.support_plane(pb, (pb.center - pa.center).normalized());
                    writeln!(
                        self.pairs,
                        "{name},{step},{time},{stage},{a},{b},{ia},{ib},{depth},{},{gap}",
                        self.tick
                    )
                    .unwrap();
                }
            }
            if stage != "target" {
                self.last = time;
            }
        }
        self.step += 1;
    }

    fn drain(&mut self, f: &mut Flight) {
        let mut rows: Vec<_> = f
            .probe
            .drain(..)
            .map(|r| {
                let pilot = matches!(r.stage, "arrival" | "response" | "motion").then_some(0);
                (pilot, r)
            })
            .collect();
        for (i, d) in f.debris.iter_mut().enumerate() {
            rows.extend(d.probe.drain(..).map(|r| (Some(i + 1), r)));
        }
        rows.sort_by(|a, b| {
            a.1.time
                .total_cmp(&b.1.time)
                .then(a.1.order.cmp(&b.1.order))
        });
        for (owner, row) in rows {
            if row.stage == "arrival" && self.toi.is_none() {
                let [lo, hi] = crossing(&self.release, &row);
                self.bracket = Some((lo.time, hi.time));
                self.toi = Some(hi.time);
                self.write(&lo, owner, None);
                self.write(&hi, owner, None);
            }
            self.write(&row, owner, None);
            self.bracket = None;
        }
    }

    pub(super) fn publish(&mut self, f: &mut Flight, before: Flight, tick: usize) {
        self.tick = tick;
        world(f, "tick");
        self.drain(f);
        if let Some(t) = self.toi {
            while self.targets < 4 {
                let request = t + (self.targets + 1) as f64 / 120.;
                if request > f.time {
                    break;
                }
                assert!(request > before.time);
                let mut probe = before.clone();
                probe.step_to(request);
                world(&mut probe, "target");
                self.write(
                    probe.probe.last().unwrap(),
                    None,
                    Some((before.time, request)),
                );
                self.targets += 1;
            }
        }
    }

    pub(super) fn finish(mut self) {
        self.path.flush().unwrap();
        self.events.flush().unwrap();
        self.pairs.flush().unwrap();
        if self.name == "ground-clear" {
            assert!(self.toi.is_none());
        } else {
            assert_eq!(self.targets, 4);
        }
    }
}
