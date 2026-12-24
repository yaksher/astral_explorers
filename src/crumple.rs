//! Irreversible shortening of an axial stack. The rigid impulse has
//! already changed bulk motion. Only the high-frequency load passed to
//! the frame can be attenuated by plastic work here.
use super::{Frame, Hull, Shape, Vec3};
use crate::craft::Profile;

#[derive(Clone, Copy, Default, Debug)]
struct Fold {
    spent: f64,
    shift: Vec3,
}

#[derive(Clone, Default, Debug)]
pub(in crate::flight) struct Crush {
    // Fraction of travel spent, keyed by the original physical ID.
    // Undamaged ships and loose fittings have no extra allocation.
    travel: Vec<Fold>,
}

impl Crush {
    fn used(&self, id: usize) -> f64 {
        self.travel.get(id).map_or(0., |v| v.spent)
    }

    pub(super) fn shift(&self, id: usize) -> Vec3 {
        self.travel.get(id).map_or(Vec3::ZERO, |v| v.shift)
    }

    fn entry(&mut self, id: usize) -> &mut Fold {
        if self.travel.len() <= id {
            self.travel.resize(id + 1, Fold::default());
        }
        &mut self.travel[id]
    }

    // Permanently move the lower collar and its descendants. Store offsets
    // by physical ID so a cut through the column cannot undo an earlier
    // displacement. Radial fittings follow their attachment along the skin.
    fn displace(&mut self, shape: &Shape) {
        let mut offset = Vec3::ZERO;
        for (i, frame) in shape.frames.iter().enumerate() {
            if i == 0 || shape.frames[i - 1].column != frame.column {
                offset = Vec3::ZERO;
                if let Some((anchor, parent)) = shape.frames[i..]
                    .iter()
                    .take_while(|a| a.column == frame.column)
                    .find_map(|a| a.host.map(|j| (a, j as usize)))
                    && parent < i
                {
                    let host = shape.frames[parent];
                    let along = (0.5
                        - (anchor.center - host.center).dot(host.axis)
                            / f64::from(host.kind.spec().height))
                    .clamp(0., 1.);
                    let prior = shape.shifts.get(parent).copied().unwrap_or_default();
                    offset = self.shift(host.id) - prior;
                    if host.tank() {
                        let delta = f64::from(host.depth(self, 0.)) - shape.depth(parent);
                        offset = offset + host.axis * (along * delta);
                    }
                }
            }
            if offset != Vec3::ZERO {
                let member = self.entry(frame.id);
                member.shift = member.shift + offset;
            }
            if frame.tank() {
                let delta = f64::from(frame.depth(self, 0.)) - shape.depth(i);
                offset = offset + frame.axis * delta;
            }
        }
    }

    pub(in crate::flight) fn fragment(&self, hull: &Hull, mut mask: u64) -> Self {
        if self.travel.is_empty() {
            return Self::default();
        }
        let mut travel = Vec::with_capacity(mask.count_ones() as usize);
        while mask != 0 {
            let slot = mask.trailing_zeros() as usize;
            travel.push(self.travel.get(hull.id(slot)).copied().unwrap_or_default());
            mask &= mask - 1;
        }
        Self { travel }
    }

    fn take(&mut self, id: usize, capacity: f64, available: f64) -> f64 {
        let old = self.used(id);
        let spent = available.min((1. - old) * capacity);
        if spent <= 0. {
            return 0.;
        }
        self.entry(id).spent = (old + spent / capacity).min(1.);
        spent
    }
}

impl Frame {
    pub(super) fn tank(self) -> bool {
        matches!(self.kind.spec().profile, Profile::Tank { .. })
    }

    pub(super) fn shell(self) -> bool {
        let spec = self.kind.spec();
        spec.crush_depth > 0.
            && spec.model.is_empty()
            && (self.tank() || (self.exposed && spec.thrust > 0.))
    }

    fn capacity(self) -> f64 {
        // The bell spends its normal impact rating over its travel.
        // A tank has a longer crush path and two stiff collars.
        self.kind.spec().impact * if self.tank() { 3. } else { 1. }
    }

    pub(super) fn depth(self, state: &Crush, loss: f64) -> f32 {
        // A single wear event can hit many points on one rim. Keep full
        // precision for work, quantise only the shared visible envelope.
        if loss >= 1. && self.exposed && self.kind.spec().thrust > 0. {
            return self.kind.crush_depth();
        }
        let travel = state.used(self.id);
        if travel <= 0. || !self.shell() {
            return 0.;
        }
        self.kind.crush_depth() * ((travel * 128.).floor() as f32 / 128.)
    }
}

impl Hull {
    pub(in crate::flight) fn folds(&self) -> &[f32] {
        &self.shape.depths
    }

    pub(in crate::flight) fn fold_center_since(&self, from: f64) -> Option<Vec3> {
        if self.onset > from {
            self.fold_center
        } else {
            None
        }
    }

    // Preserve elastic motion over the approach. Only the permanent
    // displacement made at the endpoint belongs to the next interval.
    pub(in crate::flight) fn before_fold(&self, old: &Self, slot: usize) -> super::PartPose {
        let shift = |hull: &Hull| hull.shape.shifts.get(slot).copied().unwrap_or_default();
        self.pose(slot).translated(shift(old) - shift(self))
    }

