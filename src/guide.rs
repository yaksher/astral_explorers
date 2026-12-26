//! Explicit collision permissions for a local mechanism. Mechanical
//! connections do not imply either contact or a blanket exclusion.
use super::super::intercraft::Constraint;
use super::{BodyId, DRIFT, Joint, Mechanism, Motion, Rigid, Row, Vec3};
use crate::encounter::{self, Path, Piece, Sweep, Touch};
use std::num::NonZeroU64;

const TOUCH: f64 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContactId(usize);

/// A simultaneous impact group within one mechanism's timeline. Scope
/// this ordinal to the frame and timeline when merging event streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ImpactId(pub(super) NonZeroU64);

impl ImpactId {
    pub fn ordinal(self) -> u64 {
        self.0.get()
    }
}

/// Integrated impulse on the second member, signed mechanical loss,
/// worst penetration and latest slip during a single call to step.
#[derive(Debug, Default, Clone, Copy)]
pub struct ContactReading {
    /// Last impulse-bearing impact for this pair during the step.
    /// Steady support impulses alone leave this empty.
    pub last_impact: Option<ImpactId>,
    pub impulse: Vec3,
    pub loss: f64,
    pub penetration: f64,
    pub slip: f64,
    pub touching: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Unresolved {
    pub pair: ContactId,
    pub elapsed: f64,
}

#[derive(Debug, Clone)]
pub(super) struct Pair {
    ids: [usize; 2],
    pieces: [Piece; 2],
    grip: f64,
    pub(super) state: ContactReading,
    pub(super) retained: bool,
}

struct Placed {
    piece: Piece,
    offset: Vec3,
    half: Vec3,
    radius: f64,
}

impl Placed {
    fn new(body: &Rigid, local: Piece) -> Self {
        let piece = local.transform(|v| body.direction(v));
        let (offset, size) = piece.bounds();
        // Allow for transform rounding, including the accepted tolerance
        // on a restored basis. Only the rejection envelope grows.
        let radius = (offset.len() + size) * (1. + 1e-9);
        let pad = radius * 1e-9;
        Self {
            piece,
            offset,
            half: piece.half_extents() + Vec3::new(pad, pad, pad),
            radius,
        }
    }
}

/// One separating axis suffices for rejection. Keep centers in the
/// first member's working frame throughout support, projection and cast.
struct Cast {
    centers: [Vec3; 2],
    gap: f64,
}

#[derive(Default)]
pub(super) struct Contacts {
    sources: Vec<(usize, Piece)>,
    indices: Vec<[usize; 2]>,
    placed: Vec<Placed>,
    casts: Vec<Cast>,
    points: Vec<(usize, Touch, f64)>,
    rows: Vec<Constraint>,
}

impl Mechanism {
    /// The pieces use their respective member's local coordinates.
    /// Register only surfaces intended to collide. Multiple solid rails
    /// can bound an empty guide without constraining it mechanically.
    pub fn collide(&mut self, pair: [BodyId; 2], pieces: [Piece; 2], grip: f64) -> ContactId {
        assert!(pair[0] != pair[1] && grip.is_finite() && grip >= 0.);
        assert!(pair.iter().any(|&id| self.body(id).mass.is_some()));
        let id = ContactId(self.pairs.len());
        self.pairs.push(Pair {
            ids: pair.map(|id| id.0),
            pieces,
            grip,
            state: ContactReading::default(),
            retained: false,
        });
        id
    }
    /// Registration order is part of a mechanism checkpoint.
    pub(crate) fn contact_pairs(&self) -> impl Iterator<Item = [BodyId; 2]> + '_ {
        self.pairs.iter().map(|p| p.ids.map(BodyId))
    }
    pub fn contact(&self, id: ContactId) -> ContactReading {
        self.pairs[id.0].state
    }

    /// Replace one member's local shape at a topology change. The
    /// previous witness belongs to the old shape, but its delivered
    /// impulse is still part of the step that caused the change.
    pub(crate) fn reshape(&mut self, id: ContactId, member: BodyId, shape: Piece) {
        let p = &mut self.pairs[id.0];
        let side = p
            .ids
            .iter()
            .position(|i| *i == member.0)
            .expect("member of contact pair");
        p.pieces[side] = shape;
        p.retained = false;
        self.scratch.contacts.invalidate();
    }
}

