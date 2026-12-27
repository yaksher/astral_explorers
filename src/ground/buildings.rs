//! Cast the moving hull in the rotating pad frame. Return contact arms
//! and normals to the same vehicle axes used by the terrain solver.
use super::*;
use crate::encounter::{self, Path, Piece};
use crate::facilities::SITE_HEIGHT;
use rotation::Basis;
use std::sync::LazyLock;

// Maximum extra inward travel before a supporting wall must react.
const MAX_INWARD: f64 = 0.002;
pub(in crate::flight) const WALL_SPEED_LIMIT: f64 =
    MAX_INWARD / crate::craft::structure::RESPONSE_STEP;

struct Block {
    path: Path,
    half: Vec3,
}

fn path(center: Vec3, piece: Piece) -> Path {
    Path {
        center,
        piece,
        velocity: Vec3::ZERO,
        spin: Vec3::ZERO,
    }
}

/// A supported arm can roll across the edge of a shorter wall. Its
/// far end then moves through the original tangent in empty space.
fn support_span(
    wall: Path,
    [from, to]: [Path; 2],
    room: f64,
    n: Vec3,
    dt: f64,
    curvature: f64,
    tip_speed: f64,
) -> Option<f64> {
    // First try the cheap stationary plane. The minimum at each
    // endpoint bounds every material point, even across a rim switch.
    let chord = to.center - from.center;
    let delta = chord + (to.piece.support(n * -1.) - from.piece.support(n * -1.));
    let fixed = encounter::chord_span(room, room + delta.dot(n), curvature, dt)?;
    if 2. * fixed >= dt {
        return Some(fixed);
    }

    // For a moving plane interpolate the two unit normals linearly.
    // Its shortest length is at the midpoint. Scale the allowable
    // overlap down accordingly before testing the unnormalised chord.
    let (m, end) = wall.support_plane(to, n);
    let room = (room - 1e-9) * 0.5 * (n + m).len();
    let start = room - wall.overlap(from, n);
    if room <= 0. || start <= 0. {
        return Some(fixed);
    }

    // At fraction u the projection of any material chord on the
    // turning normal differs from the chord of its projections by
    // -u(1-u) times displacement dot (m-n). The wall is stationary.
    // Add that worst case to the usual curvature error, then take
    // the longer of the two independently certified prefixes.
    let travel = chord.len() + tip_speed * dt;
    let bound = curvature + 2. * travel * (m - n).len() / (dt * dt);
    encounter::chord_span(start, room + end, bound, dt).map(|t| fixed.max(t))
}

struct Facility {
    ids: std::ops::Range<usize>,
    low: Vec3,
    high: Vec3,
}

struct Site {
    blocks: Vec<Block>,
    groups: [Facility; 5],
}

static SITE: LazyLock<Site> = LazyLock::new(|| {
    let blocks: Vec<_> = crate::facilities::solids()
        .iter()
        .map(|&p| {
            let (center, _) = p.bounds();
            Block {
                path: path(center, p.placed(center, |v| v)),
                half: p.half_extents(),
            }
        })
        .collect();
    let groups = crate::facilities::groups().map(|ids| {
        let mut low = blocks[ids.start].path.center;
        let mut high = low;
        for b in &blocks[ids.clone()] {
            let a = b.path.center - b.half;
            let z = b.path.center + b.half;
            low = Vec3::new(low.x.min(a.x), low.y.min(a.y), low.z.min(a.z));
            high = Vec3::new(high.x.max(z.x), high.y.max(z.y), high.z.max(z.z));
        }
        Facility { ids, low, high }
    });
    Site { blocks, groups }
});

impl Site {
    // The ranges preserve the original order, including equal-time hits.
    // Only open a facility if its box touches the search volume.
    fn near(&self, p: Vec3, radius: f64) -> impl Iterator<Item = (usize, &Block)> {
        let r = radius + 1e-9;
        self.groups
            .iter()
            .filter(move |g| {
                p.x + r >= g.low.x
                    && p.x - r <= g.high.x
                    && p.z + r >= g.low.z
                    && p.z - r <= g.high.z
                    && p.y + r >= g.low.y
                    && p.y - r <= g.high.y
            })
            .flat_map(|g| g.ids.clone())
            .map(|i| (i, &self.blocks[i]))
            .filter(move |(_, b)| b.near(p, radius))
    }
}

