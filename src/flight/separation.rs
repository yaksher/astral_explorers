//! An inspector release opens one physical fitting without firing the
//! other actions assigned to its staging row.
use super::{Flight, Slots, Status};
use crate::craft::structure::Release;

impl Flight {
    fn part_release(&self, slot: usize) -> Option<(Release, usize)> {
        let parts = &self.display_group().instances;
        let part = parts.get(slot)?.part;
        if !(part.separator() || part.rail())
            || self.docked()
            || !self.has_control()
            || self.overheated(slot)
            || self.impact_damage().get(slot) == Some(&100)
        {
            return None;
        }
        let (cuts, host) = self.structure.manual_release(self.physical_row(), slot)?;
        // Just like a staged payload cut, an early release must not pull
        // a closed fairing through the payload it still encloses.
        if cuts
            .components()
            .iter()
            .any(|mask| mask.iter().any(|i| parts[i].fairing.is_some()))
        {
            return None;
        }
        Some((cuts, host))
    }

    pub(super) fn can_decouple(&self, slot: usize) -> bool {
        self.part_release(slot).is_some()
    }

    pub(super) fn decouple(&mut self, slot: usize) -> bool {
        if !matches!(self.status, Status::Flying | Status::Landed) {
            return false;
        }
        let Some((cuts, host)) = self.part_release(slot) else {
            return false;
        };
        self.wake();
        let seated = self.grounded();
        let cut_throttle = self.display_group().instances[slot].part.separator()
            && self.stages.iter().any(|s| s.cut_throttle);
        let before = self.airframe.properties(&self.stages);
        let pending = self.pending_by_id();
        self.topology += 1;
        let retained = self.release_debris(&cuts, before);
        self.compact_release(&cuts, before, retained, &pending, seated);
        self.eject_from(&cuts, |_, old| (old == slot).then_some(host));
        if cut_throttle {
            self.throttle = 0.;
        }

        // A logical action can still belong to a surviving symmetry copy.
        // Keep any ignition paired with a now-consumed cut.
        let live: Slots = self
            .display_group()
            .instances
            .iter()
            .map(|v| v.index)
            .collect();
        for (group, stage) in std::sync::Arc::make_mut(&mut self.layout.groups)
            .iter_mut()
            .zip(&mut self.stages)
        {
            group.actions.retain(|&i| live.contains(i));
            group.parts.retain(|&i| live.contains(i));
            if group.count == 0 {
                for row in [&mut group.stage, stage] {
                    row.radial = false;
                    row.cut_throttle = false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Craft, Part};
    use crate::flight::PartAction;

    #[test]
    fn manual_pad_cut_does_not_trigger_other_launch_actions_or_retarget_a_retry() {
        // Put both rails and the main ignition on the launch row.
        let c = Craft::default().remove_stage(2).unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.set_throttle(0.4);
        assert!(f.command_part(8, PartAction::Decouple));
        assert_eq!(f.part_id(8), Some(10));
        assert!(!f.command_part(8, PartAction::Decouple));
        assert_eq!(f.debris().len(), 1);
        assert_eq!(f.debris()[0].engine_output(1), 0.);
        assert_eq!(f.engine_output(7), 0.);
        assert!(f.stage());
        assert_eq!(f.debris().len(), 2);
        assert!(f.engine_output(7) > 0.);
    }

    #[test]
    fn manual_radial_release_leaves_the_other_copy_on_its_row() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        assert!(f.can_decouple(8));
        f.orbit_test();
        f.set_throttle(0.4);
        let mass = f.mass();
        let revision = f.topology_revision();
        assert!(!f.decouple(usize::MAX));
        assert!(!f.decouple(7));
        assert!(f.decouple(8));
        assert_eq!(f.topology_revision(), revision + 1);
        assert_eq!(f.last_break, None);
        assert_eq!(f.parts_lost, 0);
        assert_eq!(f.throttle, 0.4);
        assert_eq!(f.stages().len(), 3);
        assert_eq!(f.part_id(8), Some(10));
        assert!(f.can_decouple(8));
        assert_eq!(f.debris().len(), 1);
        let released = &f.debris()[0];
        assert_eq!(released.instances().len(), 3);
        assert!(released.engine_output(1) > 0.);
        assert!((mass - f.mass() - released.mass()).abs() < 1e-7);
        assert!(f.stage());
        assert_eq!(f.debris().len(), 2);
        assert_eq!(f.debris()[1].instances().len(), 3);
        assert!(f.stage());
        assert_eq!(f.debris().len(), 3);
        assert!(!f.stage());
    }

    #[test]
    fn manual_inline_release_leaves_the_next_engine_waiting() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        f.set_throttle(0.4);
        let thrust = f.engine_output(7);
        assert!(thrust > 0.);
        assert!(f.decouple(4));
        // Both boosters are still on their rails on the single spent stage.
        assert_eq!(f.debris().len(), 1);
        assert_eq!(f.debris()[0].engine_output(3), thrust);
        assert_eq!(f.display_group().instances.len(), 4);
        assert!(f.display_group().instances[3].exposed);
        assert_eq!(f.throttle, 0.);
        assert_eq!(f.stages().len(), 2);
        assert_eq!(f.group(0).actions, [3]);
        f.set_throttle(0.5);
        assert_eq!(f.engine_output(3), 0.);
        assert!(f.stage());
        assert!(f.engine_output(3) > 0.);
        assert_eq!(f.debris().len(), 1);
        assert!(!f.stage());
    }

    #[test]
    fn manual_impactor_release_balances_recoil_and_prunes_the_spent_row() {
        let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
        let kite = Part::from_code(b'K'.into()).unwrap();
        craft.attach(kite, 1, 90, 0, 2).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        let before = f.vel;
        assert!(f.decouple(2));
        let shot = &f.debris()[0];
        assert!((shot.vel - f.vel).len() > 490.);
        assert!(((shot.vel - before) * shot.mass() + (f.vel - before) * f.mass()).len() < 1e-7);
        assert_eq!(f.stages().len(), 2);
        assert!(f.decouple(2));
        assert_eq!(f.stages().len(), 1);
        assert!(!f.stage());
        assert_eq!(f.debris().len(), 2);
    }

    #[test]
    fn manual_cut_releases_only_crossing_braces_and_respects_the_payload_shell() {
        let craft = Craft::decode(include_str!("../../examples/struts.craft")).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        assert_eq!(f.struts().count(), 4);
        assert!(f.decouple(4));
        assert_eq!(f.struts().count(), 2);
        assert!(f.stage());
        assert_eq!(f.struts().count(), 0);

        let craft = Craft::decode(include_str!("../../examples/payload-fairing.craft")).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        let revision = f.topology_revision();
        assert!(!f.can_decouple(3));
        assert!(!f.decouple(3));
        assert_eq!(f.topology_revision(), revision);
        assert!(f.jettison_fairing());
        assert!(f.decouple(3));
        assert_eq!(f.debris().len(), 1);
    }
}
