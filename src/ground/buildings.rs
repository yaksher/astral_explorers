//! Cast the moving hull in the rotating pad frame. Return contact arms
//! and normals to the same vehicle axes used by the terrain solver.
use super::*;
use crate::encounter::{self, Path, Piece};
use rotation::Basis;
use std::sync::LazyLock;

// Maximum extra inward travel before a supporting wall must react.
const MAX_INWARD: f64 = 0.002;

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

static BLOCKS: LazyLock<Vec<Block>> = LazyLock::new(|| {
    crate::facilities::solids()
        .iter()
        .map(|&p| {
            let (center, _) = p.bounds();
            Block {
                path: path(center, p.placed(center, |v| v)),
                half: p.half_extents(),
            }
        })
        .collect()
});

impl Block {
    fn near(&self, pos: Vec3, radius: f64) -> bool {
        let d = pos - self.path.center;
        d.x.abs() <= self.half.x + radius
            && d.y.abs() <= self.half.y + radius
            && d.z.abs() <= self.half.z + radius
    }

    fn reaches(&self, hull: Path, padding: f64) -> bool {
        let d = hull.center - self.path.center + hull.piece.bounds().0;
        let size = self.half + hull.piece.half_extents();
        d.x.abs() <= size.x + padding
            && d.y.abs() <= size.y + padding
            && d.z.abs() <= size.z + padding
    }
}

// Reject other primaries and high arcs before evaluating spin.
pub(super) fn nearby(body: Body, p: Vec3, time: f64, radius: f64) -> bool {
    if body != Body::Vale
        || p.z.abs() > 90. + radius
        || (p.len() - VALE_RADIUS).abs() > 55. + radius
    {
        return false;
    }
    let local = site_position(p, time);
    local.x.abs() <= 125. + radius && local.y.abs() <= 55. + radius && local.z <= 5. + radius
}

fn fixed_basis(basis: Basis, time: f64) -> Basis {
    let rotation = Body::Vale.rotation();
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

impl Hull {
    fn site_piece(&self, solid: &contact::Solid, basis: Basis, center: Vec3, gear: Gear) -> Piece {
        self.member_piece(solid, gear)
            .deformed(self.pose(solid.slot))
            .placed(center, |v| basis.world(v))
    }

    /// A second craft can also load this hull against a building.
    /// Keep all flat-face witnesses for roof landings.
    pub(in crate::flight) fn buildings(
        &self,
        body: Body,
        pos: Vec3,
        time: f64,
        basis: Basis,
        center: Vec3,
        gear: Gear,
    ) -> Vec<BuildingPoint> {
        let mut out = Vec::new();
        let radius = self.radius(center) + contact::SKIN;
        if !nearby(body, pos, time, radius) {
            return out;
        }
        let local = site_position(pos, time);
        let axes = fixed_basis(basis, time);
        for (id, block) in BLOCKS
            .iter()
            .enumerate()
            .filter(|(_, b)| b.near(local, radius))
        {
            for (index, solid) in self.solids().iter().enumerate() {
                if solid.leg() && gear == Gear::Missing {
                    continue;
                }
                let moving = path(local, self.site_piece(solid, axes, center, gear));
                if !block.reaches(moving, contact::SKIN) {
                    continue;
                }
                let Some((hit, _)) = encounter::support(block.path, moving, contact::SKIN) else {
                    continue;
                };
                for p in encounter::patch(block.path, moving, hit) {
                    let arm = axes.local(p.arm_b);
                    out.push(BuildingPoint {
                        pair: contact::BuildingPair::new(id, index),
                        arm,
                        normal: axes.local(p.normal),
                        slot: solid.slot,
                        leg: solid.leg(),
                        drive: self.drive(index, arm + center, gear),
                        penetration: p.penetration,
                    });
                }
            }
        }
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
        if start.body != Body::Vale || dt <= 0. || !start.in_air() {
            return Ok(None);
        }
        let relative = |arc: Arc| arc.local.v - arc.body.surface_velocity(arc.local.r);
        let travel = dt * (relative(start).len().max(relative(end).len()) + 20. * dt);
        let range = self.radius + travel + contact::SKIN;
        if !nearby(start.body, start.local.r, start.time, range) {
            return Ok(None);
        }
        let origin = site_position(start.local.r, start.time);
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
        let hinge = if self.gear.moving() && self.torque.is_some() {
            gear::LINK_SPEED
        } else {
            0.
        };
        let acceleration = (end.local.v - start.local.v).len() / dt
            + 2. * start.body.angular_speed() * start.local.v.len()
            + 20.;
        let reach = self.radius * spin + hinge + acceleration * dt;
        let curvature =
            2. * (acceleration + self.radius * (spin * spin + alpha) + hinge * (4. + 2. * spin));
        let pad = travel + dt * reach + contact::SKIN;
        // A new impulse can drive a briefly unloaded contact into a hard strike.
        // Recast across any real gap at rebound speed, even on the same face.
        let pressing = |hit: &encounter::Touch| {
            let rotation = start.body.rotation();
            let v = rotation.carry(relative(start), -start.time);
            let w = axes.world(omega) - rotation.spin();
            (v + w.cross(hit.arm_b)).dot(hit.normal) >= -contact::HULL_CUSHION
        };
        let mut until = dt;
        let mut event = None;
        for (id, block) in BLOCKS
            .iter()
            .enumerate()
            .filter(|(_, b)| b.near(origin, range))
        {
            for (index, solid) in self.hull.solids().iter().enumerate() {
                if solid.leg() && self.gear == Gear::Missing {
                    continue;
                }
                let initial = self.hull.site_piece(solid, axes, self.center, self.gear);
                let moving = path(origin, initial);
                if !block.reaches(moving, pad) {
                    continue;
                }
                // Reconfirm a wall support on its own two shapes.
                // Another face of the craft or a different block must
                // still get a fresh continuous sweep.
                if hinge == 0.
                    && let Some(n) = self
                        .hull
                        .building_normal(start.time, contact::BuildingPair::new(id, index))
                    && let Some((contact, gap)) =
                        encounter::support(block.path, moving, contact::SKIN)
                    && axes.world(n).dot(contact.normal) > 0.995
                    && (gap <= encounter::TOL || pressing(&contact))
                {
                    let n = contact.normal;
                    let pose = match self.torque {
                        Some(torque) => self.attitude.pose_at(torque, self.inertia, dt),
                        None => self.attitude.basis,
                    };
                    let last = self.hull.site_piece(
                        solid,
                        fixed_basis(pose, end.time),
                        self.center,
                        self.gear,
                    );
                    // Minimum support at each endpoint bounds every material
                    // point along this fixed site plane, even if the closest
                    // vertex changes. Subtract the curvature error between
                    // them. Tiny gaps on a loaded slide can then be closed
                    // by the support solve without retrying at each zero.
                    let delta =
                        finish - origin + (last.support(n * -1.) - initial.support(n * -1.));
                    let Some(t) =
                        encounter::chord_span(MAX_INWARD, MAX_INWARD + delta.dot(n), curvature, dt)
                    else {
                        continue;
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
                                self.gear.after(t),
                            ),
                            None => (self.attitude.basis, self.gear),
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
                        let closing = -chord.dot(hit.normal) + self.radius * spin + hinge;
                        if closing * until <= MAX_INWARD {
                            continue;
                        }
                        (MAX_INWARD / closing, Some(Boundary::Ground))
                    }
                    encounter::Sweep::Hit(hit) => (hit.time, Some(Boundary::Ground)),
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
