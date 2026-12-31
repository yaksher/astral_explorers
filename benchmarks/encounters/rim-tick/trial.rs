// Private shadow, after the complete ordinary first_sweep.
#[derive(Clone, Copy)]
struct Source {
    ids: [usize; 2],
    slots: [usize; 2],
    features: [ContactFeature; 2],
    paths: [Path; 2],
}
#[derive(Default)]
struct Trace {
    enabled: bool,
    arm: &'static str,
    used: bool,
    uniform: Option<Source>,
    route: &'static str,
    records: Vec<(usize, String)>,
}
thread_local! {static TRACE: RefCell<Trace> = RefCell::new(Trace::default());}
fn active() -> bool {
    TRACE.with_borrow(|t| t.enabled)
}
pub(super) fn begin() {
    TRACE.with_borrow_mut(|t| t.uniform = None)
}
pub(super) fn tag(route: &'static str) {
    TRACE.with_borrow_mut(|t| t.route = route)
}
pub(super) fn observe(ids: [usize; 2], x: &Proxy, y: &Proxy) {
    if active() {
        TRACE.with_borrow_mut(|t| {
            t.uniform = Some(Source {
                ids,
                slots: [x.slot, y.slot],
                features: [x.feature, y.feature],
                paths: [x.path, y.path],
            });
        });
    }
}
fn add_third(f: &Flight, v: &mut Vec<String>) {
    if f.body_count() == 3 {
        let z = f.collider(2);
        v.extend([
            xyz(z.pos - f.pos),
            xyz(z.vel),
            xyz(z.basis.nose),
            xyz(z.spin),
            xyz(f.debris[1].angular_momentum()),
        ]);
    } else {
        v.extend([xyz(Vec3::ZERO); 1].into_iter().cycle().take(5));
    }
}
pub(super) fn cast([a, b]: [usize; 2], start: f64, dt: f64, c: &Cast) {
    if !active() {
        return;
    }
    let route = TRACE.with_borrow(|t| t.route);
    let (kind, t) = match c {
        Cast::Clear => ("clear", f64::NAN),
        Cast::Hit(h) => ("hit", h.time),
        Cast::Unresolved(t) => ("unresolved", *t),
    };
    log(1, format!("{route},{start},{dt},{kind},{t},{a},{b}"));
}
fn point(kind: &str, ids: [usize; 2], h: Touch, v: f64, j: Vec3, loss: f64, t: f64) {
    log(
        0,
        format!(
            "{kind},{t},{},{},{},{},{},{v},{},{loss},{},{}",
            h.time,
            h.penetration,
            xyz(h.normal),
            xyz(h.arm_a),
            xyz(h.arm_b),
            xyz(j),
            ids[0],
            ids[1]
        ),
    );
}
pub(super) fn solved(time: f64, rows: &[Constraint]) {
    if active() {
        for row in rows {
            point(
                "solved",
                row.ids,
                row.hit,
                row.before.dot(row.hit.normal),
                row.impulse(),
                row.loss,
                time,
            );
        }
    }
}

fn finite(x: Vec3) -> bool {
    x.x.is_finite() && x.y.is_finite() && x.z.is_finite()
}
fn paths(f: &Flight, s: Source) -> Option<[Path; 2]> {
    let mut pair = s.paths;
    for (i, path) in pair.iter_mut().enumerate() {
        let v = f.collider(s.ids[i]);
        let (p, slot) = v.contact_piece(s.features[i])?;
        if slot != s.slots[i] || !finite(p.velocity) || !finite(p.spin) || !finite(p.center) {
            return None;
        }
        *path = p;
    }
    Some(pair)
}

