// Appended to the retained trace helpers by observe.py, in the archive only.
pub(super) fn permit(free: bool) {
    TRACE.with_borrow_mut(|l| l.free = free)
}
pub(super) fn permitted() -> bool {
    trial() && TRACE.with_borrow(|l| l.free && !l.pending && l.anchor.is_none())
}
pub(super) fn pending() -> bool {
    TRACE.with_borrow(|l| l.pending)
}

fn clean(f: &Flight, ids: [usize; 2], since: f64) -> bool {
    f.body_count() == 2
        && f.supports.is_empty()
        && f.compression.is_none()
        && f.manifold.handoff.is_none()
        && f.collision_count == 0
        && f.last_collision.is_none()
        && ids.into_iter().all(|id| {
            let v = f.collider(id);
            let [piece] = v.hull.solids() else {
                return false;
            };
            !v.rest
                && v.stationary.is_none()
                && v.thrust == 0.
                && !v.gear.moving()
                && (v.pos - v.body.position(f.time)).len()
                    > v.body.radius() + v.body.atmosphere() + v.hull.radius(v.props.center)
                && v.hull.damage.as_slice() == [0]
                && v.hull.pose(piece.slot) == PartPose::IDENTITY
                && !v.field.mode().active()
                && !v.hull.pushed_since(since)
                && v.hull.fold_center_since(since).is_none()
        })
}

struct ArcPair {
    mover: Path,
    target: Path,
    swapped: bool,
    height: f64,
    radius: f64,
    face: f64,
    reach: f64,
    u: Vec3,
    n: Vec3,
}

impl ArcPair {
    fn from([a, b]: [Path; 2]) -> Option<Self> {
        let swapped = b.spin.len() > a.spin.len();
        let (mover, target) = if swapped { (b, a) } else { (a, b) };
        let (x, height, radius) = mover.piece.arrival_disk()?;
        let (y, face, reach) = target.piece.arrival_disk()?;
        let d = target.center - mover.center;
        let orient = |axis: Vec3| if d.dot(axis) > 0. { axis } else { axis * -1. };
        let (u, n) = (orient(x), orient(y));
        if u.dot(n) < 0.999 || mover.spin.dot(u).abs() > 1e-10 || target.spin.len() > 1e-10 {
            return None;
        }
        Some(Self {
            mover,
            target,
            swapped,
            height,
            radius,
            face,
            reach,
            u,
            n,
        })
    }

    // Lower bound on d(plane excess)/dt. k=u×n may be zero at
    // departure. Its derivative turns by at most B dt in vector norm.
    fn lower(&self, dt: f64) -> f64 {
        let (w, z) = (self.mover.spin, self.target.spin);
        let speed = w.len() + z.len();
        let k = self.u.cross(self.n);
        let v = w.cross(self.u).cross(self.n) + self.u.cross(z.cross(self.n));
        let slope = if k.len() > 0. {
            k.dot(v) / k.len()
        } else {
            v.len()
        };
        let drift = (self.target.velocity - self.mover.velocity).len();
        let span = (self.target.center - self.mover.center).len() + drift * dt;
        self.radius * (slope - 3. * speed * speed * dt)
            - self.height * speed * (k.len() + speed * dt)
            - drift
            - span * z.len()
    }

    fn depth(&self, t: f64) -> (f64, f64, Vec3, Vec3, Vec3) {
        let u = self
            .u
            .rotated(self.mover.spin.normalized(), self.mover.spin.len() * t);
        let n = if self.target.spin.len() > 0. {
            self.n
                .rotated(self.target.spin.normalized(), self.target.spin.len() * t)
        } else {
            self.n
        };
        let dv = self.target.velocity - self.mover.velocity;
        let d = (self.target.center - self.mover.center) + dv * t;
        let k = u.cross(n);
        let value = self.height * u.dot(n) + self.face + self.radius * k.len() - d.dot(n);
        let a = u * self.height + k.cross(u).normalized() * self.radius;
        let b = a - d;
        let slope = (self.mover.spin.cross(a) - self.target.spin.cross(b) - dv).dot(n);
        (value, slope, a, b, n)
    }

