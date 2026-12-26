//! A ship in the flat fleet. While an inert hull samples the same orbit,
//! only its epoch, translational state and observations can change. Share
//! an identity between copies so a warm publication can skip the rest.
//! Never infer this from a slot, a timestamp or a partial state hash.
use super::*;
use std::{
    ops::{Deref, DerefMut},
    sync::Arc as Shared,
};

// Geometry is fixed for the lifetime of the copy identity. Every query
// still checks the current position and velocity against its own horizon.
#[derive(Debug)]
struct InertHull {
    bounds: TrackBounds,
    coast_radius: f64,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct Companion {
    ship: Flight,
    #[serde(skip)]
    coast_copy: Option<Shared<InertHull>>,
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

    pub(in crate::flight) fn quiet_in_vacuum(&self) -> bool {
        self.coast_copy.is_some() || self.ship.quiet_in_vacuum()
    }

    pub(super) fn passive_coast(&self, dt: f64) -> bool {
        if self.coast_copy.is_some() {
            self.ship.clear_of_switches(dt)
        } else {
            self.ship.passive_coast(dt)
        }
    }

    pub(in crate::flight) fn inert_radius(&self) -> Option<f64> {
        Some(self.coast_copy.as_ref()?.coast_radius)
    }

    pub(super) fn coast_radius_through(&self, dt: f64) -> Option<f64> {
        if let Some(radius) = self.inert_radius() {
            (self.arc().horizon(radius, 0.) >= dt).then_some(radius)
        } else {
            self.ship.coast_radius_through(dt)
        }
    }

    pub(super) fn inert_track(&self, id: usize, time: f64, dt: f64) -> Option<Track> {
        let bounds = &self.coast_copy.as_ref()?.bounds;
        Some(bounds.track(id, self.pos, self.vel, time, dt))
    }

    fn can_sample(&self, dt: f64) -> bool {
        if self.coast_copy.is_some() {
            dt > 0. && dt <= CONTROL_DT + 1e-9 && self.ship.clear_of_switches(dt)
        } else {
            self.ship.inert_companion(dt)
        }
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
        if warp.is_none() && self.can_sample(end - self.ship.time) && self.ship.sample_coast(end) {
            if self.coast_copy.is_none() {
                self.ship.ground.hulls[self.ship.stages.len() - 1].begin_motion();
                let view = self.ship.collider(0);
                if !view.rest && view.stationary.is_none() && view.thrust == 0. {
                    self.coast_copy = Some(Shared::new(InertHull {
                        bounds: TrackBounds::new(&view),
                        coast_radius: view.hull.coast_radius(view.props.center),
                    }));
                }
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
    fn t02_inert_bounds_recheck_the_orbit_at_each_epoch() {
        // Descend across the upper navigation threshold after three ticks.
        // Even on an unchanged hull, the previous horizon must expire.
        let mut full = Flight::try_new(&Craft::decode("KSP7 0 Ba").unwrap()).unwrap();
        full.orbit_test_at(Body::Moon);
        full.set_sas(false);
        let body = full.body;
        let center = body.center(0.);
        let floor = body
            .clear_radius(2_000.)
            .max(body.radius() + body.navball_altitudes().1);
        full.pos = center.r + Vec3::Y * (floor + 100. * CONTROL_DT * 3.5);
        full.vel = center.v - Vec3::Y * 100.;
        full.displace(Vec3::ZERO);
        let mut guest = Companion::from(full.clone());
        for i in 1..=4 {
            let end = i as f64 * CONTROL_DT;
            let dt = end - guest.time;
            assert_eq!(guest.can_sample(dt), full.inert_companion(dt));
            assert_eq!(guest.can_sample(dt), i == 2 || i == 3);
            if i >= 3 {
                let view = full.collider(0);
                for span in [dt, 0.5, 2., 120.] {
                    assert_eq!(
                        guest.inert_track(1, full.time, span),
                        Some(Track::new(1, &view, full.time, span))
                    );
                    assert_eq!(
                        guest.coast_radius_through(span),
                        full.coast_radius_through(span)
                    );
                    assert_eq!(guest.passive_coast(span), full.passive_coast(span));
                }
            }
            guest.advance_companion(end, None, false);
            full.advance_vehicle(end, None);
            assert!(bincode::serialize(&guest).unwrap() == bincode::serialize(&full).unwrap());
        }
        assert!(guest.inert_radius().is_none());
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