// The already flush branch needs an actual material point at this epoch.
// Positive clearance never reaches this branch, including inside TOL.
fn flush(arc: &ArcPair) -> Option<(Touch, f64)> {
    let ArcPair {
        mover,
        target,
        u,
        n,
        height,
        radius,
        face,
        reach,
        ..
    } = *arc;
    let d = target.center - mover.center;
    if u != n || d.dot(n) != height + face || d.cross(n).len() != 0. || radius != reach {
        return None;
    }
    let closing = mover.spin.cross(n);
    let a = n * height - closing.normalized() * radius;
    let b = a - d;
    let speed =
        (mover.velocity - target.velocity + mover.spin.cross(a) - target.spin.cross(b)).dot(n);
    if !(speed > CLOSING
        && (a.cross(n).len() - radius).abs() < 1e-13
        && (b.cross(n).len() - reach).abs() < 1e-13
        && a.dot(n) == height
        && b.dot(n) == -face)
    {
        return None;
    }
    let (arm_a, arm_b, normal) = if arc.swapped {
        (b, a, n * -1.)
    } else {
        (a, b, n)
    };
    Some((
        Touch {
            time: 0.,
            normal,
            arm_a,
            arm_b,
            penetration: 0.,
        },
        speed,
    ))
}

#[derive(Default)]
struct Charge {
    precise: usize,
    scalar: usize,
    prefixes: usize,
    rechecks: usize,
    seed: f64,
    lo: f64,
    hi: f64,
    left: f64,
    right: f64,
    margin: f64,
    lower: f64,
}
type Choice = (Constraint, Option<Box<Flight>>);

pub(super) fn choose(
    w: &Workspace,
    start: &Flight,
    end: &Flight,
    dt: f64,
    stock: f64,
) -> Option<Choice> {
    let arm = TRACE.with_borrow_mut(|t| {
        if !t.enabled || t.used || t.arm == "stock" {
            return None;
        }
        t.used = true;
        Some(t.arm)
    })?;
    let mut cost = Charge::default();
    let proposal = review(w, start, end, dt, stock, arm, &mut cost);
    let status = match &proposal {
        Ok(_) => "accept",
        Err(reason) => *reason,
    };
    let Charge {
        precise,
        scalar,
        prefixes,
        rechecks,
        seed,
        lo,
        hi,
        left,
        right,
        margin,
        lower,
    } = cost;
    log(
        4,
        format!(
            "{status},{},{dt},{stock},{precise},{scalar},{prefixes},{rechecks},{seed},{lo},{hi},{left},{right},{margin},{lower}",
            start.time
        ),
    );
    proposal.ok()
}

