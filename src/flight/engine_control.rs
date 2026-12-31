//! Manual engine commands address the installed copy in the current hull.
//! The feed scheduler remains the source of both real and forecast output.
use super::{Flight, Stage, Status};
use crate::craft::{EngineRole, routing::EngineControls};

impl Stage {
    pub fn remaining_fraction(&self) -> f64 {
        self.fuel_fraction(self.capacity)
    }
}

impl Flight {
    pub(super) fn engine_controls(&self, slot: usize) -> Option<EngineControls> {
        let id = self.part_id(slot)?;
        if self.status != Status::Pad && self.jammed(slot) {
            return None;
        }
        // Even when the pad and first row share their geometry, the first
        // row's ignition has not happened yet.
        let row = if self.status == Status::Pad {
            self.stages.len()
        } else {
            self.stages.len() - 1
        };
        let mut controls = self.layout.routing.engine_controls(id, row)?;
        controls.switchable &= self.display_group().instances[slot].exposed;
        Some(controls)
    }

    pub(super) fn set_engine_active(&mut self, slot: usize, active: bool) -> bool {
        if self.status == Status::Pad
            || !self
                .engine_controls(slot)
                .is_some_and(|c| c.switchable && c.active != active)
        {
            return false;
        }
        let id = self.hardware_id(slot);
        self.layout
            .routing
            .set_engine_active(id, self.stages.len() - 1, active);
        self.refresh_engines();
        self.prune_stages();
        true
    }

    pub(super) fn set_thrust_limit(&mut self, slot: usize, limit: u8) -> bool {
        let Some(old) = self.engine_controls(slot).and_then(|c| c.thrust_limit) else {
            return false;
        };
        if limit > 100 || old == limit {
            return false;
        }
        let id = self.hardware_id(slot);
        self.layout.routing.set_thrust_limit(id, limit);
        self.refresh_engines();
        true
    }

    pub(super) fn set_engine_role(&mut self, slot: usize, role: EngineRole) -> bool {
        if self
            .engine_controls(slot)
            .and_then(|c| c.thrust_limit)
            .is_none()
        {
            return false;
        }
        let id = self.hardware_id(slot);
        if !self.layout.routing.set_engine_role(id, role) {
            return false;
        }
        self.reaction.invalidate();
        self.refresh_engines();
        if !self.has_rcs() {
            self.set_rcs(false);
        }
        true
    }

    pub(super) fn set_flow_priority(&mut self, slot: usize, priority: i8) -> bool {
        let Some(id) = self.part_id(slot) else {
            return false;
        };
        // The next debit and every forecast rebuild the priority pools.
        // No valve or amount changes at this boundary.
        self.layout.routing.set_flow_priority(id, priority)
    }

