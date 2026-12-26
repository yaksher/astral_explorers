//! A ship in the flat fleet. While an inert hull samples the same orbit,
//! only its epoch, translational state and observations can change. Share
//! an identity between copies so a warm publication can skip the rest.
//! Never infer this from a slot, a timestamp or a partial state hash.
use super::*;
use std::{
    ops::{Deref, DerefMut},
    sync::Arc as Shared,
};

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct Companion {
    ship: Flight,
    #[serde(skip)]
    coast_copy: Option<Shared<()>>,
}

impl From<Flight> for Companion {
    fn from(ship: Flight) -> Self {
        Self {
            ship,
            coast_copy: None,
        }
    }
}

impl Deref for Companion {
    type Target = Flight;

    fn deref(&self) -> &Flight {
        &self.ship
    }
}

impl DerefMut for Companion {
    fn deref_mut(&mut self) -> &mut Flight {
        // All general-purpose writes, including controls, contacts and
        // changing the pilot, end this run of equivalent hulls.
        self.coast_copy = None;
        &mut self.ship
    }
}

impl Clone for Companion {
    fn clone(&self) -> Self {
        Self {
            ship: self.ship.clone(),
            coast_copy: self.coast_copy.clone(),
        }
    }

    fn clone_from(&mut self, from: &Self) {
        if let (Some(a), Some(b)) = (&self.coast_copy, &from.coast_copy)
            && Shared::ptr_eq(a, b)
        {
            self.ship.time = from.ship.time;
            self.ship.pos = from.ship.pos;
            self.ship.vel = from.ship.vel;
            self.ship.feedback.clone_from(&from.ship.feedback);
        } else {
            self.ship.clone_from(&from.ship);
            self.coast_copy.clone_from(&from.coast_copy);
        }
    }
}

impl Companion {
    pub(in crate::flight) fn into_ship(self) -> Flight {
        self.ship
    }

    pub(in crate::flight) fn observations(&mut self) -> &mut feedback::History {
        &mut self.ship.feedback
    }

    pub(super) fn sample_coast(&mut self, end: f64) -> bool {
        self.ship.sample_coast(end)
    }

    pub(in crate::flight) fn advance_companion(
        &mut self,
        end: f64,
        warp: Option<usize>,
        sweep: bool,
    ) {
        if warp.is_none()
            && self.ship.inert_companion(end - self.ship.time)
            && self.ship.sample_coast(end)
        {
            if self.coast_copy.is_none() {
                self.ship.ground.hulls[self.ship.stages.len() - 1].begin_motion();
                self.coast_copy = Some(Shared::new(()));
            }
            return;
        }
        if sweep {
            let mut stop = end;
            self.advance_loaded(VehicleStep::Sweep(&mut stop), warp);
        } else {
            self.advance_vehicle(end, warp);
        }
    }

    pub(super) fn advance_quiet(&mut self, end: f64, sweep: bool) {
        self.advance_companion(end, None, sweep);
        assert_eq!(self.time, end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fleet() -> Flight {
        let mut f = Flight::formation(&Craft::decode("KSP7 0 Ba").unwrap(), Site::Orbit).unwrap();
        f.set_sas(false);
        for z in [-100., 300.] {
            let mut ship = f.clone_vehicle();
            ship.displace(Vec3::Z * z);
            f.companions.push(ship.into());
        }
        for i in 1..=3 {
            f.step_to(i as f64 * CONTROL_DT);
        }
        assert!(f.companions.iter().all(|s| s.coast_copy.is_some()));
        f
    }

    fn publish(view: &mut Flight, f: &Flight) {
        view.clone_from(f);
        assert_eq!(view.companions.len(), f.companions.len());
        for (a, b) in view.ships().zip(f.ships()) {
            assert!(bincode::serialize(a).unwrap() == bincode::serialize(b).unwrap());
        }
    }

    #[test]
    fn t04_publish_inert_motion_and_events_across_skipped_frames() {
        let mut f = fleet();
        let mut view = f.clone();
        let identity = view.companions[0].coast_copy.clone().unwrap();
        f.feedback.share(
            &mut f.companions,
            &[1],
            feedback::Event {
                id: 0,
                time: f.time,
                pos: f.pos,
                vel: f.vel,
                cockpit: false,
                radius: 1.,
                cue: feedback::Cue::Fracture,
            },
        );
        for i in 4..=9 {
            f.step_to(i as f64 * CONTROL_DT);
        }
        assert!(Shared::ptr_eq(
            &identity,
            f.companions[0].coast_copy.as_ref().unwrap()
        ));
        assert_eq!(f.companions[0].events().len(), 1);
        assert!(view.companions[0].events().is_empty());
        publish(&mut view, &f);
        assert!(view.companions[0].events()[0].cockpit);
        assert!(!view.companions[1].events()[0].cockpit);
        // Observations can also disappear while the hull stays inert.
        for i in 10..=200 {
            f.step_to(i as f64 * CONTROL_DT);
        }
        assert!(f.companions[0].events().is_empty());
        assert!(Shared::ptr_eq(
            &identity,
            f.companions[0].coast_copy.as_ref().unwrap()
        ));
        publish(&mut view, &f);
    }

    #[test]
    fn t04_publish_inert_fleet_after_a_cold_checkpoint() {
        use crate::pilot::Run;
        let mut warm = Run::new(fleet());
        let mut view = warm.clone();
        let bytes = bincode::serialize(&warm).unwrap();
        let mut cold: Run = bincode::deserialize(&bytes).unwrap();
        assert!(cold.sim.companions.iter().all(|s| s.coast_copy.is_none()));
        for i in 4..=10 {
            let end = i as f64 * CONTROL_DT;
            warm.sim.step_to(end);
            cold.sim.step_to(end);
            view.clone_from(&cold);
            assert!(bincode::serialize(&view).unwrap() == bincode::serialize(&warm).unwrap());
        }
        assert!(cold.sim.companions.iter().all(|s| s.coast_copy.is_some()));
    }

    #[test]
    fn t04_inert_copy_invalidates_on_either_side_and_roster_changes() {
        let mut f = fleet();
        let mut view = f.clone();
        let bytes = bincode::serialize(&f.companions[0]).unwrap();
        assert!(bytes == bincode::serialize(&*f.companions[0]).unwrap());
        f.companions.swap(0, 1);
        publish(&mut view, &f);
        view.companions[0].attitude.momentum = Vec3::X;
        assert!(view.companions[0].coast_copy.is_none());
        publish(&mut view, &f);
        f.ship_mut(1).unwrap().set_sas(true);
        assert!(f.companions[0].coast_copy.is_none());
        f.step_to(f.time + CONTROL_DT);
        publish(&mut view, &f);
        f.focus_ship(1).unwrap();
        publish(&mut view, &f);
        f.remove_ship(1).unwrap();
        publish(&mut view, &f);
    }
}