fn review(
    w: &Workspace,
    start: &Flight,
    end: &Flight,
    dt: f64,
    stock: f64,
    arm: &str,
    cost: &mut Charge,
) -> Result<Choice, &'static str> {
    // The stock result, contacts, counters and world remain intact until success.
    if w.pairs.len() != 1 || start.body_count() != 2 || end.body_count() != 2 {
        return Err("conflict");
    }
    let s = TRACE.with_borrow(|t| t.uniform).ok_or("not_uniform")?;
    if s.ids != w.pairs[0]
        || !w.loaded.is_empty()
        || !w.pressures.is_empty()
        || w.reserved.is_some()
        || w.has_fold
        || !clean(start, s.ids, start.time)
        || !clean(end, s.ids, start.time)
        || w.contacts
            .iter()
            .any(|x| x.ids != s.ids || x.features != s.features)
        || s.ids.iter().any(|&i| {
            let x = &w.sweeps[i];
            x.projected
                || x.folded
                || x.unloads
                || x.free.is_some()
                || x.flex_jump != 0.
                || x.excursion != 0.
                || x.air_dv.is_some()
                || x.burn != Vec3::ZERO
        })
    {
        return Err("history");
    }
    let live = paths(start, s).ok_or("features")?;
    for (i, p) in live.iter().enumerate() {
        let q = s.paths[i];
        if !finite(q.velocity)
            || !finite(q.spin)
            || !finite(q.center)
            || (p.spin - q.spin).len() > 1e-9
            || (p.spin - end.collider(s.ids[i]).spin).len() > 1e-9
        {
            return Err("motion");
        }
    }
    let arc = ArcPair::from(live).ok_or("shape")?;
    let span = dt.min(0.001);
    cost.lower = arc.lower(span);
    if !(stock > 0.
        && stock.is_finite()
        && span > 0.
        && cost.lower > CLOSING
        && cost.lower.is_finite())
    {
        return Err("rate");
    }
    let gap = -arc.depth(0.).0;
    cost.scalar += 1;
    if !(gap >= 0. && gap.is_finite()) {
        return Err("embedded");
    }
    let pair = UniformSweep::new(&s.paths[0], &s.paths[1]);
    cost.precise += 1;
    let Cast::Hit(seed) = pair.cast(span, encounter::TOL) else {
        return Err("seed");
    };
    cost.seed = seed.time;
    let mut t = if arm == "invalid" {
        f64::NAN
    } else {
        seed.time
    };
    if !(t.is_finite()
        && t >= 0.
        && t < span
        && finite(seed.normal)
        && finite(seed.arm_a)
        && finite(seed.arm_b))
    {
        return Err("invalid");
    }
    let (proposed, rate) = if gap == 0. && t == 0. {
        flush(&arc).ok_or("nonflush")?
    } else {
        if !(gap > 0. && t > 0.) {
            return Err("clearance");
        }
        // Use live tangent velocity for the short refinement. The full
        // trial's centre chord is biased by the remainder of the tick.
        for _ in 0..2 {
            let (depth, speed, ..) = arc.depth(t);
            cost.scalar += 1;
            if !(speed >= cost.lower && speed.is_finite() && depth.is_finite()) {
                return Err("speed");
            }
            t -= depth / speed;
            if !(0. < t && t < span) {
                return Err("span");
            }
        }
        cost.lo = t - 1e-12;
        cost.hi = t + 1e-12;
        if !(cost.lo > 0. && cost.hi < span && cost.hi < stock) {
            return Err("order");
        }
        cost.left = arc.depth(cost.lo).0;
        let (h, margin, speed) = arc.point(cost.hi);
        cost.scalar += 2;
        cost.right = h.penetration;
        cost.margin = margin;
        if !(cost.left < 0. && cost.right > 0. && speed >= cost.lower && margin > 1e-7) {
            return Err("face");
        }
        (h, speed)
    };
    if !(proposed.time < stock && rate > CLOSING && rate.is_finite()) {
        return Err("late");
    }
    let mut prefix = None;
    if proposed.time > 0. {
        let mut scratch = Workspace::default();
        scratch.pairs.clone_from(&w.pairs);
        scratch.participants.clone_from(&w.participants);
        let mut copy = Box::new(start.clone());
        let mut target = start.time + proposed.time;
        if !(start.time < target && target < end.time) {
            return Err("clock");
        }
        let step = scratch.pair_step(start, &mut target);
        cost.prefixes += 1;
        scratch.forward(&mut copy, step, None);
        if arm == "changed" {
            copy.collision_count += 1;
        }
        prefix = Some(copy);
    }
    let actual = prefix.as_deref().unwrap_or(start);
    cost.rechecks += 1;
    if actual.time != start.time + proposed.time
        || actual.topology != start.topology
        || !clean(actual, s.ids, start.time)
    {
        return Err("changed");
    }
    let check = ArcPair::from(paths(actual, s).ok_or("features")?).ok_or("pose")?;
    let (mut hit, speed) = if proposed.time > 0. {
        let (h, margin, v) = check.point(0.);
        if !(h.penetration >= 0. && h.penetration < 1e-11 && margin > 0.) {
            return Err("prefix");
        }
        (h, v)
    } else {
        flush(&check).ok_or("zero")?
    };
    hit.time = proposed.time;
    if !(speed > CLOSING
        && speed.is_finite()
        && (hit.normal - proposed.normal).len() < 1e-11
        && (hit.arm_a - proposed.arm_a).len() < 1e-8
        && (hit.arm_b - proposed.arm_b).len() < 1e-8)
    {
        return Err("arms");
    }
    if arm == "veto" {
        return Err("veto");
    }
    point("actual", s.ids, hit, -speed, Vec3::ZERO, 0., actual.time);
    Ok((
        Constraint {
            features: s.features,
            ..Constraint::new(s.ids, s.slots, hit)
        },
        prefix,
    ))
}

