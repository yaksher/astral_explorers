//! The tracking station advances the entire solo fleet. Filters and selection
//! never change which ships step, which rate is safe or who occupies slot zero.
use super::*;
use std::time::Duration;

pub(super) struct Clock {
    // Keep the committed generation until the suspended result is published.
    original: Arc<Session>,
    pending_ticks: f64,
}

impl World {
    pub fn tracking_mode(&self) -> WarpMode {
        self.parked
            .as_ref()
            .map_or(WarpMode::Time, |s| s.run().tracking_mode())
    }

    pub fn tracking_limit(&self, mode: WarpMode) -> (f64, &'static str) {
        self.parked
            .as_ref()
            .filter(|s| !s.vessels().is_empty())
            .map_or((1., "No craft"), |s| s.run().warp_limit(mode))
    }

    pub fn tracking_warp(&self) -> Option<(WarpMode, usize)> {
        self.tracking_clock.as_ref()?;
        let run = self.parked.as_ref()?.run();
        let mode = run.warp_selection().0;
        let rate = run.warp_rate();
        Some((mode, mode.rates().partition_point(|&r| r <= rate) - 1))
    }

    pub fn set_tracking_warp(
        &mut self,
        rate: Option<(WarpMode, usize)>,
    ) -> Result<(), &'static str> {
        let Some((mode, index)) = rate else {
            if self.tracking_clock.is_none() {
                return Ok(());
            }
            let current = self.parked.as_mut().unwrap();
            if !current.run().sim.can_edit_fleet() {
                return Err("Wait for vehicle contact to finish");
            }
            let session = Arc::make_mut(current);
            session.command(Command::CancelWarp);
            session.command(Command::Suspend(true));
            let original = self.tracking_clock.take().unwrap().original;
            let next = self.parked.replace(original);
            self.save(next);
            return Ok(());
        };

