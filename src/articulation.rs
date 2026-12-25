//! Change the stress-free frame of an output branch. Elastic deflections
//! stay small, even with a deployed boom or a fully reversed turntable.
use super::*;

impl Structure {
    /// Follow surviving seams, including struts and welds. A second path
    /// across the drive locks it instead of stretching a brace.
    pub(crate) fn branch(&self, row: usize, base: usize, head: usize) -> Option<Slots> {
        let stack = &self.stacks[row];
        let edge = stack.joints.iter().position(|j| {
            j.id < self.pose.len()
                && ((j.child == base && j.parent == head) || (j.parent == base && j.child == head))
                && self.damage[j.id] < 1.
        })?;
        let mut out = Slots::one(head);
        loop {
            let n = out.len();
            for (i, j) in stack.joints.iter().enumerate() {
                if i == edge || self.damage[j.id] >= 1. {
                    continue;
                }
                if out.contains(j.parent) {
                    out.insert(j.child);
                }
                if out.contains(j.child) {
                    out.insert(j.parent);
                }
            }
            if out.contains(base) {
                return None;
            }
            if n == out.len() {
                break;
            }
        }
        let mut ids = Slots::new();
        for slot in out.iter() {
            ids.insert(stack.members[slot].id);
        }
        Some(ids)
    }

    /// Refit every remaining staging row. A later cut can then transfer
    /// each member with its deployed mass centre and elastic state.
    pub(crate) fn reposition_branch(&mut self, ids: &Slots, step: PartPose) {
        if self.rig.is_empty() {
            self.rig.resize(self.pose.len(), PartPose::IDENTITY);
        }
        let rotate = |d: &mut Deflection| {
            d.translation = step.direction(d.translation);
            d.rotation = step.direction(d.rotation);
        };
        for id in ids.iter() {
            self.rig[id] = self.rig[id].then(step);
            rotate(&mut self.pose[id]);
            if let Some(d) = self.rates.get_mut(id) {
                rotate(d);
            }
        }
        let mut updated = Slots::new();
        for stack in std::sync::Arc::make_mut(&mut self.stacks) {
            if !stack.members.iter().any(|m| ids.contains(m.id)) {
                continue;
            }
            stack.dry = Moments::default();
            for m in &mut stack.members {
                if ids.contains(m.id) {
                    m.center = step.point(m.center);
                    m.own = step.turn_tensor(m.own);
                }
                stack.dry.add(m, m.dry);
            }
            stack.walls.move_branch(&stack.members, ids, step);
            for j in &mut stack.joints {
                let a = &stack.members[j.parent];
                let b = &stack.members[j.child];
                let on_a = ids.contains(a.id);
                let on_b = ids.contains(b.id);
                if !on_a && !on_b {
                    continue;
                }
                // A ball-mounted head turns about its own center. The
                // pedestal socket stays on the wall unless both sides move.
                if j.part == Part::Turret && on_a != on_b {
                    continue;
                }
                j.socket = step.point(j.socket);
                j.normal = step.direction(j.normal);
                if on_a && on_b {
                    j.flexibility.reorient(step);
                    j.shell.reorient(step);
                } else {
                    // An extended shaft changes the lever to the fixed half.
                    let section = Section::shell(j.limits.lever, 1.);
                    j.shell = Compliance::beam(j.socket - a.center, section)
                        + Compliance::beam(j.socket - b.center, section);
                    j.flexibility = j.shell + Compliance::socket(j.normal, j.limits.lever);
                }
                if updated.insert(j.id) {
                    rotate(&mut self.history[j.id].seam);
                    rotate(&mut self.history[j.id].wall);
                }
            }
            stack.refit();
        }
        self.scratch.resize(
            Self::workspace(&self.stacks, self.damage.len(), self.pose.len()),
            0.,
        );
    }
}