    fn point(&self, t: f64) -> (Touch, f64, f64) {
        let (penetration, speed, a, b, n) = self.depth(t);
        let margin = self.reach - b.cross(n).len();
        let (arm_a, arm_b, normal) = if self.swapped {
            (b, a, n * -1.)
        } else {
            (a, b, n)
        };
        (
            Touch {
                time: t,
                penetration,
                normal,
                arm_a,
                arm_b,
            },
            margin,
            speed,
        )
    }
}

pub(super) fn offer(
    start: &Flight,
    end: &Flight,
    ids: [usize; 2],
    pair: &UniformSweep<'_>,
    dt: f64,
    stats: &mut EncounterStats,
) -> Option<Touch> {
    if dt > 0.001 || !clean(start, ids, start.time) || !clean(end, ids, start.time) {
        return None;
    }
    let paths = pair.paths().map(|p| *p);
    for (path, id) in paths.iter().zip(ids) {
        if (start.collider(id).spin - path.spin).len() > 1e-9
            || (end.collider(id).spin - path.spin).len() > 1e-9
        {
            return None;
        }
    }
    let arc = ArcPair::from(paths)?;
    let lower = arc.lower(dt);
    if lower <= CLOSING || !lower.is_finite() || arc.depth(0.).0 >= 0. || arc.depth(dt).0 <= 0. {
        return None;
    }
    stats.casts += 1;
    let precise = pair.cast(dt, encounter::TOL);
    let Cast::Hit(seed) = precise else {
        log(
            4,
            format!(
                "no_seed,{},{dt},{lower},NaN,NaN,NaN,NaN,NaN,NaN,NaN,2",
                start.time
            ),
        );
        return None;
    };
    // Two Newton steps predict a narrow bracket. Both sides are checked.
    // A support-band hit or a tolerance hit alone never supplies the row.
    let mut t = seed.time;
    let seed_depth = arc.depth(t).0;
    for _ in 0..2 {
        let (depth, speed, ..) = arc.depth(t);
        if !(0. < t && t < dt && speed >= lower) {
            return None;
        }
        t -= depth / speed;
    }
    let (lo, hi) = (t - 1e-12, t + 1e-12);
    if !(0. < lo && hi < dt) {
        return None;
    }
    let left = arc.depth(lo).0;
    let (hit, margin, speed) = arc.point(hi);
    let right = hit.penetration;
    if !(left < 0. && right > 0. && speed >= lower) {
        return None;
    }
    // The projected material point must remain inside over the whole
    // bracket. Angular/surface speeds are small, and the bracket is 2 ps.
    let duration = hi - lo;
    let omega = arc.mover.spin.len() + arc.target.spin.len();
    let u = arc
        .u
        .rotated(arc.mover.spin.normalized(), arc.mover.spin.len() * hi);
    let sine = u.cross(arc.n).len() - omega * duration - arc.target.spin.len() * hi;
    if sine <= 0. {
        return None;
    }
    let speed_bound = (arc.mover.velocity - arc.target.velocity).len()
        + omega * (arc.height + arc.radius * (1. + 1. / sine) + hit.arm_a.len() + hit.arm_b.len());
    let valid = margin > duration * speed_bound;
    let decision = if valid { "inside" } else { "outside" };
    log(
        4,
        format!(
            "{decision},{},{dt},{lower},{},{seed_depth},{lo},{hi},{left},{right},{margin},7",
            start.time, seed.time
        ),
    );
    if !valid {
        return None;
    }
    point("proposed", hit, -speed, Vec3::ZERO, 0., start.time + hi);
    cast(start.time, dt, &Cast::Hit(hit));
    TRACE.with_borrow_mut(|l| l.pending = true);
    Some(hit)
}

pub(super) fn confirm(start: &Flight, end: &Flight, rows: &mut [Constraint]) {
    let [row] = rows else {
        panic!("single prefix row")
    };
    assert!(clean(end, row.ids, start.time));
    assert_eq!(end.time, start.time + row.hit.time);
    let paths = [0, 1].map(|i| {
        let view = end.collider(row.ids[i]);
        let (path, slot) = view.contact_piece(row.features[i]).unwrap();
        assert_eq!(slot, row.slots[i]);
        path
    });
    let arc = ArcPair::from(paths).unwrap();
    let (mut actual, margin, speed) = arc.point(0.);
    assert!(
        actual.penetration >= 0. && actual.penetration < 1e-11 && margin > 0. && speed > CLOSING
    );
    assert!((actual.normal - row.hit.normal).len() < 1e-11);
    assert!(
        (actual.arm_a - row.hit.arm_a).len() < 1e-8 && (actual.arm_b - row.hit.arm_b).len() < 1e-8
    );
    actual.time = row.hit.time;
    row.hit = actual;
    point("actual", actual, -speed, Vec3::ZERO, 0., end.time);
    TRACE.with_borrow_mut(|l| {
        assert!(l.pending && l.anchor.is_none());
        l.pending = false;
        l.anchor = Some((row.features, row.slots, actual));
    });
}