fn fixture(
    base: &Flight,
    id: usize,
    sign: f64,
    offset: f64,
    gap: f64,
    speed: f64,
    axis: Vec3,
    third: bool,
) -> Flight {
    let mut f = base.clone();
    let span = f.collider(0).reach(Vec3::X) + f.collider(1).reach(Vec3::X * -1.);
    let d = Vec3::X * (span + gap) - Vec3::Y * (sign * offset);
    let basis = f.collider(1).basis;
    f.debris[0].dock_pose(f.pos + d, f.vel + Vec3::X * speed, basis, Vec3::ZERO);
    let v = f.collider(id);
    let turn = v
        .basis
        .world(v.props.inertia.body.apply(v.basis.local(axis * sign)));
    if id == 0 {
        f.attitude.momentum = turn;
    } else {
        f.debris[0].add_turn(turn);
    }
    if third {
        let mut aft = f.debris[0].clone();
        aft.dock_pose(
            f.pos - Vec3::X * (span + 0.00005),
            f.vel + Vec3::X,
            f.attitude.basis,
            Vec3::ZERO,
        );
        f.debris.push(aft);
    }
    f.contacts = Workspace::default();
    f
}

fn launch(f: &Flight, arm: &'static str, resume: Option<bool>) -> (Trace, Vec<Vec<u8>>) {
    let mut run = Run::new(f.clone());
    let mut states = Vec::new();
    TRACE.with_borrow_mut(|t| {
        t.enabled = true;
        t.arm = arm;
    });
    state("start", &run.sim);
    for _ in 0..2 {
        if let Some(restore) = resume {
            run.command(Command::Suspend(true));
            if restore {
                let bytes = Session::unrecorded(run).snapshot().unwrap();
                let session = Session::from_snapshot(&bytes).unwrap();
                assert!(session.snapshot().unwrap() == bytes);
                run = session.run().clone();
            }
            run.command(Command::Suspend(false));
        }
        let epoch = run.sim.time;
        let stop = run.tick();
        let sim = &run.sim;
        assert_eq!(sim.time, epoch + CONTROL_DT);
        assert!(sim.debris.iter().all(|x| x.time == sim.time));
        state("publish", sim);
        for (i, e) in sim.collision_starts().iter().enumerate() {
            log(
                5,
                format!(
                    "{},{i},{},{},{},{:?},{:?},{},{},{},{}",
                    sim.time,
                    e.time,
                    e.bodies[0],
                    e.bodies[1],
                    e.parts[0],
                    e.parts[1],
                    xyz(e.position),
                    e.closing_speed,
                    xyz(e.impulse),
                    e.dissipated
                ),
            );
        }
        let s = sim.encounters;
        let z = s.release;
        let bytes = bincode::serialize(&(&run, sim.collision_starts())).unwrap();
        log(
            3,
            format!(
                "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                sim.time,
                sim.contacts.first_push.unwrap_or(-1.),
                sim.collision_starts().len(),
                s.batches,
                s.long_coasts,
                s.direct,
                s.swept_pairs,
                s.candidates,
                s.curved_intervals,
                s.hull_gaps,
                s.cache_hits,
                s.invalidations,
                s.trials,
                s.coupled_steps,
                s.coupled_peak_force,
                s.coupled_peak_ratio,
                z.released,
                z.kinetic,
                z.structural,
                z.heat,
                s.casts,
                s.refinements,
                s.warm_starts,
                usize::from(s.limited),
                usize::from(stop),
                sim.collision_count,
                bytes.len()
            ),
        );
        states.push(bytes);
    }
    (TRACE.with_borrow_mut(std::mem::take), states)
}