impl Contacts {
    pub fn invalidate(&mut self) {
        self.indices.clear();
        self.sources.clear();
    }

    // The same wheel meets many surfaces. Share the last registered
    // shape per body, allowing alternating shapes without a global search.
    fn layout(&mut self, pairs: &[Pair], count: usize) {
        if self.indices.len() == pairs.len() {
            return;
        }
        self.invalidate();
        let mut last = vec![None; count];
        for p in pairs {
            self.indices.push(std::array::from_fn(|side| {
                let id = p.ids[side];
                let local = p.pieces[side];
                if let Some(i) = last[id]
                    && self.sources[i] == (id, local)
                {
                    return i;
                }
                let i = self.sources.len();
                self.sources.push((id, local));
                last[id] = Some(i);
                i
            }));
        }
    }

    pub fn reset(pairs: &mut [Pair]) {
        for p in pairs {
            p.state = ContactReading::default();
        }
    }

    /// Refresh witnesses only after an accepted move. For a newly
    /// approaching patch, resolve speed at fixed poses before applying
    /// a motor or gravity over the remaining interval.
    pub fn refresh(&mut self, pairs: &mut [Pair], bodies: &mut [Rigid], joints: &[Joint]) -> bool {
        let impact = self.scan(pairs, bodies);
        // A tumbling body's lowest point can move around a rim during
        // one step. Linear velocity constraints alone let the geometric
        // residual accumulate. Remove that drift against fixed supports
        // without a velocity kick. Never pull a joint out of alignment.
        let mut moved = false;
        for &(i, hit, _) in &self.points {
            if hit.penetration <= DRIFT {
                continue;
            }
            let [a, b] = pairs[i].ids;
            let (id, side, n) = match (bodies[a].mass, bodies[b].mass) {
                (None, Some(_)) => (b, 1, hit.normal),
                (Some(_), None) => (a, 0, hit.normal * -1.),
                _ => continue,
            };
            if joints.iter().any(|j| j.attached && j.pair.contains(&id)) {
                continue;
            }
            // Shared faces, adjacent panels and multiple witnesses can
            // report the same error. Only apply the remaining displacement.
            let applied = bodies[id].center_in(bodies[a].origin) - self.casts[i].centers[side];
            // A released 250 mm wheel can grow by up to 12.49 mm
            // when switching from the rounded tread to the whole rim.
            let depth = (hit.penetration - 2e-6).min(0.013) - applied.dot(n);
            if depth > 1e-12 {
                bodies[id].center = bodies[id].center + n * depth;
                moved = true;
            }
        }
        // Contact arms and cast origins must describe the accepted pose.
        if moved {
            self.scan(pairs, bodies)
        } else {
            impact
        }
    }

    fn scan(&mut self, pairs: &mut [Pair], bodies: &[Rigid]) -> bool {
        self.points.clear();
        self.layout(pairs, bodies.len());
        self.placed.clear();
        self.placed.extend(
            self.sources
                .iter()
                .map(|&(i, piece)| Placed::new(&bodies[i], piece)),
        );
        self.casts.clear();
        let mut impact = false;
        for (i, p) in pairs.iter_mut().enumerate() {
            // The cast, support points and impulse levers all use the
            // first body's local origin, including across a cell boundary.
            let origin = bodies[p.ids[0]].origin;
            let centers = p.ids.map(|j| bodies[j].center_in(origin));
            let [x, y] = self.indices[i].map(|j| &self.placed[j]);
            let d = (centers[1] - centers[0]) + y.offset - x.offset;
            let half = x.half + y.half;
            let gap = (d.x.abs() - half.x)
                .max(d.y.abs() - half.y)
                .max(d.z.abs() - half.z);
            self.casts.push(Cast { centers, gap });
            // A solved contact can open by a few micrometres and
            // reclose under load every substep. Keep a near row only
            // after a confirmed touch. The physical gap and the sweep
            // remain live until it is touching again.
            let skin = if p.retained { 50e-6 } else { TOUCH };
            p.retained = false;
            p.state.touching = false;
            if gap > skin + TOUCH {
                continue;
            }
            let [a, b] = std::array::from_fn(|j| {
                let body = &bodies[p.ids[j]];
                Path {
                    piece: self.placed[self.indices[i][j]].piece,
                    center: centers[j],
                    velocity: body.velocity,
                    spin: body.spin,
                }
            });
            if let Some((hit, gap)) = encounter::support(a, b, skin) {
                p.retained = true;
                p.state.touching = gap <= TOUCH;
                p.state.penetration = p.state.penetration.max(hit.penetration);
                for point in encounter::patch(a, b, hit) {
                    let relative = b.velocity - a.velocity + b.spin.cross(point.arm_b)
                        - a.spin.cross(point.arm_a);
                    impact |= p.state.touching && relative.dot(point.normal) < -1e-6;
                    self.points
                        .push((i, point, if p.state.touching { 0. } else { gap }));
                }
            }
        }
        impact
    }