impl Block {
    fn near(&self, pos: Vec3, radius: f64) -> bool {
        let d = pos - self.path.center;
        d.x.abs() <= self.half.x + radius
            && d.y.abs() <= self.half.y + radius
            && d.z.abs() <= self.half.z + radius
    }

    fn overlaps(&self, d: Vec3, half: Vec3, padding: f64) -> bool {
        let size = self.half + half;
        d.x.abs() <= size.x + padding
            && d.y.abs() <= size.y + padding
            && d.z.abs() <= size.z + padding
    }
}

// Reject other primaries and high arcs before evaluating spin.
pub(super) fn nearby(body: Body, p: Vec3, time: f64, radius: f64) -> bool {
    local_position(body, p, time, radius).is_some()
}

fn local_position(body: Body, p: Vec3, time: f64, radius: f64) -> Option<Vec3> {
    if body != Body::Earth
        || p.z.abs() > 90. + radius
        || (p.len() - EARTH_RADIUS).abs() > SITE_HEIGHT + radius
    {
        return None;
    }
    let local = site_position(p, time);
    (local.x.abs() <= 125. + radius
        && local.y.abs() <= SITE_HEIGHT + radius
        && local.z <= 31. + radius)
        .then_some(local)
}

/// Collision geometry within a sphere about an inertial query point.
/// Pieces are in Earth's fixed axes with the deck center as their origin.
pub(in crate::flight) fn site_solids(
    pos: Vec3,
    time: f64,
    radius: f64,
) -> impl Iterator<Item = Piece> {
    local_position(Body::Earth, pos, time, radius)
        .into_iter()
        .flat_map(move |p| SITE.near(p, radius))
        .map(|(i, _)| crate::facilities::solids()[i])
}

/// Segment in local deck axes. Its midpoint sphere bounds the full
/// segment even when the origin is outside the selected building.
pub(in crate::flight) fn site_blocks(origin: Vec3, n: Vec3, length: f64) -> bool {
    let half = length * 0.5;
    SITE.near(origin + n * half, half).any(|(_, block)| {
        let wall = &block.path;
        wall.piece
            .ray_entry(origin - wall.center, n, length, 0.)
            .is_some()
    })
}

fn fixed_basis(basis: Basis, time: f64) -> Basis {
    let rotation = Body::Earth.rotation();
    Basis {
        right: rotation.carry(basis.right, -time),
        nose: rotation.carry(basis.nose, -time),
    }
}

pub(in crate::flight) struct BuildingPoint {
    pub pair: contact::BuildingPair,
    pub arm: Vec3,
    pub normal: Vec3,
    pub slot: usize,
    pub leg: bool,
    pub drive: Vec3,
    pub penetration: f64,
}

// A single pose can overlap many facility blocks. Transform each
// member just once, retaining wall-first visitation and tie breaking.
struct Placed {
    index: usize,
    piece: Piece,
    offset: Vec3,
    half: Vec3,
}

impl Placed {
    fn reaches(&self, block: &Block, pos: Vec3, pad: f64) -> bool {
        block.overlaps(pos - block.path.center + self.offset, self.half, pad)
    }
}

impl Hull {
    fn placed_hull(&self, axes: Basis, center: Vec3, gear: GearView<'_>) -> Vec<Placed> {
        let mut placed = Vec::with_capacity(self.solids().len());
        for (index, solid) in self.solids().iter().enumerate() {
            let gear = gear.at(solid.slot);
            if solid.leg() && gear == Gear::Missing {
                continue;
            }
            let piece = self.site_piece(solid, axes, center, gear);
            placed.push(Placed {
                index,
                piece,
                offset: piece.bounds().0,
                half: piece.half_extents(),
            });
        }
        placed
    }

