//! An endpoint witness for torn shells crossing an edited lunar wall.
//! The normal sweep remains authoritative for all earlier events. This
//! additional check admits only shallow, rapidly closing material crossings.
use super::*;
use crate::terrain::Terrain;

// These are eligibility limits, never replacements for the contact skin.
pub(super) const SEARCH_GAP: f64 = 0.30;
const MAX_TRAVEL: f64 = 0.05;
const MIN_SPEED: f64 = 100.;

// Per-interval, only for a single torn shell. Never cache a rejected pose or
// carry a witness across a release, refit, terrain commit or common retry.
pub(in crate::flight) struct RimStart {
    slot: usize,
    pose: PartPose,
    shape: std::sync::Arc<Shape>,
    basis: Basis,
    center: Vec3,
    position: Vec3,
    time: f64,
    bed: Terrain,
}

impl Hull {
    #[inline]
    pub(in crate::flight) fn rim_start(
        &self,
        arc: &crate::flight::Arc,
        props: Properties,
        basis: Basis,
        gear: Gear,
        bed: &Terrain,
    ) -> Option<RimStart> {
        if arc.body != Body::Moon
            || gear != Gear::Missing
            || bed.revision() == 0
            || (arc.local.v - arc.body.surface_velocity(arc.local.r)).len() <= MIN_SPEED
            || self.stamp.is_some()
            || arc.time <= self.last_push + 1e-9
        {
            return None;
        }
        let mut pieces = self
            .folds()
            .iter()
            .enumerate()
            .filter(|(_, f)| f.section != ShellSection::Whole);
        let (slot, _) = pieces.next()?;
        if pieces.next().is_some() {
            return None;
        }
        Some(RimStart {
            slot,
            pose: self.pose(slot),
            shape: self.shape.clone(),
            basis,
            center: props.center,
            position: arc.local.r,
            time: arc.time,
            bed: bed.clone(),
        })
    }
}

pub(super) struct Step<'a> {
    pub time: f64,
    pub dt: f64,
    pub field: Field<'a>,
    pub terrain: &'a Terrain,
}

#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub arm: Vec3,
    pub normal: Vec3,
    pub slot: usize,
    pub radius: f64,
    pub delta: Vec3,
}

impl RimStart {
    // Do not let the rare path inflate the ordinary solver's stack frame.
    #[inline(never)]
    pub(super) fn strike(
        &self,
        hull: &Hull,
        patch: GroundPatch,
        local: &State,
        attitude: &Attitude,
        props: Properties,
        Step {
            time,
            dt,
            field,
            terrain,
        }: Step<'_>,
    ) -> Option<Hit> {
        let body = patch.body;
        let basis = attitude.basis;
        if body != Body::Moon
            || !(dt > 0. && (time - self.time - dt).abs() <= 1e-12)
            || !std::sync::Arc::ptr_eq(&self.shape, &hull.shape)
            || !terrain.same_snapshot(&self.bed)
            || !terrain.same_snapshot(terrain.for_contact(true))
            || time - dt <= hull.last_push + 1e-9
            || (local.v - body.surface_velocity(local.r)).len() <= MIN_SPEED
            || attitude.omega(props.inertia).len() * dt >= 0.02
        {
            return None;
        }
        let gear = Gear::Missing;
        let origin = basis.local(local.r - patch.offset) - props.center;
        let surface_gap =
            |p: Vec3| p.len() - body.radius() - terrain.levels(body, p.normalized(), time).floor;
        let mut best = None;
        let mut low = -RESPONSE_GAP;
        for f in &hull.shape.features {
            if f.part != self.slot
                || f.radius == 0.
                || f.gear.is_some()
                || f.fin.is_some()
                || hull
                    .folds()
                    .get(f.part)
                    .is_none_or(|q| q.section == ShellSection::Whole)
            {
                continue;
            }
            let (site, frame) = hull.shape.posed(f, &hull.poses, gear.pose());
            let arm = site.nearest(origin, &frame);
            if (origin + arm).len() > body.radius() + SEARCH_GAP {
                continue;
            }
            let radial = arm - site.at;
            for theta in [0.0, -0.04, 0.04] {
                let arm = site.at + radial.rotated(frame.axis, theta) - props.center;
                let p = local.r + basis.world(arm);
                let d = surface_gap(p);
                if d < low {
                    low = d;
                    best = Some((
                        arm,
                        p,
                        site.part,
                        site.radius,
                        frame.axis,
                        site.at - props.center,
                    ));
                }
            }
        }

        let (mut arm, mut p, slot, radius, axis, hub) = best?;
        // Refine only after a sampled point penetrates. The search stays
        // on the material rim and never extrapolates a tangent plane.
        let mut width = 0.16;
        for _ in 0..10 {
            let radial = arm - hub;
            for turn in [-width, width] {
                let a = hub + radial.rotated(axis, turn);
                let q = local.r + basis.world(a);
                let d = surface_gap(q);
                if d < low {
                    (arm, p, low) = (a, q, d);
                }
            }
            width *= 0.5;
        }
        if low < -MAX_TRAVEL {
            return None;
        }
        let up = p.normalized();
        let east = up.clockwise();
        if east.dot(east) < 1e-12 {
            return None;
        }
        let east = east.normalized();
        let north = up.cross(east);
        let slope = |a: Vec3| (surface_gap(p + a * 0.01) - surface_gap(p - a * 0.01)) * 50.;
        let normal = (up + east * slope(east) + north * slope(north)).normalized();
        let spin = attitude.omega(props.inertia) - basis.local(body.rotation().spin());
        let v = local.v - body.surface_velocity(local.r)
            + basis.world(spin.cross(arm) + field.at(slot, arm + props.center));
        let clean = Terrain::default();
        let raw = p.len() - body.radius() - clean.levels(body, up, time).floor;
        // Lift this *same* point through the old flex pose and
        // rigid basis, then sample the rotating surface at the start time.
        let now = hull.pose(slot);
        let material = now.inverse_direction(arm + props.center - now.point(Vec3::ZERO));
        let then = self.position + self.basis.world(self.pose.point(material) - self.center);
        let prior =
            then.len() - body.radius() - self.bed.levels(body, then.normalized(), self.time).floor;
        if !(prior > SKIN && prior.is_finite() && v.dot(normal) < -(0.15 * v.len()).max(MIN_SPEED))
            || v.len() * dt > MAX_TRAVEL
            || (raw - low).abs() < SKIN
            || !(low.is_finite() && (p - then).len() <= MAX_TRAVEL)
        {
            return None;
        }
        // Radial displacement on this one ray has an exact surface
        // target and leaves both the impulse arm and old patch alone.
        let delta = up * (1e-9 - low);
        if surface_gap(p + delta).abs() > 1e-6 {
            return None;
        }

        Some(Hit {
            arm,
            normal: basis.local(normal),
            slot,
            radius,
            delta,
        })
    }
}
