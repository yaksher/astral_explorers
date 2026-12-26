//! A ship in the flat fleet. While an idle hull samples the same orbit,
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
    // An unchanged hull may still have docking armed. Every change
    // to controls, equipment or topology drops the identity.
    warp_idle: bool,
    // A quiet tank can still be leaking after an earlier impact.
    sealed: bool,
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

impl Flight {
    /// Only the bystander's stores can be skipped. The pilot and
    /// every released body still need their own event queries.
    pub(in crate::flight) fn sealed_companion(&self, body: usize) -> bool {
        body > 0
            && body <= self.companions.len()
            && self.companions[body - 1]
                .coast_copy
                .as_ref()
                .is_some_and(|h| h.sealed)
    }

    // An assembled ship can carry batteries, engines and crew without
    // changing any of them. Only establish this after a full vehicle
    // step on the same conic. Charge and demand must stay constant
    // even through an eclipse, so exclude generators and solar panels.
    fn idle_after_step(&self, start: f64) -> bool {
        self.coast.is_some_and(|c| c.epoch < start)
            && self.display_group().instances.len() > 1
            && self.settled_companion()
            && self.no_coast_transients()
            && self.hold == Hold::Inertial
            && !self.autopilot
            && self.attitude.gimbals.is_empty()
            && self.airframe.parked_surfaces(self.stages.len() - 1)
            && !self.layout.routing.turbines
            && self.layout.routing.pressure_atm == 0.
            && self.main_thrust() == 0.
            && self.ground.pending.iter().all(|p| p.joules == 0.)
            && self.display_group().instances.iter().all(|p| {
                let s = p.part.spec();
                s.drain == 0. && s.solar == 0. && s.generator == 0.
            })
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
            self.ship.clear_of_switches(dt, 0.)
        } else {
            self.ship.passive_coast(dt)
        }
    }

    pub(in crate::flight) fn inert_radius(&self) -> Option<f64> {
        Some(self.coast_copy.as_ref()?.coast_radius)
    }

    pub(super) fn coast_radius_through(&self, dt: f64) -> Option<f64> {
        if let Some(radius) = self.inert_radius() {
            self.arc().clear_through(radius, 0., dt).then_some(radius)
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
            dt > 0. && dt <= CONTROL_DT + 1e-9 && self.ship.clear_of_switches(dt, 0.)
        } else {
            self.ship.inert_companion(dt)
        }
    }

    pub(super) fn sample_coast(&mut self, end: f64) -> bool {
        self.ship.sample_coast(end)
    }

    pub(super) fn inert_at_warp(&self, dt: f64, band: usize) -> bool {
        // Remembering the controls does not certify a warp rate. Always
        // check the current epoch against this band's clearance.
        let floor = self.body.time_warp_altitudes()[band];
        if let Some(hull) = &self.coast_copy {
            hull.warp_idle && dt > 0. && self.ship.clear_of_switches(dt, floor)
        } else {
            self.warp_controls_idle() && self.ship.inert_coast(dt, floor)
        }
    }

    // Called only after checking the full inert predicate or renewing
    // its horizon. A more general passive sweep cannot grant an identity.
    pub(super) fn sample_inert(&mut self, end: f64) -> bool {
        if !self.ship.sample_coast(end) {
            return false;
        }
        if self.coast_copy.is_none() {
            self.ship.ground.hulls[self.ship.stages.len() - 1].begin_motion();
            self.remember_coast();
        }
        true
    }

    fn remember_coast(&mut self) {
        let view = self.ship.collider(0);
        if !view.rest && view.stationary.is_none() && view.thrust == 0. {
            let coast_radius = view.hull.coast_radius(view.props.center);
            // clear_of_switches uses this much terrain clearance.
            if coast_radius <= 2_000. {
                // The warp check excludes open stores and timed charges.
                // An elapsed orbit alone cannot start a new leak.
                let warp_idle = self.warp_controls_idle();
                self.coast_copy = Some(Shared::new(InertHull {
                    bounds: TrackBounds::new(&view),
                    coast_radius,
                    warp_idle,
                    sealed: warp_idle && !self.leaking(),
                }));
            }
        }
    }

    pub(in crate::flight) fn advance_companion(
        &mut self,
        end: f64,
        warp: Option<usize>,
        sweep: bool,
        boundary: Option<&mut f64>,
    ) {
        let start = self.ship.time;
        let dt = end - start;
        let participant = boundary.is_some();
        let inert = match warp {
            None => self.can_sample(dt),
            // A bystander can keep its unchanged hull through a
            // speculative sweep. The ships being cast must still report
            // their first force change to the common endpoint.
            Some(band) => {
                !participant
                    && self.inert_at_warp(dt, band)
                    && self.coast_radius_through(dt).is_some()
            }
        };
        if inert && self.sample_inert(end) {
            return;
        }
        if sweep {
            let mut stop = end;
            self.advance_forces(VehicleStep::Sweep(&mut stop), warp, boundary.is_some());
            // A participant's force change ends this sweep. The outer
            // loop can then request the rest of the tick for every ship.
            if let Some(until) = boundary
                && stop < end
            {
                *until = stop;
            }
        } else {
            self.advance_vehicle(end, warp);
        }
        // A fresh or restored assembly can settle entirely at warp.
        // Require a complete accepted interval on a pre-existing orbit.
        // A cast participant may still have a force change to report.
        if end <= start
            || self.time != end
            || (warp.is_some() && participant)
            || !self.idle_after_step(start)
            || (warp.is_some() && !self.warp_controls_idle())
        {
            return;
        }
        self.remember_coast();
    }

    pub(super) fn advance_quiet(&mut self, end: f64, sweep: bool) {
        self.advance_companion(end, None, sweep, None);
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

    fn reload(f: &Flight) -> Flight {
        // Plain Flight serialization is per ship. Use the same flat
        // fleet and shared terrain envelope as a saved pilot session.
        use crate::pilot::Run;
        let bytes = bincode::serialize(&Run::new(f.clone())).unwrap();
        let restored: Run = bincode::deserialize(&bytes).unwrap();
        assert_eq!(restored.sim.companions.len(), f.companions.len());
        assert!(
            restored
                .sim
                .companions
                .iter()
                .all(|s| s.coast_copy.is_none())
        );
        assert!(bincode::serialize(&restored).unwrap() == bytes);
        restored.sim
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
            guest.advance_companion(end, None, false, None);
            full.advance_vehicle(end, None);
            assert!(bincode::serialize(&guest).unwrap() == bincode::serialize(&full).unwrap());
        }
        assert!(guest.inert_radius().is_none());
    }

    #[test]
    fn t04_idle_assembly_matches_every_epoch_and_wakes_on_steering() {
        let craft = Craft::decode("KSP7 0 AaLaBaDaEaIaFaHa").unwrap();
        let mut full = Flight::formation(&craft, Site::Orbit).unwrap();
        full.set_sas(false);
        full.set_rcs(false);
        assert!(full.electricity().charge > 0. && full.crew.pod.is_some());
        let mut guest = Companion::from(full.clone());
        let mut view = guest.clone();
        for i in 1..=36 {
            let end = i as f64 / 9600.;
            if i == 14 {
                guest = bincode::deserialize(&bincode::serialize(&guest).unwrap()).unwrap();
                assert!(guest.coast_copy.is_none());
            }
            if i == 30 {
                full.steer(1., 0., 0.);
                guest.steer(1., 0., 0.);
                assert!(guest.coast_copy.is_none());
            }
            if (3..30).contains(&i) && i != 14 {
                assert!(guest.can_sample(end - guest.time), "step {i}");
            }
            guest.advance_companion(end, None, i % 2 == 0, None);
            full.advance_vehicle(end, None);
            view.clone_from(&guest);
            let expected = bincode::serialize(&full).unwrap();
            assert!(bincode::serialize(&guest).unwrap() == expected, "step {i}");
            assert!(bincode::serialize(&view).unwrap() == expected, "copy {i}");
        }
        assert!(guest.coast_copy.is_none());
        assert!(guest.angular_momentum().len() > 0.);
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
    fn t04_idle_assembly_retains_its_state_at_warp() {
        let craft = Craft::decode("KSP7 0 AaLaBaDaEaIaFaHa").unwrap();
        for high in [false, true] {
            let mut full = Flight::formation(&craft, Site::Orbit).unwrap();
            full.set_sas(false);
            full.set_rcs(false);
            if high {
                full.pos = Vec3::Y * (EARTH_RADIUS + 1_200_000.);
                full.vel = Vec3::Z * (EARTH_MU / full.pos.len()).sqrt();
                full.displace(Vec3::ZERO);
            }
            let mut guest = Companion::from(full.clone());
            for _ in 0..3 {
                let end = full.time + CONTROL_DT;
                full.advance_vehicle(end, None);
                guest.advance_quiet(end, false);
            }
            assert!(guest.coast_copy.is_some());
            for dt in [CONTROL_DT, 1., 20., 60.] {
                let end = full.time + dt;
                // A low orbit is too close to the atmosphere for the
                // longest requests. Retain ordinary vehicle advancement.
                if !high && dt >= 20. {
                    assert!(!guest.inert_at_warp(dt, 0));
                    guest.advance_companion(end, Some(0), false, None);
                } else {
                    assert!(guest.inert_at_warp(dt, 0));
                    assert!(guest.sample_inert(end));
                }
                full.advance_vehicle(end, Some(0));
                assert_eq!(full.time, end);
                assert!(bincode::serialize(&guest).unwrap() == bincode::serialize(&full).unwrap());
            }
        }
    }

    #[test]
    fn t04_idle_assembly_warms_directly_at_warp_and_after_restore() {
        let craft = Craft::decode("KSP7 0 AaLaBaDaEaIaFaHa").unwrap();
        let mut full = Flight::formation(&craft, Site::Orbit).unwrap();
        full.set_sas(false);
        full.set_rcs(false);
        full.pos = Vec3::Y * (EARTH_RADIUS + 1_200_000.);
        full.vel = Vec3::Z * (EARTH_MU / full.pos.len()).sqrt();
        full.displace(Vec3::ZERO);
        let mut guest = Companion::from(full.clone());
        let mut view = guest.clone();
        for i in 1..=12 {
            if i == 5 {
                guest = bincode::deserialize(&bincode::serialize(&guest).unwrap()).unwrap();
                assert!(guest.coast_copy.is_none());
            }
            if i == 10 {
                full.steer(1., 0., 0.);
                guest.steer(1., 0., 0.);
                assert!(guest.coast_copy.is_none());
            }
            let end = full.time
                + if i == 10 {
                    CONTROL_DT
                } else {
                    20. * CONTROL_DT
                };
            guest.advance_companion(end, Some(0), false, None);
            full.advance_vehicle(end, Some(0));
            assert_eq!(
                guest.coast_copy.is_some(),
                (2..10).contains(&i),
                "request {i}"
            );
            view.clone_from(&guest);
            let expected = bincode::serialize(&full).unwrap();
            assert!(bincode::serialize(&guest).unwrap() == expected, "ship {i}");
            assert!(bincode::serialize(&view).unwrap() == expected, "view {i}");
        }
    }

    #[test]
    fn t04_idle_assembly_can_finish_warming_as_the_only_warp_leader() {
        let mut f = fleet();
        let craft = Craft::decode("KSP7 0 AaLaBaDaEaIaFaHa").unwrap();
        let mut full = Flight::formation(&craft, Site::Orbit).unwrap();
        full.set_sas(false);
        full.set_rcs(false);
        full.displace(Vec3::Z * 900.);
        full.terrain = f.terrain.clone();
        full.advance_vehicle(f.time, None);
        f.companions.push(full.clone().into());
        for i in 1..=4 {
            if i == 3 {
                f = reload(&f);
            }
            let before = f.companions[2].coast_copy.clone();
            let end = f.time + 20. * CONTROL_DT;
            assert!(f.coast_fleet(end, 0));
            full.advance_vehicle(end, Some(0));
            let guest = &f.companions[2];
            assert!(bincode::serialize(guest).unwrap() == bincode::serialize(&full).unwrap());
            let identity = guest.coast_copy.as_ref().unwrap();
            if let Some(before) = before {
                assert!(Shared::ptr_eq(identity, &before));
            }
        }
        let guest = &mut f.companions[2];
        let end = guest.time + CONTROL_DT;
        let mut until = end;
        guest.advance_companion(end, Some(0), true, Some(&mut until));
        assert!(guest.coast_copy.is_none());
        assert_eq!(until, end);
    }

    #[test]
    fn t04_idle_assembly_checks_electrical_parts_at_warp() {
        for code in ["KSP7 0 AaLaBa 2,90,0,1,0,0,Sa", "KSP7 0 AaLaNaBa"] {
            let craft = Craft::decode(code).unwrap();
            let mut full = Flight::formation(&craft, Site::Orbit).unwrap();
            full.set_sas(false);
            full.set_rcs(false);
            let mut guest = Companion::from(full.clone());
            for i in 1..=5 {
                let end = i as f64 / 3.;
                guest.advance_companion(end, Some(0), false, None);
                full.advance_vehicle(end, Some(0));
                assert!(guest.coast_copy.is_none());
                assert!(bincode::serialize(&guest).unwrap() == bincode::serialize(&full).unwrap());
            }
        }
    }

    #[test]
    fn t04_only_a_bystander_keeps_its_inert_hull_during_a_warp_sweep() {
        let mut f = fleet();
        let ship = &mut f.companions[0];
        let mut participant = ship.clone();
        let identity = ship.coast_copy.clone().unwrap();
        let end = ship.time + CONTROL_DT;
        let mut until = end;
        ship.advance_companion(end, Some(0), true, None);
        participant.advance_companion(end, Some(0), true, Some(&mut until));
        assert_eq!(until, end);
        assert_eq!(ship.time, end);
        assert!(Shared::ptr_eq(&identity, ship.coast_copy.as_ref().unwrap()));
        assert!(participant.coast_copy.is_none());
        assert!(bincode::serialize(&ship).unwrap() == bincode::serialize(&participant).unwrap());
    }

    #[test]
    fn t04_coasting_tank_reports_new_damage_and_debits_its_own_leak() {
        let mut f = fleet();
        assert!(!f.sealed_companion(0));
        assert!(f.sealed_companion(1) && f.sealed_companion(2));
        assert!(!f.leaking());
        f.companions[1]
            .thermal
            .seed(0, PartHeat::uniform(288., 0.5));
        assert!(f.sealed_companion(1) && !f.sealed_companion(2));
        let rate = f.leak_rate(2, 0);
        assert!(f.leaking() && rate > 0.);
        let intact = f.companions[0].mass();
        let before = f.companions[1].mass();
        f.step(CONTROL_DT);
        assert_eq!(f.companions[0].mass(), intact);
        assert!((before - f.companions[1].mass() - rate * CONTROL_DT).abs() < 1e-9);
        assert!(f.leaking() && !f.sealed_companion(2));

        // With the temperature back at equilibrium a damaged hull can
        // coast. Rebuilding its identity must still notice the leak.
        let mut guest = f.companions[1].clone();
        guest.advance_quiet(guest.time + CONTROL_DT, false);
        assert!(guest.leaking());
        assert!(!guest.coast_copy.as_ref().unwrap().sealed);
    }

    #[test]
    fn t04_cached_coasting_hull_still_obeys_docking_and_autopilot() {
        let mut f = Flight::formation(&Craft::decode("KSP7 0 Ba").unwrap(), Site::Orbit).unwrap();
        f.set_sas(false);
        f.add_ship(&Craft::docking_trainer(), Site::Orbit).unwrap();
        f.companions[0].set_sas(false);
        f.companions[0].set_rcs(false);
        assert!(f.companions[0].dock_command(DockState::Armed));
        for _ in 0..3 {
            f.step(CONTROL_DT);
        }
        let guest = &f.companions[0];
        assert!(!guest.coast_copy.as_ref().unwrap().warp_idle);
        assert_eq!(guest.time_warp_limit(), (1., "Docking"));
        for fleet in [&f, &reload(&f)] {
            for (band, &rate) in TIME_WARP_RATES.iter().enumerate() {
                assert_eq!(
                    fleet.below_warp_band(band),
                    fleet.ships().any(|s| rate > s.time_warp_limit().0)
                );
            }
            assert!(!fleet.companions[0].inert_at_warp(CONTROL_DT, 0));
        }
        // A command invalidates the cached controls as well as the hull.
        assert!(f.companions[0].dock_command(DockState::Closed));
        f.step(CONTROL_DT);
        assert!(f.companions[0].coast_copy.as_ref().unwrap().warp_idle);
        f.companions[0].autopilot = true;
        assert!(f.companions[0].coast_copy.is_none());
        let mut index = intercept::Index::default();
        let mut budget = usize::MAX;
        assert!(matches!(
            index.screen(
                &f,
                f.time + CONTROL_DT,
                &mut EncounterStats::default(),
                &mut budget
            ),
            intercept::Screen::Local
        ));
    }

    #[test]
    fn t04_inert_warp_renews_clearance_and_publishes_across_reload() {
        let mut f = fleet();
        let mut view = f.clone();
        let identity = view.companions[0].coast_copy.clone().unwrap();
        let mut cold = reload(&f);
        for dt in [CONTROL_DT, 20. * CONTROL_DT, 1., CONTROL_DT] {
            let end = f.time + dt;
            assert!(f.coast_fleet(end, 0));
            assert!(cold.coast_fleet(end, 0));
            publish(&mut view, &f);
            assert_eq!(view.companions.len(), cold.companions.len());
            for (a, b) in view.ships().zip(cold.ships()) {
                assert!(bincode::serialize(a).unwrap() == bincode::serialize(b).unwrap());
            }
            assert!(Shared::ptr_eq(
                &identity,
                f.companions[0].coast_copy.as_ref().unwrap()
            ));
        }
        // A previously inert hull cannot grant an unbounded interval,
        // waive a higher altitude floor or hide a newly applied load.
        let s = &mut f.companions[0];
        assert!(!s.inert_at_warp(intercept::HORIZON + 1., 0));
        assert!(!s.inert_at_warp(CONTROL_DT, TIME_WARP_RATES.len() - 1));
        s.docking.armed = true;
        s.advance_quiet(s.time + CONTROL_DT, false);
        assert!(s.coast_copy.is_some());
        assert!(!s.inert_at_warp(CONTROL_DT, 0));
        s.docking.armed = false;
        assert!(s.inert_at_warp(CONTROL_DT, 0));
        s.ground.pending[0].torque = Vec3::X * 1e-12;
        assert!(s.coast_copy.is_none());
        assert!(!s.inert_at_warp(CONTROL_DT, 0));
        s.attitude.momentum = Vec3::Z;
        assert!(!s.quiet_in_vacuum());
        publish(&mut view, &f);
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