fn launch(mut f: Flight, split: bool, trial: bool, pause_at_cut: Option<bool>) -> (Flight, Trace) {
    TRACE.with_borrow_mut(|l| {
        l.trial = trial;
        l.enabled = true;
    });
    state("start", &f);
    for t in [0.0001, 0.00025, CONTROL_DT]
        .into_iter()
        .skip(usize::from(!split))
    {
        f.step_to(t);
        state("publish", &f);
        let s = f.encounters;
        log(
            3,
            format!(
                "{},{},{},{},{},{},{},{},{},{},{}",
                f.time,
                f.contacts.first_push.unwrap_or(-1.),
                f.collision_starts().len(),
                s.batches,
                s.candidates,
                s.trials,
                s.casts,
                s.refinements,
                s.curved_intervals,
                s.coupled_steps,
                s.limited
            ),
        );
        assert_eq!(f.time, t);
        assert_eq!(f.debris[0].time, t);
        assert!(!s.limited && !f.compression_active() && !pending());
        if t == 0.0001
            && let Some(resume) = pause_at_cut
        {
            f = pause(f, resume);
        }
    }
    (f, TRACE.with_borrow_mut(std::mem::take))
}

#[test]
#[ignore = "fresh arrival offline only"]
fn arrival_trial() {
    let out = std::path::PathBuf::from(std::env::var("CAP_OUT").unwrap());
    // HEADERS
    let tank = Craft::decode("KSP7 0 Ba").unwrap();
    let mut base = Flight::try_new(&tank).unwrap();
    base.rendezvous_test(&tank, Approach::Formation).unwrap();
    base.set_sas(false);
    for id in [0, 1] {
        for sign in [-1., 1.] {
            for (name, offset, gap, speed, axis, rate) in [
                ("center", 0., 0.0001, 0., Vec3::Z, sign),
                ("toward", 0.00025, 0.0001, 0., Vec3::Z, sign),
                ("reverse", -0.00025, 0.0001, 0., Vec3::Z, sign),
                ("axial", 0., 0.0001, 0., Vec3::X, sign),
                ("still", 0., 0.0001, 0., Vec3::Z, 0.),
                ("opening", 0., 0.0001, 1., Vec3::Z, sign),
                ("flush", 0., 0., 0., Vec3::Z, sign),
                ("incoming", 0., 0., -0.05, Vec3::Z, sign),
            ] {
                if rate == 0. && sign < 0. {
                    continue;
                }
                let mut f = base.clone();
                let span = f.collider(0).reach(Vec3::X) + f.collider(1).reach(Vec3::X * -1.);
                let d = Vec3::X * (span + gap) - Vec3::Y * (sign * offset);
                let shift = f.pos + d - f.debris[0].pos;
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
                for (mode, split) in [("direct", false), ("split", true)] {
                    if split && !matches!(name, "center" | "toward" | "reverse") {
                        continue;
                    }
                    for (arm, trial) in [("stock", false), ("arrival", true)] {
                        let key =
                            format!("{name},{id},{rate},{speed},{gap},{CONTROL_DT},{mode},{arm}");
                        let (_, trace) = launch(f.clone(), split, trial, None);
                        for (seq, (i, line)) in trace.records.iter().enumerate() {
                            writeln!(files[*i], "{key},{seq},{line}").unwrap();
                        }
                        if split {
                            let (paused, pt) = launch(f.clone(), true, trial, Some(false));
                            let (restored, rt) = launch(f.clone(), true, trial, Some(true));
                            assert!(
                                bincode::serialize(&paused).unwrap()
                                    == bincode::serialize(&restored).unwrap(),
                                "{key}"
                            );
                            assert!(
                                pt.records == trace.records && rt.records == trace.records,
                                "{key}"
                            );
                        }
                    }
                }
            }
        }
    }
}
