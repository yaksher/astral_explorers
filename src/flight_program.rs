//! Program authority belongs to the flight writer. Neither presentation
//! rate nor an outstanding file read can advance the controller's clock.
use crate::{
    control::{
        Priority,
        program::{Action, Demand, Error, Fault, Memory, Program, Work},
    },
    flight::{Flight, Status},
};
use std::sync::Arc;

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub enum Computer {
    #[default]
    Idle,
    Active(Instance),
    Finished,
    Failed(Error),
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Instance {
    #[serde(with = "source")]
    program: Arc<Program>,
    revision: u64,
    memory: Memory,
    start: f64,
    /// Anchor each uninterrupted series of 60 Hz samples once. Counting
    /// ticks avoids drifting past a gate such as elapsed >= 7 after a wake.
    anchor: f64,
    ticks: u64,
    sleeping: bool,
    pub work: Work,
    saved: Manual,
}

// Never deserialize executable instructions. Recompile the bounded source
// while retaining the controller's clock and register file.
mod source {
    use super::{Arc, Program};
    use serde::{Deserialize, Deserializer, Serializer, de};

    pub(super) fn serialize<S: Serializer>(code: &Program, out: S) -> Result<S::Ok, S::Error> {
        out.serialize_str(code.source())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        input: D,
    ) -> Result<Arc<Program>, D::Error> {
        Program::compile(<&str>::deserialize(input)?)
            .map(Arc::new)
            .map_err(de::Error::custom)
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Manual {
    rcs: bool,
    priority: Priority,
    sas: bool,
}

fn available(f: &Flight) -> bool {
    matches!(f.status, Status::Flying | Status::Landed) && f.has_control() && !f.blacked_out()
}

impl Instance {
    fn elapsed(&self) -> f64 {
        self.anchor + self.ticks as f64 / 60.
    }
    pub fn boundary(&self) -> f64 {
        self.start + self.elapsed()
    }
    pub fn sleeping(&self) -> bool {
        self.sleeping
    }
    fn evaluate(&mut self, f: &Flight) -> Result<Action, Error> {
        if self.revision != f.topology_revision() {
            return Err(Error {
                line: 0,
                fault: Fault::Changed,
            });
        }
        if !available(f) {
            return Err(Error {
                line: 0,
                fault: Fault::Unavailable,
            });
        }
        let expected = self.boundary();
        if f.time != expected {
            // An impact, contact window or another physical event stopped
            // the preceding control interval at a fractional instant.
            self.anchor = f.time - self.start;
            self.ticks = 0;
        }
        let result = self.program.evaluate(f, self.elapsed(), self.memory)?;
        match result.action {
            Action::Fly(d) => {
                if (d.assist || d.jets.is_some()) && !f.has_rcs() {
                    return Err(Error {
                        line: 0,
                        fault: Fault::Unavailable,
                    });
                }
                self.sleeping = false;
                self.ticks += 1;
            }
            Action::Sleep(t) => {
                // At a very large epoch, a sub-ulp positive wait must not
                // stall time indefinitely.
                if self.start + t <= f.time {
                    return Err(Error {
                        line: 0,
                        fault: Fault::Range,
                    });
                }
                self.sleeping = true;
                self.anchor = t;
                self.ticks = 0;
            }
            Action::Stop => {}
        }
        self.memory = result.memory;
        self.work = result.work;
        Ok(result.action)
    }
}

/// Everything that can fail is checked against the same immutable
/// snapshot before the first actuator changes.
fn apply(f: &mut Flight, d: Demand) {
    f.set_throttle(d.throttle);
    f.set_sas(d.sas.is_some());
    if let Some(hold) = d.sas {
        f.set_hold(hold);
    }
    f.steer(d.pitch, d.yaw, d.roll);
    f.set_rcs_priority(d.priority);
    f.set_rcs(d.assist || d.jets.is_some());
    f.request_rcs(d.jets).expect("validated pilot demand");
}

impl Computer {
    pub fn active(&self) -> bool {
        matches!(self, Self::Active(_))
    }
    pub(super) fn sampling(&self) -> bool {
        matches!(self,Self::Active(p) if !p.sleeping)
    }
    pub(super) fn install(&mut self, f: &mut Flight, revision: u64, program: Arc<Program>) {
        if revision != f.topology_revision() {
            if !self.active() {
                *self = Self::Failed(Error {
                    line: 0,
                    fault: Fault::Changed,
                });
            }
            return;
        }
        if !available(f) {
            self.abort(f, Fault::Unavailable);
            return;
        }
        let saved = if let Self::Active(p) = self {
            p.saved
        } else {
            Manual {
                rcs: f.rcs(),
                priority: f.rcs_priority(),
                sas: f.sas(),
            }
        };
        *self = Self::Active(Instance {
            program,
            revision,
            start: f.time,
            anchor: 0.,
            ticks: 0,
            sleeping: false,
            memory: Memory::default(),
            work: Work::default(),
            saved,
        });
    }

    fn clear(&mut self, f: &mut Flight, resume: bool) {
        if let Self::Active(p) = self {
            // A lost capsule cannot send a kill signal to a live motor.
            // Detached bodies already own their last physical valve values.
            if f.status != Status::Crashed {
                apply(f, Demand::default());
                f.set_rcs_priority(p.saved.priority);
                if resume {
                    f.set_sas(p.saved.sas);
                    f.set_rcs(p.saved.rcs && f.has_rcs());
                }
            }
        }
    }
    pub(super) fn cancel(&mut self, f: &mut Flight) {
        self.clear(f, true);
        *self = Self::Idle;
    }
    fn abort(&mut self, f: &mut Flight, fault: Fault) {
        self.clear(f, false);
        *self = Self::Failed(Error { line: 0, fault });
    }

    pub(super) fn sample(&mut self, f: &mut Flight) {
        let Self::Active(active) = self else {
            return;
        };
        let waiting = active.sleeping && f.time < active.boundary();
        if waiting {
            return;
        }
        match active.evaluate(f) {
            Ok(Action::Fly(d)) => apply(f, d),
            Ok(Action::Sleep(_)) => apply(f, Demand::default()),
            Ok(Action::Stop) => {
                self.clear(f, true);
                *self = Self::Finished;
            }
            Err(e) => {
                self.clear(f, false);
                *self = Self::Failed(e);
            }
        }
    }
    pub(super) fn target(&self, normal: f64) -> f64 {
        match self {
            Self::Active(p) if p.sleeping => normal.min(p.boundary()),
            Self::Active(p) => p.boundary(),
            _ => normal,
        }
    }
    /// Invalidate a controller even if it was asleep during a failure.
    /// Stop accelerated catch-up before a wake or an authority change.
    pub(super) fn finish_step(&mut self, f: &mut Flight) -> bool {
        let Self::Active(p) = self else {
            return false;
        };
        if p.revision != f.topology_revision() {
            self.abort(f, Fault::Changed);
        } else if !available(f) {
            self.abort(f, Fault::Unavailable);
        } else {
            return p.sleeping && f.time >= p.boundary();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Command, Run, Sticks, Warp, WarpMode};
    use super::*;
    use crate::craft::Craft;

    fn orbit(craft: &str) -> Run {
        let mut f = Flight::try_new(&Craft::decode(craft).unwrap()).unwrap();
        f.orbit_test();
        Run::new(f)
    }
    fn load(run: &mut Run, text: &str) {
        run.command(Command::Program {
            revision: run.sim.topology_revision(),
            code: Program::compile(text).unwrap().into(),
        });
    }
    #[test]
    fn t07_program_can_wait_through_touchdown_and_relaunch() {
        use crate::flight::Vec3;
        for start_parked in [false, true] {
            let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaIaFaHa").unwrap()).unwrap();
            f.launch();
            f.set_throttle(0.);
            f.pos = f.pos + Vec3::Y * 0.05;
            f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 0.2;
            if start_parked {
                f.step(2.);
                assert_eq!(f.status, Status::Landed);
            }
            let mut run = Run::new(f);
            load(&mut run, "wait until 2\nthrottle = 1");
            for _ in 0..90 {
                run.tick();
            }
            assert!(run.computer().active());
            assert_eq!(run.sim.status, Status::Landed);
            for _ in 0..60 {
                run.tick();
            }
            assert_eq!(run.sim.status, Status::Flying);
            assert!(run.sim.under_thrust() && run.sim.altitude() > 0.1);
        }
    }

    const DEMO: &str = include_str!("../examples/vernier.craft");
    #[test]
    fn r4d_slide_has_the_commanded_stroke_and_brakes_on_the_same_fuel_curve() {
        let mut run = orbit(include_str!("../examples/rendezvous.craft"));
        let mut coast = run.sim.clone();
        load(&mut run, include_str!("../examples/rcs-slide.pilot"));
        for _ in 0..542 {
            run.tick();
        }
        assert!(matches!(run.computer, Computer::Finished));
        coast.step_to(run.sim.time);
        let shift = (run.sim.pos - coast.pos).dot(coast.right());
        let dv = (run.sim.vel - coast.vel).len();
        let cost = coast.mass() - run.sim.mass();
        eprintln!("slide {shift:.6} m, residual {dv:.6} m/s, cost {cost:.6} kg");
        assert!((shift - 0.32).abs() < 1e-3 && dv < 0.001);
        let ideal = coast.mass() * (1. - (-0.32 / (289. * crate::flight::G0)).exp());
        assert!((cost - ideal).abs() < 0.002);
        assert_eq!(run.sim.engine_output(2), 0.);
    }

    #[test]
    fn t06_slide_wakes_at_the_same_epoch_then_brakes_under_changed_mass() {
        let trial = |warp: bool| {
            let mut run = orbit(DEMO);
            // Isolate the program's demand from attitude hold corrections after stop.
            run.sim.set_sas(false);
            let mut coast = run.sim.clone();
            load(&mut run, include_str!("../examples/vernier.pilot"));
            run.tick();
            if warp {
                run.command(Command::Select(WarpMode::Time, 7));
                assert_eq!(run.warp_rate(), 50.);
            }
            for _ in 0..310 {
                if run.sim.time >= 5. {
                    break;
                }
                run.tick();
            }
            assert_eq!(run.sim.time, 5.);
            assert_eq!(run.sim.coast_epoch(), Some(0.));
            assert_eq!(run.warp, Warp::REALTIME);
            assert_eq!(
                run.warp_stop(),
                warp.then_some(super::super::WarpStop::Program)
            );
            assert_eq!(run.sim.mass(), coast.mass());
            let mut peak = 0.0_f64;
            run.command(Command::Select(WarpMode::Physics, 4));
            for i in 0..240 {
                let mass = run.sim.mass();
                run.tick();
                let r = run.sim.rcs_allocation().unwrap();
                let accel = r.achieved.force.x / mass;
                peak = peak.max((accel - if i < 120 { 0.5 } else { -0.5 }).abs());
                assert_eq!(run.warp_rate(), 1.);
                assert_eq!(run.sim.engine_output(2), 0.);
            }
            assert!(peak < 1e-6);
            assert_eq!(run.sim.time, 9.);
            run.tick();
            assert!(matches!(run.computer, Computer::Finished));
            assert!(
                !run.sim.under_thrust(),
                "{:?} spin {:?}",
                run.sim.rcs_allocation(),
                run.sim.angular_velocity()
            );
            coast.step_to(run.sim.time);
            let shift = run.sim.pos - coast.pos;
            let dv = (run.sim.vel - coast.vel).len();
            let cost = coast.mass() - run.sim.mass();
            eprintln!("warp={warp} shift {shift:?} dv {dv:.8} cost {cost:.6} peak {peak:.8}");
            assert!((shift.dot(coast.right()) - 2.).abs() < 1e-3 && dv < 0.001);
            let ideal = coast.mass() * (1. - (-2. / (260. * crate::flight::G0)).exp());
            assert!((cost - ideal).abs() < 0.01);
            (shift, dv, cost)
        };
        assert_eq!(trial(false), trial(true));
    }

    #[test]
    fn t06_program_failure_releases_live_steering_and_jet_demand() {
        let mut run = orbit(DEMO);
        load(
            &mut run,
            "pitch = 0.5\nfx = 1000\nm0 = 1\nif m0\n    roll = sum(sum(1))\nend",
        );
        run.tick();
        assert!(run.sim.rcs());
        assert!(run.sim.rcs_allocation().unwrap().achieved.force.x > 0.);
        // Disabling jets on a copy exposes the still-held steering limit.
        let mut without_jets = run.sim.clone();
        without_jets.set_rcs(false);
        assert_eq!(without_jets.time_warp_limit().1, "Manual steering");

        run.tick();
        assert!(matches!(
            run.computer,
            Computer::Failed(Error {
                fault: Fault::Visits,
                ..
            })
        ));
        assert!(!run.sim.rcs());
        assert!(run.sim.rcs_allocation().is_none());
        assert_ne!(run.sim.time_warp_limit().1, "Manual steering");
    }

    #[test]
    fn t06_program_aborts_before_spending_fuel_and_relinquishes_manual_controls() {
        let mut run = orbit(DEMO);
        load(
            &mut run,
            "throttle = 0.35\nfx = mass\nm0 = 1\nif m0\n    roll = sum(sum(1))\nend",
        );
        run.tick();
        assert!(run.sim.under_thrust() && run.sim.throttle == 0.35);
        let mass = run.sim.mass();
        run.tick();
        assert!(matches!(
            run.computer,
            Computer::Failed(Error {
                line: 5,
                fault: Fault::Visits
            })
        ));
        assert_eq!(mass, run.sim.mass());
        assert!(!run.sim.under_thrust() && !run.sim.rcs() && !run.sim.sas());
        load(&mut run, "wait until 2.005\nthrottle = 0.4");
        run.tick();
        run.command(Command::Select(WarpMode::Time, 6));
        let at = run.sim.time - 1. / 60. + 2.005;
        for _ in 0..4 {
            if run.tick() {
                break;
            }
        }
        assert_eq!(run.sim.time, at);
        run.tick();
        assert_eq!(run.sim.throttle, 0.4);
        run.command(Command::Pause);
        run.command(Command::Sticks(Sticks {
            pitch: 1,
            ..Default::default()
        }));
        run.command(Command::Pause);
        run.tick();
        assert!(!run.computer.active() && run.sim.throttle == 0.);
        assert!(run.sim.angular_velocity().x > 0.);
    }

    #[test]
    fn t06_program_revision_expires_at_separation_without_cutting_loose_motors() {
        let mut run = orbit("KSP7 0 AaEaBaDa");
        let revision = run.sim.topology_revision();
        load(&mut run, "throttle = 0.6");
        run.tick();
        assert_eq!(run.sim.engine_output(3), 36_000.);
        run.command(Command::Stage);
        assert!(matches!(
            run.computer,
            Computer::Failed(Error {
                fault: Fault::Changed,
                ..
            })
        ));
        assert_eq!(run.sim.throttle, 0.);
        assert_eq!(run.sim.debris()[0].engine_output(2), 36_000.);
        run.command(Command::Program {
            revision,
            code: Program::compile("throttle = 1").unwrap().into(),
        });
        run.tick();
        assert!(!run.computer.active() && run.sim.throttle == 0.);
    }
}