#[test]
#[ignore = "uninterrupted 1x contact observer"]
fn tick_trial() {
    let out = std::path::PathBuf::from(std::env::var("CAP_OUT").unwrap());
    let studies = std::env::var("RIM_STUDIES").unwrap_or_default();
    let mut files=[
        ("points","kind,at,toi,depth,nx,ny,nz,ax,ay,az,bx,by,bz,opening,jx,jy,jz,loss,i,j"),
        ("casts","route,start,dt,kind,toi,i,j"),
        // POSE_HEADER
        ("work","time,first_push,starts,batches,long_coasts,direct,swept_pairs,candidates,curved,hull_gaps,cache_hits,invalidations,trials,coupled,peak_force,peak_ratio,released,kinetic,structural,heat,casts,retries,warm_starts,limited,stop,events,bytes"),
        ("proof","decision,start,dt,stock,precise,scalar,prefixes,rechecks,seed,lo,hi,left,right,margin,lower"),
        ("events","publish,index,time,i,j,part_a,part_b,px,py,pz,speed,jx,jy,jz,loss"),
        ("parity","stock_bytes,paused_bytes,uninterrupted_trace")
    ].map(|(name,header)|{
        let mut file=File::create_new(out.join(format!("{name}.csv"))).unwrap();
        writeln!(file,"case,owner,rate,speed,gap,end,mode,arm,seq,{header}").unwrap();
        file
    });
    let tank = Craft::decode("KSP7 0 Ba").unwrap();
    let mut base = Flight::try_new(&tank).unwrap();
    base.rendezvous_test(&tank, Approach::Formation).unwrap();
    base.set_sas(false);
    let mut pilot = Run::new(base);
    pilot.tick();
    let base = pilot.sim;
    assert_eq!(base.time, CONTROL_DT);
    for id in [0, 1] {
        for direction in [-1., 1.] {
            for (name, offset, gap, speed, axis, sign) in [
                ("center", 0., 0.0001, 0., Vec3::Z, direction),
                ("toward", 0.00025, 0.0001, 0., Vec3::Z, direction),
                ("flush", 0., 0., 0., Vec3::Z, direction),
                ("reverse", -0.00025, 0.0001, 0., Vec3::Z, direction),
                ("opening", 0., 0.0001, 1., Vec3::Z, direction),
                ("still", 0., 0.0001, 0., Vec3::Z, 0.),
                ("axial", 0., 0.0001, 0., Vec3::X, direction),
                ("incoming", 0., 0., -0.05, Vec3::Z, direction),
                ("third", 0., 0.0001, 0., Vec3::Z, direction),
            ] {
                if (sign == 0. && direction < 0.) || (name == "third" && id == 0) {
                    continue;
                }
                let f = fixture(&base, id, sign, offset, gap, speed, axis, name == "third");
                let mut reference = None;
                let enabled = studies.split(',').any(|v| v == name);
                for arm in ["stock", "trial", "veto", "invalid", "changed"] {
                    if arm != "stock"
                        && (studies.is_empty()
                            || (matches!(name, "center" | "toward" | "flush") && !enabled)
                            || (arm != "trial" && name != "center"))
                    {
                        continue;
                    }
                    let (tr, states) = launch(&f, arm, None);
                    let (paused, pb) = launch(&f, arm, Some(false));
                    let (resumed, rb) = launch(&f, arm, Some(true));
                    let key = format!(
                        "{name},{id},{sign},{speed},{gap},{},tick,{arm}",
                        base.time + 2. * CONTROL_DT
                    );
                    for (seq, (i, row)) in tr.records.iter().enumerate() {
                        writeln!(files[*i], "{key},{seq},{row}").unwrap();
                    }
                    let identical = reference
                        .as_ref()
                        .is_none_or(|bytes: &Vec<Vec<u8>>| *bytes == states);
                    let same = tr.records == paused.records && paused.records == resumed.records;
                    writeln!(
                        files[6],
                        "{key},{},{},{},{}",
                        tr.records.len(),
                        usize::from(identical),
                        usize::from(pb == rb),
                        usize::from(same)
                    )
                    .unwrap();
                    if arm == "stock" {
                        reference = Some(states);
                    }
                }
            }
        }
    }
}
