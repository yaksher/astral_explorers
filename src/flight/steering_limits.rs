//! In-flight steering settings follow the original physical copy, including
//! when a cut changes the slot or a fracture rebuilds the whole airframe.
use super::*;
use crate::airframe::SteeringLimits;

impl Flight {
    pub(super) fn gimbal_limit(&self, slot: usize) -> Option<u8> {
        let part = self.display_group().instances.get(slot)?;
        if part.part.spec().gimbal_degrees <= 0.
            || self.status != Status::Pad && self.jammed(slot)
            || self.overheated(slot)
            || self
                .impact_damage()
                .get(slot)
                .is_some_and(|&loss| loss >= 100)
        {
            return None;
        }
        Some(
            self.steering_limits
                .get(self.hardware_id(slot))
                .and_then(|l| l.gimbal)
                .unwrap_or(part.gimbal_limit),
        )
    }

    pub(super) fn authority_limit(&self, slot: usize) -> Option<u8> {
        let part = self.display_group().instances.get(slot)?;
        let fins = part.part.spec().fins
            && part.column == 0
            && part.exposed
            && (self.status == Status::Pad || self.has_fins());
        if !(fins || part.movable_panel()) || self.overheated(slot) {
            return None;
        }
        Some(
            self.steering_limits
                .get(self.hardware_id(slot))
                .and_then(|l| l.authority)
                .unwrap_or(100),
        )
    }

    fn steering_limits_mut(&mut self, slot: usize) -> &mut SteeringLimits {
        let id = self.hardware_id(slot);
        if self.steering_limits.len() <= id {
            self.steering_limits
                .resize(id + 1, SteeringLimits::default());
        }
        &mut self.steering_limits[id]
    }

    pub(super) fn set_gimbal_limit(&mut self, slot: usize, percent: u8) -> bool {
        if percent > 100 || self.gimbal_limit(slot).is_none() {
            return false;
        }
        self.steering_limits_mut(slot).gimbal = Some(percent);
        self.refresh_steering_limits();
        true
    }

    pub(super) fn set_authority_limit(&mut self, slot: usize, percent: u8) -> bool {
        if percent > 100 || self.authority_limit(slot).is_none() {
            return false;
        }
        self.steering_limits_mut(slot).authority = Some(percent);
        self.refresh_steering_limits();
        true
    }

    pub(super) fn refresh_steering_limits(&mut self) {
        if self.steering_limits.is_empty() {
            return;
        }
        // The first flight row can differ from the displayed pad assembly.
        let row = self.stages.len() - 1;
        let hull = &self.ground.hulls[row];
        self.airframe.set_steering_limits(row, |slot| {
            self.steering_limits
                .get(hull.id(slot))
                .copied()
                .unwrap_or_default()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gimbal_limit_can_unlock_a_zero_cone_and_recenter_at_normal_speed() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::Main, 1).unwrap();
        let mut config = craft.config(1).unwrap();
        config.gimbal_limit = 0;
        craft.set_config(1, config).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        assert_eq!(f.gimbal_limit(1), Some(0));
        assert!(!f.set_gimbal_limit(0, 50));
        assert!(!f.set_authority_limit(1, 50));
        assert!(!f.set_gimbal_limit(1, 101));
        assert!(f.set_gimbal_limit(1, 60));
        f.orbit_test();
        f.set_sas(false);
        f.set_throttle(1.);
        f.steer(1., 1., 0.);
        f.step(2. * CONTROL_DT);
        let angle = |f: &Flight| f.gimbal_reading(1).unwrap().angle.to_degrees();
        assert!((angle(&f) - 3.).abs() < 1e-6);
        assert!(f.set_gimbal_limit(1, 0));
        assert!((angle(&f) - 3.).abs() < 1e-6);
        f.step(CONTROL_DT);
        assert!((angle(&f) - 1.).abs() < 1e-6);
        f.step(CONTROL_DT);
        assert!(f.gimbal_axes().is_empty());
        assert_eq!(craft.config(1).unwrap().gimbal_limit, 0);
    }

    #[test]
    fn steering_limits_follow_individual_copies_through_a_cut_and_restore() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        let slot = |f: &Flight, part| {
            f.display_group()
                .instances
                .iter()
                .position(|p| p.part == part)
                .unwrap()
        };
        let motor = slot(&f, Part::Main);
        let fin = f.control_surfaces().next().unwrap().slot;
        let id = f.part_id(fin);
        let fixed = f
            .display_group()
            .instances
            .iter()
            .position(|part| part.wing.is_some() && !part.movable_panel())
            .unwrap();
        assert!(!f.set_authority_limit(fixed, 50));
        assert!(!f.set_authority_limit(fin, 101));
        assert!(f.set_authority_limit(fin, 0));
        assert!(f.set_gimbal_limit(motor, 30));
        f.orbit_test();
        f.set_sas(false);
        f.set_throttle(1.);
        f.steer(1., 0., 0.);
        f.step(CONTROL_DT);
        let mut loaded: Flight = bincode::deserialize(&bincode::serialize(&f).unwrap()).unwrap();
        for ship in [&mut f, &mut loaded] {
            for _ in 0..2 {
                ship.step(CONTROL_DT);
                let motor = slot(ship, Part::Main);
                assert_eq!(ship.gimbal_limit(motor), Some(30));
                assert!(
                    (ship.gimbal_reading(motor).unwrap().angle.to_degrees() - 1.5).abs() < 1e-5
                );
                let mut free = 0;
                for panel in ship.control_surfaces() {
                    if ship.part_id(panel.slot) == id {
                        assert_eq!(ship.authority_limit(panel.slot), Some(0));
                        assert_eq!(panel.angle, 0.);
                    } else {
                        assert_eq!(ship.authority_limit(panel.slot), Some(100));
                        assert!(panel.angle.abs() > 0.);
                        free += 1;
                    }
                }
                assert_eq!(free, 3);
                assert!(ship.stage());
            }
        }
        assert!(bincode::serialize(&loaded).unwrap() == bincode::serialize(&f).unwrap());
    }

    #[test]
    fn authority_limit_scales_aileron_and_integral_fin_targets() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::TestFinnedEngine, 1).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        f.set_sas(false);
        assert!(f.set_authority_limit(1, 20));
        f.steer(0., 0., 1.);
        f.step(CONTROL_DT);
        assert!(
            f.fin_angles()
                .iter()
                .all(|a| (a.to_degrees().abs() - 3.).abs() < 1e-4)
        );

        let craft = Craft::decode(include_str!("../../examples/aileron-jet.craft")).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        f.set_sas(false);
        let first = f.control_surfaces().find(|p| p.aileron).unwrap().slot;
        assert!(f.set_authority_limit(first, 25));
        f.steer(0., 0., 1.);
        f.step(3. * CONTROL_DT);
        for panel in f.control_surfaces().filter(|p| p.aileron) {
            let expected = if panel.slot == first { 3.75 } else { 15. };
            assert!((panel.angle.to_degrees().abs() - expected).abs() < 1e-6);
        }
    }
}
