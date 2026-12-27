//! A fixed separating plane for nearby coasters whose rotation-safe
//! spheres overlap. Only an unchanging pose may certify an interval.
//! Any uncertainty returns the pair to the normal moving-shape solve.
use super::*;
use crate::encounter::SUPPORT_BAND;

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Gap {
    bodies: [usize; 2],
    axis: Vec3,
    span: f64,
}

impl Gap {
    fn reach(f: &Flight, id: usize, axis: Vec3) -> Option<(f64, Vec3)> {
        let steady = if let Some(f) = f.ship(id) {
            f.attitude.axes == Vec3::ZERO
                && f.hold == Hold::Inertial
                && !f.ground.transmitting
                && !f.structure.vibrating()
                && f.stress.elastic_energy == 0.
                && f.stress.flex == 0.
        } else {
            f.piece(id).quiet_frame()
        };
        if !steady {
            return None;
        }
        let v = f.collider(id);
        if v.spin != Vec3::ZERO || v.gear.requested() {
            return None;
        }
        let mut reach = f64::NEG_INFINITY;
        for solid in v.hull.solids() {
            if solid.leg() && v.gear == Gear::Missing {
                continue;
            }
            let shape = v.hull.member_piece(solid, v.gears.at(solid.slot));
            let piece = intercraft::placed(shape, v.hull.pose(solid.slot), v.props.center, v.basis);
            reach = reach.max(piece.support(axis).dot(axis));
        }
        reach.is_finite().then_some((reach, v.vel))
    }

    fn measure(f: &Flight, [a, b]: [usize; 2], axis: Vec3) -> Option<(f64, f64)> {
        let (x, va) = Self::reach(f, a, axis)?;
        let (y, vb) = Self::reach(f, b, axis * -1.)?;
        Some((x + y, (va - vb).dot(axis)))
    }

    pub fn check(f: &Flight, bodies: [usize; 2], delta: Vec3, accel: f64) -> Option<(Self, f64)> {
        let axis = delta.normalized();
        if axis == Vec3::ZERO {
            return None;
        }
        let (span, speed) = Self::measure(f, bodies, axis)?;
        let free = delta.dot(axis) - span - SUPPORT_BAND - 1e-5;
        if free <= 0. {
            return None;
        }
        // Projection on a fixed direction can close by at most
        // speed*h + accel*h²/2. Ignore any initial opening speed.
        // The caller clips the result at the common patch horizon.
        let closing = speed.max(0.);
        let h = 2. * free / (closing + (closing * closing + 2. * accel * free).sqrt());
        Some((Self { bodies, axis, span }, h))
    }

    pub fn valid(&self, f: &Flight) -> bool {
        // The conic keys were checked first. A change in attitude,
        // controls or structure can independently invalidate the gap.
        Self::measure(f, self.bodies, self.axis).is_some_and(|(now, _)| now <= self.span)
    }
}