    pub fn prepare(&mut self, pairs: &[Pair], motion: &[Motion], h: f64) {
        self.rows.clear();
        self.rows.extend(self.points.iter().map(|&(i, hit, gap)| {
            let [a, b] = self.casts[i].centers;
            let p = &pairs[i];
            Constraint::guide(p.ids, hit, b - a, motion, p.grip, h, gap)
        }));
    }

    pub fn project(&mut self, motion: &mut [Motion]) -> bool {
        let mut quiet = true;
        for row in &mut self.rows {
            quiet &= row.project_rigid(motion);
        }
        quiet
    }

    fn pressed_into_support(&self, joint: &Joint, pairs: &[Pair], motion: &[Motion]) -> bool {
        self.points.iter().any(|&(i, hit, _)| {
            let [a, b] = pairs[i].ids;
            hit.penetration > DRIFT
                && ((motion[a].inv_mass == 0. && joint.pair.contains(&b))
                    || (motion[b].inv_mass == 0. && joint.pair.contains(&a)))
        })
    }

    pub fn finish_limits(
        &mut self,
        joints: &[Joint],
        pairs: &[Pair],
        rows: &mut [Row],
        motion: &mut [Motion],
    ) {
        // Do not disturb ordinary settling. Even a tiny opening against
        // a loaded stop can cause many new casts and impact groups.
        let drifting = joints.iter().any(|j| {
            j.stops.is_some_and(|s| {
                j.travel < s.low - DRIFT
                    || j.travel > s.high + DRIFT
                    || s.range(j.travel) != [0.; 2] && self.pressed_into_support(j, pairs, motion)
            })
        });
        if !drifting {
            return;
        }
        // Only add opposing impulses at active limits. Both stop goals
        // are zero, so this cannot supply energy or repeat a motor command.
        super::super::intercraft::finish_compression(&mut self.rows, motion, |motion| {
            let mut clear = true;
            for j in joints {
                if let Some(s) = j.stops
                    && s.closing(j.travel, rows[s.row].speed(motion))
                {
                    clear &= rows[s.row].solve(motion) <= 1e-4;
                }
            }
            clear
        });
    }

    pub fn first_pair(&self) -> Option<ContactId> {
        self.points.first().map(|p| ContactId(p.0))
    }

    pub fn record(&self, pairs: &mut [Pair], motion: &[Motion], mut cursor: Option<&mut u64>) {
        let mut group = None;
        for (&(i, _, _), row) in self.points.iter().zip(&self.rows) {
            let state = &mut pairs[i].state;
            let (impulse, loss, slip) = row.result(motion);
            // Allocate only for a committed, nonzero contact impulse.
            // All witnesses in this instantaneous solve share one ID.
            if let Some(count) = cursor.as_deref_mut()
                && impulse != Vec3::ZERO
            {
                state.last_impact = Some(*group.get_or_insert_with(|| {
                    *count = count.checked_add(1).expect("impact sequence exhausted");
                    ImpactId(NonZeroU64::new(*count).unwrap())
                }));
            }
            state.impulse = state.impulse + impulse;
            state.loss += loss;
            state.slip = slip;
        }
    }