    // When a whole end bears on one surface, let the craft advance through
    // the collapsing shell. Set a normal speed for the next short stroke
    // from the work the shell can absorb. The regular contact solve still
    // owns the actual impulses, friction, rotation and any energy returned
    // by the frame. A scrape or multiple competing supports stay rigid.
    pub(super) fn yield_end(&mut self, motion: &super::Motion, center: Vec3, state: &Crush) {
        let Some(first) = self.points.first() else {
            return;
        };
        let slot = first.part;
        let end = self.shape.frames[slot];
        if !end.exposed || !end.shell() || first.drive != Vec3::ZERO {
            return;
        }
        let pose = self.pose(slot);
        let axis = pose.direction(end.axis);
        let speed = -motion.vel.dot(axis);
        if speed <= super::HULL_CUSHION || first.normal.dot(axis) < 0.995 {
            return;
        }
        let origin = pose.point(end.center);
        let lip = self.shape.depth(slot) - 0.5 * f64::from(end.kind.spec().height);
        if self.points.iter().any(|p| {
            p.part != slot
                || p.normal.dot(axis) < 0.995
                || (center + p.arm - origin).dot(axis) > lip + 0.02
                || (speed + motion.at(p.arm, p.axis).dot(p.normal)).abs() > 0.15 * speed
        }) {
            return;
        }
        let mut stroke = (speed * super::super::CONTROL_DT * 0.5).max(0.04);
        let mut work = 0.;
        for f in self.column(slot) {
            let length = f64::from(f.kind.crush_depth());
            let step = (stroke / length).min(1. - state.used(f.id));
            work += step * f.capacity();
            stroke -= step * length;
            if stroke <= 1e-9 {
                break;
            }
        }
        if work <= 0. || stroke > 1e-9 {
            return;
        }
        let remaining = speed * speed - 2. * work * motion.inv_mass;
        let target = if remaining > super::HULL_CUSHION.powi(2) {
            -remaining.sqrt()
        } else {
            0.
        };
        for p in &mut self.points {
            p.rebound = target;
        }
    }

    fn column(&self, slot: usize) -> impl Iterator<Item = &Frame> {
        let end = self.shape.frames[slot];
        self.shape.frames[..=slot]
            .iter()
            .rev()
            .take_while(move |site| site.column == end.column && site.axis.dot(end.axis) >= 0.98)
            .filter(move |site| site.shell() && (site.tank() || self.damage[slot] < 100))
    }

    // Group coplanar supports before drawing down a finite reservoir.
    // Spending it in witness order on a level bell can put the entire
    // residual impulse on the last foot and tear off an otherwise sound joint.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn crush_ground(
        &self,
        mut loaded: u64,
        center: Vec3,
        (before, after): (&super::Motion, &super::Motion),
        scale: f64,
        state: &mut Crush,
        pulses: &mut [super::super::Impact],
        loads: &mut [super::Loads],
    ) -> bool {
        let mut changed = false;
        while loaded != 0 {
            let slot = loaded.trailing_zeros() as usize;
            loaded &= loaded - 1;
            let frame = self.shape.frames[slot];
            let pose = self.pose(slot);
            let axis = pose.direction(frame.axis);
            let origin = pose.point(frame.center);
            let lip = self.shape.depth(slot) - 0.5 * f64::from(frame.kind.spec().height);
            let mut amount = 0.;
            let mut budget = 0.;
            let mut load = super::Loads::default();
            for p in self.points.iter().filter(|p| p.part == slot && p.push > 0.) {
                let offset = center + p.arm - origin;
                let facing = p.normal.dot(axis);
                if facing < 0.75 || offset.dot(axis) > lip + 0.02 {
                    continue;
                }
                let (_, normal) = p.damaging_work(before, after);
                let mid = (before.at(p.arm, p.axis) + after.work_end(p.arm, p.axis)) * 0.5;
                let work = (-(p.normal * p.push + p.friction).dot(mid)).max(0.);
                amount += normal.min(work) * facing.min(1.).powi(2);
                budget += work;
                let force = axis * (facing * p.push);
                load.force = load.force + force;
                load.torque = load.torque + offset.cross(force);
            }
            if amount > 0. {
                let spent = self.absorb(slot, amount * scale, state);
                if spent > 0. {
                    changed = true;
                    let damp = 1. - (1. - spent / (budget * scale)).max(0.).sqrt();
                    loads[slot].force = loads[slot].force - load.force * damp;
                    loads[slot].torque = loads[slot].torque - load.torque * damp;
                    if let Some(pulse) = pulses.get_mut(slot) {
                        pulse.joules = (pulse.joules - spent).max(0.);
                    }
                }
            }
        }
        if changed {
            state.displace(&self.shape);
        }
        changed
    }

    // Material behind the point of impact folds only after the free end bottoms out.
    fn absorb(&self, slot: usize, budget: f64, state: &mut Crush) -> f64 {
        let mut left = budget;
        for site in self.column(slot) {
            left -= state.take(site.id, site.capacity(), left);
            if left <= 0. {
                break;
            }
        }
        budget - left
    }
}

impl Shape {
    pub(super) fn depth(&self, slot: usize) -> f64 {
        f64::from(self.depths.get(slot).copied().unwrap_or(0.))
    }

    pub(super) fn shorten(&mut self, state: &Crush, loss: &[f64]) {
        self.depths.clear();
        self.shifts.clear();
        self.depths
            .extend(self.frames.iter().map(|f| f.depth(state, loss[f.id])));
        if self.frames.iter().any(|f| state.shift(f.id) != Vec3::ZERO) {
            self.shifts
                .extend(self.frames.iter().map(|f| state.shift(f.id)));
        }
    }
}