    fn site_piece(&self, solid: &contact::Solid, basis: Basis, center: Vec3, gear: Gear) -> Piece {
        self.member_piece(solid, gear)
            .deformed(self.pose(solid.slot))
            .placed(center, |v| basis.world(v))
    }

    // A velocity constraint needs the whole footprint. A translation
    // limit needs only the separating plane, including small clear gaps.
    fn site_pairs(
        &self,
        (body, pos, time): (Body, Vec3, f64),
        basis: Basis,
        center: Vec3,
        gear: GearView<'_>,
        margin: f64,
        mut visit: impl FnMut(usize, usize, Basis, Path, Path),
    ) {
        let radius = self.radius(center) + margin;
        let Some(local) = local_position(body, pos, time, radius) else {
            return;
        };
        let mut blocks = SITE.near(local, radius).peekable();
        if blocks.peek().is_none() {
            return;
        }
        let axes = fixed_basis(basis, time);
        let (offset, half) = self.enclosure(axes, center);
        let mut placed = None;
        for (id, block) in blocks {
            if !block.overlaps(local - block.path.center + offset, half, margin) {
                continue;
            }
            let pieces = placed.get_or_insert_with(|| self.placed_hull(axes, center, gear));
            for p in pieces.iter() {
                if p.reaches(block, local, margin) {
                    visit(id, p.index, axes, block.path, path(local, p.piece));
                }
            }
        }
    }

    pub(in crate::flight) fn wall_limits<'a>(
        &self,
        arc: Arc,
        basis: Basis,
        center: Vec3,
        gear: impl Into<GearView<'a>>,
        margin: f64,
        mut limit: impl FnMut(Vec3, f64),
    ) {
        self.site_pairs(
            (arc.body, arc.local.r, arc.time),
            basis,
            center,
            gear.into(),
            margin,
            |_, _, axes, wall, moving| {
                // The existing footprint already constrains every wall
                // inside the contact skin. Append only the clear ones.
                if let Some((hit, gap)) = encounter::support(wall, moving, margin)
                    && gap > contact::SKIN
                {
                    limit(basis.world(axes.local(hit.normal)), gap);
                }
            },
        );
    }

    /// A second craft can also load this hull against a building.
    /// Keep all flat-face witnesses for roof landings.
    pub(in crate::flight) fn buildings<'a>(
        &self,
        body: Body,
        pos: Vec3,
        time: f64,
        basis: Basis,
        center: Vec3,
        gear: impl Into<GearView<'a>>,
    ) -> Vec<BuildingPoint> {
        let gear = gear.into();
        let mut out = Vec::new();
        self.site_pairs(
            (body, pos, time),
            basis,
            center,
            gear,
            contact::SKIN,
            |id, index, axes, wall, moving| {
                let Some((hit, _)) = encounter::support(wall, moving, contact::SKIN) else {
                    return;
                };
                let solid = &self.solids()[index];
                for p in encounter::wall_patch(wall, moving, hit) {
                    let arm = axes.local(p.arm_b);
                    out.push(BuildingPoint {
                        pair: contact::BuildingPair::new(id, index),
                        arm,
                        normal: axes.local(p.normal),
                        slot: solid.slot,
                        leg: solid.leg(),
                        drive: self.drive(index, arm + center, gear.at(solid.slot)),
                        penetration: p.penetration,
                    });
                }
            },
        );
        out
    }
}