    /// Sweep the same mean velocities as the position update. The actual
    /// pose at a shortened event is rechecked by scan. Never skip an
    /// unresolved interval, including an unresolved rotating shape.
    pub fn horizon(
        &self,
        pairs: &[Pair],
        bodies: &[Rigid],
        motion: &[Motion],
        h: f64,
    ) -> Result<f64, ContactId> {
        let mut until = h;
        for (i, p) in pairs.iter().enumerate() {
            if p.state.touching {
                continue;
            }
            // A simultaneous impulse can change the initial rates after
            // the scan. Recompute the reach on every shortened trial.
            let cast = &self.casts[i];
            let shapes = self.indices[i].map(|j| &self.placed[j]);
            let velocities = p.ids.map(|j| (bodies[j].velocity + motion[j].vel) * 0.5);
            let spins = p.ids.map(|j| (bodies[j].spin + motion[j].spin) * 0.5);
            let speed = (velocities[1] - velocities[0]).len()
                + spins[0].len() * shapes[0].radius
                + spins[1].len() * shapes[1].radius;
            if cast.gap > TOUCH + until * speed {
                continue;
            }
            let [a, b] = std::array::from_fn(|j| Path {
                piece: shapes[j].piece,
                center: cast.centers[j],
                velocity: velocities[j],
                spin: spins[j],
            });
            let next = match encounter::sweep(a, b, until) {
                Sweep::Clear => continue,
                Sweep::Hit(hit) => hit.time,
                Sweep::Unresolved(t) => {
                    if t > 0. {
                        t.min(0.5 * until)
                    } else {
                        0.5 * until
                    }
                }
            };
            if next <= 1e-13 {
                return Err(ContactId(i));
            }
            until = until.min(next);
        }
        Ok(until)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Drive, JointKind, Origin};
    use super::*;

    #[test]
    fn repeated_trial_can_swing_an_offset_tip_through_a_full_turn() {
        let mut rig = Mechanism::default();
        let rotor = rig.insert(Rigid::fixed(Vec3::ZERO));
        let load = rig.insert(Rigid::sphere(Vec3::Y * 2., 0.05, 1.));
        let tip = Piece::sphere(Vec3::X * 2., 0.05);
        let target = Piece::sphere(Vec3::ZERO, 0.05);
        rig.collide([rotor, load], [tip, target], 0.);
        assert!(!rig.refit());
        let contacts = &rig.scratch.contacts;
        let mut rates: Vec<_> = rig.bodies.iter().map(Rigid::motion).collect();
        let until =
            |rates: &[Motion], h| contacts.horizon(&rig.pairs, &rig.bodies, rates, h).unwrap();
        assert_eq!(until(&rates, 0.04), 0.04);
        // Same poses. An impulse in another row changes the trial spin.
        rates[rotor.0].spin = Vec3::Z * (2. * std::f64::consts::TAU / 0.04);
        assert_eq!(until(&rates, 0.005), 0.005);
        assert!((until(&rates, 0.04) - 0.009681657).abs() < 1e-8);
        rates[rotor.0].spin = Vec3::ZERO;
        rates[load.0].vel = (Vec3::X - Vec3::Y) * 40000.;
        let direct = (2. - 0.1 / 2_f64.sqrt()) / 20000.;
        assert!((until(&rates, 0.004) - direct).abs() < 1e-10);
    }

    #[test]
    fn sharing_a_member_preserves_other_shapes_across_replacement_and_clone() {
        let mut rig = Mechanism::default();
        let base = rig.insert(Rigid::fixed(Vec3::ZERO));
        let load = rig.insert(Rigid::sphere(Vec3::Y, 0.5, 1.));
        let ball = Piece::sphere(Vec3::ZERO, 0.5);
        let far = Piece::sphere(Vec3::X * 2., 0.5);
        let one = rig.collide([base, load], [far, ball], 0.);
        let two = rig.collide([base, load], [far, ball], 0.);
        rig.refit();
        assert_eq!(rig.scratch.contacts.placed.len(), 2);
        let original = rig.clone();
        rig.reshape(one, base, ball);
        rig.refit();
        assert!(rig.contact(one).touching);
        assert!(!rig.contact(two).touching);
        rig.clone_from(&original);
        rig.refit();
        assert!(!rig.contact(one).touching);
        assert!(!rig.contact(two).touching);
        rig.clone_from(&Mechanism::default());
        assert!(!rig.refit());
    }