        if self.busy() {
            return Err("Wait for the world save to finish");
        }
        let current = self
            .parked
            .as_mut()
            .filter(|s| !s.vessels().is_empty())
            .ok_or("Launch a craft to advance time")?;
        if index >= mode.rates().len() {
            return Err("Invalid warp rate");
        }
        if self.tracking_clock.is_none() {
            self.tracking_clock = Some(Clock {
                original: current.clone(),
                pending_ticks: 0.,
            });
            // Release the cockpit without firing engines, waking a landed
            // vehicle or carrying a maneuver deadline into station warp.
            let s = Arc::make_mut(current);
            s.command(Command::CancelWarp);
            s.command(Command::Suspend(false));
            if s.run().paused {
                s.command(Command::Pause);
            }
            s.command(Command::Sticks(Sticks::default()));
            if s.run().sim.status != Status::Pad {
                s.command(Command::Throttle(0.));
            }
            if s.run().sim.status == Status::Flying {
                if s.run().sim.rcs() {
                    s.command(Command::Rcs);
                }
                if s.run().sim.sas() {
                    s.command(Command::Sas);
                }
            }
        }
        Arc::make_mut(current).command(Command::Select(mode, index));
        Ok(())
    }

    pub fn tracking_tick(&mut self, dt: f32) -> Result<(), &'static str> {
        let Some(clock) = &mut self.tracking_clock else {
            return Ok(());
        };
        let s = Arc::make_mut(self.parked.as_mut().unwrap());
        // Bound both the catch-up debt after a stall and the time spent
        // repaying it. Never skip an interval of simulated motion.
        clock.pending_ticks = (clock.pending_ticks + f64::from(dt.clamp(0., 0.1)) * 60.).min(6.);
        let start = Instant::now();
        while clock.pending_ticks >= 1. - 1e-7 {
            if !s.run().running() {
                return self.set_tracking_warp(None);
            }
            let tick = Instant::now();
            let stop = s.tick();
            s.account_step(tick.elapsed());
            clock.pending_ticks = (clock.pending_ticks - 1.).max(0.);
            if self.persistent && matches!(s.recording(), Err(recording::Error::Limit)) {
                self.parked = Some(self.tracking_clock.take().unwrap().original);
                return Err("Recording full. Restored the last saved world.");
            }
            if stop {
                clock.pending_ticks = 0.;
                break;
            }
            if start.elapsed() >= Duration::from_millis(4) {
                break;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::{craft::Craft, flight::Body};

    fn orbit() -> Session {
        Session::new(
            Craft::decode("KSP7 0 AaBaDa").unwrap(),
            Start::Orbit(Body::Vale),
        )
        .unwrap()
    }

    fn station(mut session: Session) -> World {
        session.command(Command::Suspend(true));
        World {
            parked: Some(Arc::new(session)),
            ..World::default()
        }
    }

    fn wait(world: &mut World) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while world.busy() {
            assert!(Instant::now() < deadline);
            world.poll().unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn tracking_warp_resumes_paused_flights_and_uses_the_fleet_limit() {
        let mut s = orbit();
        s.command(Command::Throttle(0.8));
        s.command(Command::Pause);
        let sample = s.run().sim.sample();
        let mut w = station(s);
        let run = |world: &World| world.parked.as_ref().unwrap().run().sim.sample();
        w.tracking_tick(1.).unwrap();
        assert_eq!(run(&w), sample);
        w.set_tracking_warp(Some((WarpMode::Time, 7))).unwrap();
        let limit = w.tracking_limit(WarpMode::Time).0;
        assert!(limit > 1. && limit < 100_000.);
        let (mode, index) = w.tracking_warp().unwrap();
        assert_eq!(mode.rates()[index], limit);
        w.tracking_tick(1. / 120.).unwrap();
        assert_eq!(run(&w), sample);
        w.tracking_tick(1. / 120.).unwrap();
        let after = run(&w);
        assert_eq!(after.time, limit / 60.);
        assert_ne!(after.pos, sample.pos);
        w.set_tracking_warp(None).unwrap();
        assert_eq!(w.tracking_warp(), None);
        w.tracking_tick(1.).unwrap();
        assert_eq!(run(&w), after);
        let s = w.parked.as_ref().unwrap();
        assert!(s.run().suspended);
        assert_eq!(s.run().sim.throttle, 0.);
        assert_eq!(w.pilot(0, false).unwrap().run.sim.sample(), after);
    }

    #[test]
    fn clamped_time_advances_only_on_request_and_survives_a_cold_restart() {
        let dir = std::env::temp_dir().join(format!("astral-tracking-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut w = station(Session::new(Craft::default(), Start::Pad).unwrap());
        w.files.dir = Some(dir.clone());
        w.persistent = true;
        assert_eq!(w.tracking_mode(), WarpMode::Time);
        w.set_tracking_warp(Some((WarpMode::Time, 0))).unwrap();
        w.tracking_tick(1. / 60.).unwrap();
        assert_eq!(w.parked.as_ref().unwrap().run().sim.time, 1. / 60.);
        w.set_tracking_warp(Some((WarpMode::Time, 7))).unwrap();
        w.tracking_tick(1. / 60.).unwrap();
        let after = w.parked.as_ref().unwrap().run().sim.sample();
        assert_eq!(after.time, 1. / 60. + 100_000. / 60.);
        w.set_tracking_warp(None).unwrap();
        wait(&mut w);
        drop(w);

        let mut cold = World::default();
        cold.files.dir = Some(dir.clone());
        cold.open();
        wait(&mut cold);
        let pilot = cold.pilot(0, false).unwrap();
        assert_eq!(pilot.run.sim.sample(), after);
        assert_eq!(pilot.run.sim.status, Status::Pad);
        assert_eq!(pilot.run.warp_selection(), (WarpMode::Physics, 0));
        assert!(!pilot.run.running());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_airborne_companion_limits_warp_even_when_the_primary_is_in_orbit() {
        let mut s = Session::new(Craft::default(), Start::Pad).unwrap();
        s.command(Command::Stage);
        for _ in 0..60 {
            s.tick();
        }
        s.command(Command::Suspend(true));
        s.edit(Edit::Launch {
            name: "Orbiter".into(),
            craft: Box::new(Craft::decode("KSP7 0 AaBaDa").unwrap()),
            orbit: Some(Body::Vale),
            boarding: false,
        })
        .unwrap();
        let mut w = station(s);
        assert_eq!(w.tracking_mode(), WarpMode::Physics);
        assert_eq!(w.tracking_limit(WarpMode::Time).0, 1.);
        w.set_tracking_warp(Some((WarpMode::Physics, 1))).unwrap();
        w.tracking_tick(1. / 60.).unwrap();
        w.set_tracking_warp(None).unwrap();
        let session = w.parked.unwrap();
        assert_eq!(session.vessels()[0].name, "Orbiter");
        let ships: Vec<_> = session.run().sim.ships().map(|ship| ship.time).collect();
        assert_eq!(ships.len(), 2);
        assert!(ships[0] > 1.);
        assert_eq!(ships[0], ships[1]);
    }
}