impl Sweep<'_> {
    /// A wall crossing can start and finish above the terrain. Test
    /// separately even when another part is already skidding on the ground.
    pub(super) fn building_event(
        &self,
        start: Arc,
        end: Arc,
        sample: &impl Fn(f64) -> Result<Arc, InvalidCoast>,
    ) -> Result<Option<(Arc, Option<Boundary>)>, InvalidCoast> {
        let dt = end.time - start.time;
        // A vacuum arc must cross the atmospheric boundary and be
        // resampled before it can reach any part of the spaceport.
        if start.body != Body::Earth || dt <= 0. || !start.in_air() {
            return Ok(None);
        }
        let relative = |arc: Arc| arc.local.v - arc.body.surface_velocity(arc.local.r);
        let speed = relative(start).len().max(relative(end).len()) + 20. * dt;
        let travel = dt * speed;
        let range = self.radius + travel + contact::SKIN;
        let Some(origin) = local_position(start.body, start.local.r, start.time, range) else {
            return Ok(None);
        };
        let mut blocks = SITE.near(origin, range).peekable();
        if blocks.peek().is_none() {
            return Ok(None);
        }
        let finish = site_position(end.local.r, end.time);
        let chord = (finish - origin) * dt.recip();
        let axes = fixed_basis(self.attitude.basis, start.time);
        let alpha = self
            .torque
            .map_or(0., |t| t.len() * self.inertia.inverse.norm_bound());
        let omega = self
            .torque
            .map_or(Vec3::ZERO, |_| self.attitude.omega(self.inertia));
        let spin = start.body.angular_speed() + (omega.len() + dt * alpha);
        let hinge = if self.gear.summary().moving() && self.torque.is_some() {
            gear::LINK_SPEED * self.hull.link_scale()
        } else {
            0.
        };
        let acceleration = (end.local.v - start.local.v).len() / dt
            + 2. * start.body.angular_speed() * start.local.v.len()
            + 20.;
        let reach = self.radius * spin + hinge + acceleration * dt;
        let curvature =
            2. * (acceleration + self.radius * (spin * spin + alpha) + hinge * (4. + 2. * spin));

        // A new impulse can drive a briefly unloaded contact into a hard strike.
        // Recast across any real gap at rebound speed, even on the same face.
        let allowance = |hit: &encounter::Touch, slot| {
            let rotation = start.body.rotation();
            let v = rotation.carry(relative(start), -start.time);
            let w = axes.world(omega) - rotation.spin();
            let withdrawal = self
                .field
                .at(slot, axes.local(hit.arm_b) + self.center)
                .dot(axes.local(hit.normal));
            let normal = (v + w.cross(hit.arm_b)).dot(hit.normal) + withdrawal;
            // Ignore less than a centimetre per second of chatter.
            (normal >= -contact::HULL_CUSHION).then_some(if withdrawal > 0.01 {
                MAX_INWARD
            } else {
                contact::SKIN
            })
        };
        let mut until = dt;
        let mut event = None;
        let (offset, half) = self.hull.enclosure(axes, self.center);
        // Test a loaded block first so its support interval also limits
        // the broad phase for the surrounding buildings. This search
        // only returns an epoch. The manifold still visits the baked
        // site order and retains every simultaneous witness.
        let prior = self.hull.first_wall(start.time);
        let mut placed = None;
        for (id, block) in prior
            .into_iter()
            .map(|i| (i, &SITE.blocks[i]))
            .chain(blocks.filter(|(i, _)| Some(*i) != prior))
        {
            let pad = speed * until + until * reach + contact::SKIN;
            if !block.overlaps(origin - block.path.center + offset, half, pad) {
                continue;
            }
            let pieces =
                placed.get_or_insert_with(|| self.hull.placed_hull(axes, self.center, self.gear));
            for p in pieces.iter() {
                if !p.reaches(block, origin, pad) {
                    continue;
                }
                let index = p.index;
                let solid = &self.hull.solids()[index];
                let gear = self.gear.at(solid.slot);
                let initial = p.piece;
                let moving = path(origin, initial);
                let wall_span = |n: Vec3, room: f64| {
                    let chord_limit = |arc: Arc, finish: Vec3| {
                        let dt = arc.time - start.time;
                        let pose = match self.torque {
                            Some(torque) => self.attitude.pose_at(torque, self.inertia, dt),
                            None => self.attitude.basis,
                        };
                        let last = self.hull.site_piece(
                            solid,
                            fixed_basis(pose, arc.time),
                            self.center,
                            gear,
                        );
                        support_span(
                            block.path,
                            [moving, path(finish, last)],
                            room,
                            n,
                            dt,
                            curvature,
                            self.radius * spin,
                        )
                    };
                    let first = chord_limit(end, finish)?;
                    // On a fast spin the curvature allowance for a full frame can
                    // swamp the true approach speed. Check the same wall plane
                    // on a prefix with at most a quarter of the inward allowance
                    // as chord error. Both certified spans start at this pose.
                    let h = (2. * room / curvature).sqrt();
                    if first < h && h < dt {
                        let time = start.time + h;
                        if time > start.time
                            && time < end.time
                            && let Ok(mid) = sample(time)
                        {
                            let p = site_position(mid.local.r, mid.time);
                            let refined = chord_limit(mid, p).unwrap_or(mid.time - start.time);
                            return Some(first.max(refined));
                        }
                    }
                    Some(first)
                };
                // Reconfirm a wall support on its own two shapes.
                // Another face of the craft or a different block must
                // still get a fresh continuous sweep.
                if hinge == 0.
                    && let Some((n, loaded)) = self
                        .hull
                        .building_support(start.time, contact::BuildingPair::new(id, index))
                    && (loaded || self.torque.is_some())
                    && let Some((contact, gap)) =
                        encounter::support(block.path, moving, contact::SKIN)
                    && axes.world(n).dot(contact.normal) > 0.995
                    // A flex retry is for a gap. An unloaded body that already
                    // overlaps the wall may be moving back out of it. Give
                    // that contact the regular starting-overlap treatment.
                    && let Some(room) = if gap <= encounter::TOL {
                        loaded.then_some(MAX_INWARD)
                    } else {
                        allowance(&contact, solid.slot)
                    }
                {
                    // A retreating skin can cancel several m/s of bulk
                    // motion. Keep the ordinary two millimetre limit in
                    // that case. Unloaded retries also stop at the next
                    // structural step. No impulse is carried over.
                    let t = if loaded {
                        wall_span(contact.normal, MAX_INWARD).unwrap_or(dt)
                    } else {
                        wall_span(contact.normal, room)
                            .unwrap_or(dt)
                            .min(crate::craft::structure::RESPONSE_STEP)
                    };
                    if t >= until {
                        continue;
                    }
                    if start.time + t > start.time {
                        until = t;
                        event = Some(Some(Boundary::Ground));
                        continue;
                    }
                }
                let invalid = std::cell::Cell::new(false);
                let cast =
                    encounter::articulated(chord, until, reach, curvature, encounter::TOL, |t| {
                        if t == 0. {
                            return ([block.path.piece, initial], origin - block.path.center);
                        }
                        let arc = sample(start.time + t).unwrap_or_else(|_| {
                            invalid.set(true);
                            start
                        });
                        let (pose, gear) = match self.torque {
                            Some(torque) => (
                                self.attitude.pose_at(torque, self.inertia, t),
                                gear.after(t),
                            ),
                            None => (self.attitude.basis, gear),
                        };
                        let piece = self.hull.site_piece(
                            solid,
                            fixed_basis(pose, arc.time),
                            self.center,
                            gear,
                        );
                        (
                            [block.path.piece, piece],
                            site_position(arc.local.r, arc.time) - block.path.center,
                        )
                    });
                if invalid.get() {
                    return Err(InvalidCoast);
                }
                let (t, boundary) = match cast {
                    encounter::Sweep::Clear => continue,
                    encounter::Sweep::Hit(hit) if start.time + hit.time == start.time => {
                        // A fresh impulse can drive an existing support right
                        // through a wall. Keep the step positive and limit
                        // inward travel before applying the reaction.
                        let closing = -chord.dot(hit.normal) + reach;
                        if closing * until <= MAX_INWARD {
                            continue;
                        }
                        // Fast rotation can be almost entirely along the
                        // wall. Only a moving hinge needs the tip speed
                        // bound when the endpoint supports clear the plane.
                        let span = if hinge == 0. {
                            let Some(t) = wall_span(hit.normal, MAX_INWARD) else {
                                continue;
                            };
                            t
                        } else {
                            MAX_INWARD / closing
                        };
                        (span, Some(Boundary::Ground))
                    }
                    encounter::Sweep::Hit(hit) => {
                        // Two withdrawn hits can leave a gap just beyond
                        // the manifold skin. The rigid time of arrival then
                        // repeats while the actual material point backs
                        // away. Verify the two current shapes and contact
                        // plane before allowing one bounded response step.
                        let step = crate::craft::structure::RESPONSE_STEP;
                        let mut t = hit.time;
                        if t < step
                            && hinge == 0.
                            && self.torque.is_some()
                            && self.hull.rechecking(start.time) == Some(contact::Recheck::Repeated)
                            && self.field.mode().active()
                            && let Some((now, gap)) =
                                encounter::support(block.path, moving, MAX_INWARD)
                            && gap > encounter::TOL
                            && now.normal.dot(hit.normal) > 0.995
                            && allowance(&now, solid.slot) == Some(MAX_INWARD)
                        {
                            let span = wall_span(now.normal, gap + MAX_INWARD).unwrap_or(dt);
                            t = t.max(span.min(step).min(until));
                        }
                        (t, Some(Boundary::Ground))
                    }
                    encounter::Sweep::Unresolved(t) => (t, None),
                };
                if start.time + t > start.time && t <= until {
                    until = t;
                    event = Some(boundary);
                }
            }
        }
        match event {
            None => Ok(None),
            Some(boundary) => Ok(Some((sample(start.time + until)?, boundary))),
        }
    }
}

