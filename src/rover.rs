//! Powered treads on normal flight hulls. The driver commands a planar
//! twist. Each steerable wheel follows the tangent at its own axle, up
//! to that hub's speed, torque, electrical and ground traction limits.
use super::{Electricity, Flight, Status};

/// Axle work in joules per kJ of electrical draw.
pub(super) const WORK_PER_KJ: f64 = 700.;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Hub {
    pub speed: f64,
    pub impulse: f64,
}

pub(super) struct Drive {
    pub input: [i8; 2],
    pub hubs: Vec<Hub>,
    pub bus: Electricity,
}

impl Flight {
    pub fn has_wheel_drive(&self) -> bool {
        self.display_group()
            .instances
            .iter()
            .enumerate()
            .any(|(i, v)| {
                if v.part.spec().hub_nm == 0. {
                    return false;
                }
                let id = self.hardware_id(i);
                self.ground.loss[id] < 1. && !self.thermal.failed().contains(id)
            })
    }

    /// Last accepted [steering, travel] command, including replay and LAN.
    pub fn wheel_drive_input(&self) -> [i8; 2] {
        self.rover
    }

    pub fn uses_translation_keys(&self) -> bool {
        self.has_rcs() || self.has_wheel_drive()
    }

    /// A positive turn steers to the right and positive travel goes
    /// towards the nose. Releasing both keys sets the parking brakes.
    pub(crate) fn drive_wheels(&mut self, input: [i8; 2]) {
        self.rover = [0; 2];
        if input == [0; 2]
            || self.rcs()
            || !matches!(self.status, Status::Flying | Status::Landed)
            || !self.has_wheel_drive()
            || !self.has_control()
            || self.blacked_out()
            || self.dock_passenger()
        {
            return;
        }
        self.wake();
        self.rover = input;
    }

    /// Called after the normal bus loads and robot joints have been paid.
    /// Reserve the worst-case shaft work once per hub. The accepted solve
    /// will debit only positive work and rolling losses, without regeneration.
    pub(super) fn rover_drive(&self, dt: f64) -> Option<Drive> {
        if self.rover == [0; 2] || self.status != Status::Flying || dt <= 0. {
            return None;
        }
        let bus = self.electricity();
        if bus.charge == 0.
            || !bus.control
            || self.blacked_out()
            || self.rcs()
            || self.dock_passenger()
        {
            return None;
        }
        let mut peak = 0.;
        let mut hubs = Vec::with_capacity(self.display_group().instances.len());
        for (slot, v) in self.display_group().instances.iter().enumerate() {
            let id = self.hardware_id(slot);
            let spec = v.part.spec();
            let mut hub = Hub::default();
            if spec.hub_nm > 0. && !self.thermal.failed().contains(id) {
                hub.speed = spec.hub_speed;
                let health = (1. - self.ground.loss[id]).clamp(0., 1.);
                hub.impulse = 2. * spec.hub_nm * health * dt / f64::from(spec.height);
                peak += hub.impulse * hub.speed;
            }
            hubs.push(hub);
        }
        if peak == 0. {
            return None;
        }
        let scale = (WORK_PER_KJ * bus.charge / peak).min(1.);
        for h in &mut hubs {
            h.impulse *= scale;
        }
        Some(Drive {
            input: self.rover,
            hubs,
            bus,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Craft;

    #[test]
    fn perseverance_draws_from_the_live_hull_and_stops_on_blackout() {
        let c = Craft::decode(
            "KSP8 0 ~026Ca~02EFa~026Ca 1,150,31,m2,0,0,~02DBa 1,150,-31,m2,0,0,~02DBa",
        )
        .unwrap();
        let mut f = Flight::runway(&c).unwrap();
        let mut parked = f.clone();
        for _ in 0..180 {
            f.drive_wheels([0, 1]);
            f.step(1. / 60.);
            parked.step(1. / 60.);
        }
        assert!((f.horizontal_speed() - 152. / 3600.).abs() < 0.0001);
        let used = parked.electricity().charge - f.electricity().charge;
        assert!((0.01..0.4).contains(&used), "wheel work {used} kJ");
        assert_eq!(f.part_charge(0), f.part_charge(2));
        f.bus.drain_test();
        for _ in 0..60 {
            f.drive_wheels([0, 1]);
            f.step(1. / 60.);
        }
        assert!(!f.has_control());
        assert_eq!(f.wheel_drive_input(), [0; 2]);
        assert_eq!(f.electricity().charge, 0.);
        assert_eq!(f.status, Status::Landed);
        assert!(f.horizontal_speed() < 1e-6);
    }
}