    fn drop_on_pad(origin: Origin, v: Vec3, spin: Vec3) -> [Vec3; 5] {
        // Relative drop 1.25 m at 10 m/s². The time, vertical impulse
        // and mechanical loss must be independent of platform motion.
        let up = Vec3::Y;
        let size = Vec3::new(1., 1., 1.);
        let deck = Piece::cuboid(up * -0.25, Vec3::X, up, Vec3::new(4., 0.25, 4.));
        let box_shape = Piece::cuboid(Vec3::ZERO, Vec3::X, up, size * 0.5);
        let gravity = up * -10.;
        let mut rig = Mechanism::default();
        let pad = rig.insert(Rigid::support(Vec3::ZERO, v, spin).based_at(origin));
        let load = rig.insert(
            Rigid::block(up * 1.75, size, 1000.)
                .moving(v, spin)
                .based_at(origin),
        );
        let pair = rig.collide([pad, load], [deck, box_shape], 0.8);
        let gap = |rig: &Mechanism| {
            rig.body(load).center_in(origin) - rig.body(pad).center_in(origin) - up * 0.5
        };
        let dt = 1e-5;
        rig.step(0.5 - dt, gravity).unwrap();
        assert!(!rig.contact(pair).touching && rig.contact(pair).impulse == Vec3::ZERO);
        assert!((gap(&rig).y - 5. * dt + 5. * dt * dt).abs() < 1e-10);
        rig.step(dt, gravity).unwrap();
        let hit = rig.contact(pair);
        let at_hit = gap(&rig);
        assert!(hit.touching && at_hit.len() <= TOUCH);
        assert!((hit.impulse - up * 5000.).len() < 1e-5);
        // A conservative cast may stop inside the contact margin.
        // Include the unspent potential energy at that height.
        assert!((hit.loss + 10000. * at_hit.y - 12500.).abs() < 1e-5);
        rig.step(2., gravity).unwrap();
        let hold = rig.contact(pair);
        assert!(hold.touching && gap(&rig).len() < 1e-6);
        assert!((hold.impulse - up * 20000.).len() < 1e-4);
        assert!(hold.loss.abs() < 1e-4);
        assert!((rig.body(load).velocity() - v).len() < 1e-7);
        assert!((rig.body(load).spin() - spin).len() < 1e-7);
        assert!((rig.body(pad).center_in(origin) - v * 2.5).len() < 1e-9);
        let right = Vec3::X.rotated(up, spin.y * 2.5);
        assert!((rig.body(pad).direction(Vec3::X) - right).len() < 1e-10);
        assert!((rig.body(load).direction(Vec3::X) - right).len() < 1e-6);
        [
            at_hit,
            hit.impulse,
            gap(&rig),
            hold.impulse,
            rig.body(load).momentum(),
        ]
    }