#[test]
fn t07_overhanging_arm_rotates_past_a_wall_edge() {
    let block = path(
        Vec3::new(-1., -1., 0.),
        Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(1., 1., 1.)),
    );
    let half = Vec3::new(2., 0.25, 0.25);
    let mut arm = path(
        Vec3::Y * 2e-5,
        Piece::cuboid(Vec3::new(2., 0.25, 0.), Vec3::X, Vec3::Y, half),
    );
    arm.spin = Vec3::Z * -4.;
    let dt = 0.002;
    let span = |p: Path| {
        support_span(block, [p, p.at(dt)], MAX_INWARD, Vec3::Y, dt, 132., 16.5).unwrap_or(dt)
    };
    // The free end passes 32 mm below the roof plane. At the
    // edge itself the whole arm remains in the clear.
    assert!(block.overlap(arm.at(dt), Vec3::Y) > 0.03);
    assert_eq!(span(arm), dt);
    // Move a metre of the arm over the roof. The first 2 mm at
    // the edge must now trigger a reaction, even on the same turn.
    arm.center.x = -1.;
    let t = span(arm);
    assert!(t > 0. && t < dt);
    assert!((4. * t).tan() - arm.center.y <= MAX_INWARD);
}

#[test]
fn tower_keeps_wall_first_pairs_when_a_stack_spans_multiple_decks() {
    let f = Flight::try_new(&Craft::lunar()).unwrap();
    let s = f.sweep(f.airframe.properties(&f.stages), None);
    let [x, _, z] = crate::facilities::TOWER;
    let pos = site_world(Vec3::new(x.into(), 41., z.into()), f.time);
    let mut pairs = Vec::new();
    s.hull.site_pairs(
        (f.body, pos, f.time),
        f.attitude.basis,
        s.center,
        s.gear,
        contact::SKIN,
        |id, index, _, _, moving| pairs.push((id, index, moving.piece)),
    );

    // Compare against a fresh transformation for each block, including
    // both the original member index and the order of simultaneous hits.
    let axes = fixed_basis(f.attitude.basis, f.time);
    let local = site_position(pos, f.time);
    let mut direct = Vec::new();
    for (id, block) in SITE.blocks.iter().enumerate() {
        for (index, solid) in s.hull.solids().iter().enumerate() {
            let gear = s.gear.at(solid.slot);
            if solid.leg() && gear == Gear::Missing {
                continue;
            }
            let p = s.hull.site_piece(solid, axes, s.center, gear);
            if block.overlaps(
                local - block.path.center + p.bounds().0,
                p.half_extents(),
                contact::SKIN,
            ) {
                direct.push((id, index, p));
            }
        }
    }
    assert!(direct.windows(2).any(|w| w[0].0 != w[1].0));
    assert_eq!(pairs, direct);
}