    fn refresh_engines(&mut self) {
        for (row, stage) in self.stages.iter_mut().enumerate() {
            self.layout.routing.update(row, stage);
            // Early ignition can make fuel available to a previously
            // unpowered row. Keep the displayed fraction bounded.
            stage.capacity = stage.capacity.max(stage.fuel);
            self.airframe.set_outputs(row, &stage.outputs);
        }
        self.refresh_valves();
        if self.status == Status::Landed && (self.thrust() > 0. || self.air_starting()) {
            self.wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::{Craft, Part},
        flight::Vec3,
    };

    #[test]
    fn spool_flameout_cutoff_and_warm_relight_follow_only_committed_time() {
        let mut craft = Craft::empty();
        for part in [Part::WrenProp, Part::WrenCabin, Part::Fuselage] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        assert_eq!(f.engine_output(0), 0.);
        assert!(!f.under_thrust() && !f.controls_idle());
        assert_eq!(f.time_warp_limit().0, 1.);
        f.step(0.5);
        let running = f.engine_output(0);
        assert!(running > 0. && f.under_thrust());
        f.set_throttle(0.1);
        assert_eq!(f.engine_output(0), running);
        f.step(0.2);
        let reducing = f.engine_output(0);
        assert!(reducing < running && reducing > 0.);
        let wet = f.propellants(2);
        let speed = f.propeller_hz(0).unwrap();
        f.set_throttle(0.);
        assert_eq!(f.engine_output(0), 0.);
        f.step(0.05);
        assert_eq!(f.propellants(2), wet);
        assert!(f.propeller_hz(0).unwrap() < speed);
        f.set_throttle(1.);
        let relit = f.engine_output(0);
        assert!(relit > 0. && relit < reducing);
        assert!(f.set_engine_active(0, false));
        f.step(0.1);
        assert_eq!(f.engine_output(0), 0.);
        assert_eq!(f.propellants(2), wet);
        assert!(f.set_engine_active(0, true));
        assert!(f.engine_output(0) > 0. && f.engine_output(0) < relit);
        f.step(0.1);
        assert!(f.propellants(2).unwrap()[0] < wet.unwrap()[0]);
        assert!(f.set_thrust_limit(0, 0));
        assert_eq!(f.engine_output(0), 0.);
        let wet = f.propellants(2);
        f.step(0.5);
        assert_eq!(f.propellants(2), wet);
    }

    #[test]
    fn liquid_limits_restart_from_zero_and_draw_in_priority_order() {
        let mut craft = Craft::decode("KSP7 0 AaBaBaDa").unwrap();
        let mut config = craft.config(3).unwrap();
        config.limit = 0;
        craft.set_config(3, config).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        assert!(!f.engine_controls(3).unwrap().active);
        assert!(!f.set_thrust_limit(1, 50));
        assert!(!f.set_thrust_limit(3, 101));
        assert!(!f.set_flow_priority(3, 1));
        assert!(!f.set_flow_priority(1, -11));
        assert!(f.set_flow_priority(1, 10));
        f.launch();
        assert!(f.engine_controls(3).unwrap().active);
        assert_eq!(f.engine_output(3), 0.);
        let original_mass = f.mass();
        let first = f.propellants(1).unwrap();
        let second = f.propellants(2).unwrap();
        assert!(f.set_thrust_limit(3, 100));
        let full_time = f.burn_time(10.).unwrap();
        assert!(f.set_thrust_limit(3, 25));
        assert_eq!(f.burn_time(10.), Some(full_time * 4.));
        assert_eq!(
            f.engine_output(3),
            Part::Engine.spec().thrust_at_pressure(1.) * 0.25
        );
        assert_eq!(f.mass(), original_mass);
        assert_eq!(f.fuel_fraction(), 1.);
        f.step(0.1);
        assert!(f.propellants(1).unwrap()[0] < first[0]);
        assert_eq!(f.propellants(2).unwrap(), second);
        let remaining = f.propellants(1);
        assert!(f.set_flow_priority(1, -10));
        f.step(0.1);
        assert_eq!(f.propellants(1), remaining);
        assert!(f.propellants(2).unwrap()[0] < second[0]);
        let mass = f.mass();
        assert!(f.set_engine_active(3, false));
        assert_eq!(f.delta_v(), 0.);
        f.step(0.1);
        assert_eq!(f.mass(), mass);
        assert_eq!(f.throttle, 1.);
        assert!(f.set_engine_active(3, true));
        assert_eq!(f.engine_controls(3).unwrap().thrust_limit, Some(25));
        assert!(f.set_thrust_limit(3, 0));
        f.step(0.1);
        assert_eq!(f.throttle, 1.);
        assert_eq!(f.engine_output(3), 0.);
        assert!(f.set_thrust_limit(3, 100));
        assert!(f.engine_output(3) > 0.);
    }

    #[test]
    fn early_ignition_controls_one_copy_and_consumes_its_stage_action() {
        let craft = Craft::direct_boosters()
            .insert_stage(2)
            .unwrap()
            .assign_stage(7, 2)
            .unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        assert_eq!(f.stages().len(), 3);
        assert!(!f.set_engine_active(3, true)); // shrouded
        assert!(!f.set_thrust_limit(8, 50));
        assert!(!f.set_engine_role(8, EngineRole::Shared));
        assert!(!f.set_flow_priority(8, 1));
        assert!(f.set_engine_active(8, true));
        assert!(f.engine_output(8) > 0.);
        assert_eq!(f.engine_output(9), 0.);
        assert!(!f.set_engine_active(8, false));
        assert_eq!(f.stages().len(), 3);
        assert!(f.set_engine_active(9, true));
        assert_eq!(f.stages().len(), 2);
        assert!(f.engine_output(8) > 0. && f.engine_output(9) > 0.);
        assert!(f.stage());
        assert_eq!(f.stages().len(), 1);
        assert_eq!(f.debris().len(), 1);
    }

    #[test]
    fn liquid_copy_shutdown_survives_its_siblings_ignition() {
        let craft = Craft::decode("KSP7 0 Fa 0,90,0,2,0,0,BaDa").unwrap();
        let mut f = Flight::try_new(&craft.insert_stage(1).unwrap()).unwrap();
        f.orbit_test();
        f.set_throttle(1.);
        assert!(f.set_engine_active(2, true));
        assert!(f.set_thrust_limit(2, 35));
        let full = Part::Engine.spec().thrust;
        assert_eq!(f.engine_output(2), full * 0.35);
        assert_eq!(f.engine_output(4), 0.);
        assert!(f.set_engine_active(2, false));
        assert!(f.stage());
        assert_eq!(f.engine_output(2), 0.);
        assert_eq!(f.engine_output(4), full);
        assert!(f.set_engine_active(2, true));
        assert_eq!(f.engine_output(2), full * 0.35);
        let burned = f
            .thermal
            .advance(&f.stages, 0., &[0., 0., 20e9, 0., 0.], 1.);
        f.apply_failures(&burned);
        assert!(!f.set_engine_active(2, true));
        assert!(!f.set_thrust_limit(2, 100));
        assert_eq!(f.engine_output(2), 0.);
        assert_eq!(f.engine_output(4), full);
    }

    #[test]
    fn exhaustion_still_cuts_throttle_and_prevents_restart() {
        let mut craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut config = craft.config(1).unwrap();
        config.fuel = 1;
        config.oxidizer = 1;
        craft.set_config(1, config).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        f.set_throttle(1.);
        assert!(f.set_thrust_limit(2, 50));
        f.step(5.);
        assert_eq!(f.throttle, 0.);
        assert_eq!(f.engine_output(2), 0.);
        assert!(f.set_engine_active(2, false));
        assert!(!f.set_engine_active(2, true));
    }

    #[test]
    fn switching_between_main_shared_and_reaction_rebuilds_valves() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaBaDa").unwrap()).unwrap();
        f.orbit_test();
        f.set_throttle(1.);
        assert!(f.set_engine_role(2, EngineRole::Reaction));
        assert!(f.has_rcs());
        assert_eq!(f.engine_output(2), 0.);
        assert_eq!(f.delta_v(), 0.);
        f.set_rcs(true);
        f.translate(Vec3::Y);
        f.step(0.02);
        assert!(f.jet_controlled(2) && f.engine_output(2) > 0.);
        assert!(f.set_engine_active(2, false));
        assert_eq!(f.engine_output(2), 0.);
        assert!(f.set_engine_active(2, true));
        assert!(f.set_engine_role(2, EngineRole::Shared));
        assert!(f.set_thrust_limit(2, 33));
        assert!(f.rcs() && f.delta_v() > 0.);
        f.step(0.02);
        let full = Part::Engine.spec().thrust * 0.33;
        assert!((f.engine_output(2) - full).abs() < 1e-8);
        assert!(f.set_engine_role(2, EngineRole::Main));
        assert!(!f.has_rcs() && !f.rcs() && !f.jet_controlled(2));
        assert!((f.engine_output(2) - full).abs() < 1e-8);
    }

    #[test]
    fn ion_shutdown_keeps_xenon_and_disallows_liquid_controls() {
        let c = Craft::decode("KSP15 0 ~02EEa~02AAa[0.6:0.6:1:M]~02FDa").unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        f.set_throttle(1.);
        assert!(!f.set_thrust_limit(2, 50));
        assert!(!f.set_engine_role(2, EngineRole::Shared));
        assert!(!f.set_flow_priority(2, 1));
        assert!(f.set_engine_active(2, false));
        let inventory = f.propellants(2);
        f.step(0.1);
        assert_eq!(f.propellants(2), inventory);
        assert!(f.electricity().demand < 0.1);
        assert!(f.set_engine_active(2, true));
        assert!(f.engine_output(2) > 0.);
    }
}