    #[test]
    fn t01a_t07_moving_pad_across_origins() {
        drop_on_pad(Origin::default(), Vec3::ZERO, Vec3::ZERO);
        let run = |parent| {
            drop_on_pad(
                Origin::new(parent),
                Vec3::new(100.01, 2., -3.),
                Vec3::Y * 0.65,
            )
        };
        let local = run(Vec3::ZERO);
        for distance in [600_000., 7_000_000., 150_000_000_000.] {
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                for sign in [-1., 1.] {
                    let parent = axis * (distance * sign);
                    assert_eq!(run(parent), local, "parent {parent:?}");
                }
            }
        }
    }

    #[test]
    fn guide_across_origins() {
        let size = Vec3::new(0.1, 0.06, 0.2);
        let car = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, size * 0.5);
        let wall = Piece::cuboid(Vec3::X * 0.053, Vec3::X, Vec3::Y, Vec3::new(0.001, 0.1, 2.));
        let gap = 0.002;
        let spacing = f64::from(f32::from_bits(0.002_f32.to_bits() + 1) - 0.002_f32);
        for shift in [0., 600_000., 7_000_000., 150_000_000_000.] {
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                for sign in [-1., 1.] {
                    let parent = axis * (shift * sign);
                    let origin = Origin::new(parent);
                    let d = Vec3::new(64., -32., 16.);
                    let mut world = Mechanism::default();
                    let rail = world.insert(Rigid::fixed(Vec3::ZERO).based_at(origin));
                    let sled = world.insert(
                        Rigid::block(d, size, 1.)
                            .based_at(Origin::new(parent - d))
                            .moving(Vec3::X * 20_000., Vec3::ZERO),
                    );
                    let pair = world.collide([rail, sled], [wall, car], 0.);
                    let joint = world.connect_at(
                        [rail, sled],
                        JointKind::Slider,
                        (origin, Vec3::X * 0.0015),
                        Vec3::X,
                        10.,
                    );
                    world.step(0.000005, Vec3::ZERO).unwrap();
                    let at = world.body(sled).center_in(origin).x;
                    assert!(
                        (at - gap).abs() < spacing
                            && (world.reading(joint).travel - gap).abs() < spacing
                    );
                    assert!((world.contact(pair).impulse.x + 20_000.).abs() < 1e-5);
                    world.recenter(sled, origin);
                    world.recenter(rail, Origin::new(parent + d));
                    world.step(0.001, Vec3::ZERO).unwrap();
                    assert!((world.body(sled).center_in(origin).x - gap).abs() < spacing);
                    assert!(world.contact(pair).impulse.len() < 1e-8);
                    assert!(world.reading(joint).error < spacing);
                }
            }
        }
    }

    #[test]
    fn rails_leave_the_channel_open_and_stop_a_fast_slider() {
        for clearance in [0.002, 0.005, 0.01, 0.02] {
            let mut world = Mechanism::default();
            let rail = world.insert(Rigid::fixed(Vec3::ZERO));
            let size = Vec3::new(0.1, 0.06, 0.2);
            let sled =
                world.insert(Rigid::block(Vec3::ZERO, size, 1.).moving(Vec3::Z * 0.2, Vec3::ZERO));
            let car = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, size * 0.5);
            let pairs = [1., -1.].map(|side| {
                let wall = Piece::cuboid(
                    Vec3::X * ((0.051 + clearance) * side),
                    Vec3::X,
                    Vec3::Y,
                    Vec3::new(0.001, 0.1, 2.),
                );
                world.collide([rail, sled], [wall, car], 0.)
            });
            let mut fired = world.clone();
            world.step(5., Vec3::ZERO).unwrap();
            assert!((world.body(sled).center() - Vec3::Z).len() < 1e-9);
            for id in pairs {
                assert_eq!(world.contact(id).impulse, Vec3::ZERO);
            }
            fired.bodies[sled.0].velocity = Vec3::X * 20_000.;
            let guide = fired.connect([rail, sled], JointKind::Slider, Vec3::ZERO, Vec3::X, 10.);
            fired.command(guide, Drive::Effort(10.));
            fired.step(1. / 60., Vec3::ZERO).unwrap();
            let hit = fired.contact(pairs[0]);
            eprintln!(
                "gap {clearance} x={} V={} {hit:?}",
                fired.body(sled).center().x,
                fired.body(sled).velocity().x
            );
            assert!((fired.body(sled).center().x - clearance).abs() < 1e-6);
            assert!(fired.body(sled).velocity().len() < 1e-6);
            assert!((hit.impulse.x + 20_000. + 10. / 60.).abs() < 1e-5);
            assert!((hit.loss - 200_000_000. - 10. * clearance).abs() < 1e-3);
            assert_eq!(fired.contact(pairs[1]).impulse, Vec3::ZERO);
            // The previous contact is still in the retention band.
            // It must unload, permit free closure, then meet the same
            // wall at its actual location, even at high approach speed.
            fired.command(guide, Drive::Off);
            fired.bodies[sled.0].velocity = Vec3::X * -0.003;
            fired.step(0.010, Vec3::ZERO).unwrap();
            assert!(!fired.contact(pairs[0]).touching);
            assert_eq!(fired.contact(pairs[0]).impulse, Vec3::ZERO);
            assert!((clearance - fired.body(sled).center().x - 30e-6).abs() < 1e-7);
            fired.bodies[sled.0].velocity = Vec3::X * 20_000.;
            fired.step(1e-5, Vec3::ZERO).unwrap();
            assert!((clearance - fired.body(sled).center().x).abs() < 1e-7);
            assert!((fired.contact(pairs[0]).impulse.x + 20_000.).abs() < 1e-5);
        }
    }
}
