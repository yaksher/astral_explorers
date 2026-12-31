//! Reaction control. User fractions are in vehicle axes. The allocator
//! runs after staging and before scheduling any propellant debit.
use super::{Flight, Pulse, Slots, Status, Vec3};
use crate::{
    control::{Allocation, Jet, Mixer, Priority, Wrench},
    craft::routing::{ReactionValve, Valves},
};

#[cfg(test)]
thread_local! {
    pub(super) static MIXER_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static OUTPUT_SAMPLES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Debug, Default)]
struct Workspace {
    jets: Vec<Jet>,
    ports: Vec<(usize, ReactionValve)>,
    newtons: Vec<f64>,
    mixer: Mixer,
}

// Scratch contains no accepted commands. A trial builds fresh columns
// from its own geometry, and snapshot publication need not copy them.
impl Clone for Workspace {
    fn clone(&self) -> Self {
        Self::default()
    }
    fn clone_from(&mut self, _: &Self) {}
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Reaction {
    enabled: bool,
    priority: Priority,
    axes: Vec3,
    request: Option<Wrench>,
    supply: Option<f64>,
    mask: Slots,
    last: Option<Allocation>,
    fractions: Vec<f64>,
    outputs: Vec<f64>,
    delivered: f64,
    #[serde(skip)]
    work: Workspace,
}

reuse_clone!(Reaction {
    enabled,
    priority,
    axes,
    request,
    supply,
    mask,
    last,
    fractions,
    outputs,
    delivered,
    work,
});

impl Reaction {
    pub(super) fn invalidate(&mut self) {
        self.mask.clear();
        self.last = None;
        self.fractions.clear();
        self.outputs.clear();
    }
    pub fn busy(&self) -> bool {
        self.enabled
            && (self.axes != Vec3::ZERO || self.request.is_some_and(|r| r != Wrench::default()))
    }
    pub fn delivered(&self) -> Option<f64> {
        self.last.map(|_| self.delivered)
    }
    pub fn mask(&self) -> &Slots {
        &self.mask
    }

    pub fn release(&mut self) {
        self.axes = Vec3::ZERO;
        self.request = None;
        self.invalidate();
    }
}

impl Flight {
    pub fn has_rcs(&self) -> bool {
        self.stages.last().unwrap().reaction_mask != 0
    }

    /// In unobstructed vacuum there is no torque to start the damper
    /// from exact rest. This is the idle branch of motor_pulse, with
    /// stricter guards because the proof covers a whole coast interval.
    /// The intercept index checks it again before every reuse.
    pub(super) fn jets_idle_in_vacuum(&self) -> bool {
        self.rcs()
            && self.status == Status::Flying
            && !self.autopilot
            && self.hold == super::Hold::Inertial
            && self.reaction.request.is_none()
            && self.reaction.axes == Vec3::ZERO
            && self.attitude.axes == Vec3::ZERO
            && self.attitude.momentum == Vec3::ZERO
            && self.main_thrust() == 0.
            && self.thrust() == 0.
            && !self.gear.moving()
            && !self.ground.transmitting
            && !self.structure.vibrating()
            && self.stress.elastic_energy == 0.
    }
    /// Reserve room for an impending jet impulse even before this
    /// interval's first allocation. Never reuse a clean coast certificate
    /// solely because the preceding tick had zero thrust.
    pub(super) fn thrust_bound(&self) -> f64 {
        if self.air_starting() {
            // A cold spool is not a passive coast. Include the full
            // main-engine envelope and any separately allocated jets.
            let row = self.stages.len() - 1;
            return self.stages[row].thrust.max(self.thrust())
                + self.layout.routing.reaction_limit(row);
        }
        if !self.rcs()
            || self.status != Status::Flying
            || !self.reaction.busy() && !self.sas() && self.attitude.axes == Vec3::ZERO
        {
            return self.thrust();
        }
        let row = self.stages.len() - 1;
        self.main_thrust() + self.layout.routing.reaction_limit(row)
    }
    pub fn rcs(&self) -> bool {
        self.reaction.enabled
    }
    pub fn rcs_priority(&self) -> Priority {
        self.reaction.priority
    }
    /// Requested jet wrench and shortfall refer to the last integrated
    /// interval. Read engine_output for the valve at an exact cutoff.
    pub fn rcs_allocation(&self) -> Option<Allocation> {
        self.reaction.last
    }
    pub fn translation(&self) -> Vec3 {
        self.reaction.axes
    }
    pub fn set_rcs(&mut self, on: bool) {
        let enabled = on && self.has_control();
        if enabled && !self.reaction.enabled {
            self.rover = [0; 2];
            self.wake();
        }
        self.reaction.enabled = enabled;
        if !self.reaction.enabled {
            self.reaction.release();
        }
    }
    pub fn set_rcs_priority(&mut self, priority: Priority) {
        self.reaction.priority = priority;
    }

    /// Optional combined flow cap in kg/s over jet-controlled ports.
    /// Individual circuits still stop independently at their exact cutoffs.
    pub fn set_rcs_supply(&mut self, kg_per_second: Option<f64>) -> Result<(), &'static str> {
        if kg_per_second.is_some_and(|r| !r.is_finite() || r < 0.) {
            return Err("Expected nonnegative RCS supply");
        }
        self.reaction.supply = kg_per_second;
        Ok(())
    }

    /// Manual translation, up to 1 m/s² per axis. X points right, Y
    /// through the nose and Z follows the vehicle's right-handed frame.
    pub fn translate(&mut self, axes: Vec3) {
        if !axes.dot(axes).is_finite() || !self.has_control() || self.blacked_out() {
            return;
        }
        self.reaction.axes = if self.reaction.enabled {
            Vec3::new(
                axes.x.clamp(-1., 1.),
                axes.y.clamp(-1., 1.),
                axes.z.clamp(-1., 1.),
            )
        } else {
            Vec3::ZERO
        };
        if self.reaction.axes != Vec3::ZERO {
            self.reaction.request = None;
            if self.autopilot {
                self.set_autopilot(false);
            }
            self.wake();
        }
    }

    /// Explicit jet demand for the controller. Force is additional to
    /// main throttle. Torque is the desired total propulsive moment.
    pub fn request_rcs(&mut self, demand: Option<Wrench>) -> Result<(), &'static str> {
        if demand.is_some_and(|w| {
            !w.force.dot(w.force).is_finite() || !w.torque.dot(w.torque).is_finite()
        }) {
            return Err("Expected finite reaction force and moment");
        }
        if demand.is_some() && (!self.rcs() || !self.has_control() || self.blacked_out()) {
            return Err("Reaction control unavailable");
        }
        self.reaction.request = demand;
        self.reaction.axes = Vec3::ZERO;
        if self.reaction.busy() {
            self.wake();
        }
        Ok(())
    }

    /// Delivered newtons in current physical slot order, including RCS.
    pub fn engine_output(&self, slot: usize) -> f64 {
        self.engine_outputs()(slot)
    }

    /// One read-only pass over the engines, e.g. for exhaust or sound.
    /// The first airbreather samples the shared inlet and fuel networks.
    /// The borrow ends before any command, stage or clock can change.
    pub fn engine_outputs(&self) -> impl FnMut(usize) -> f64 + '_ {
        let mut air = None;
        move |slot| {
            if !matches!(self.status, Status::Flying | Status::Crashed) {
                return 0.;
            }
            if self.layout.routing.turbines
                && self
                    .display_group()
                    .instances
                    .get(slot)
                    .is_some_and(|p| p.part.spec().airbreathing)
            {
                let outputs = air.get_or_insert_with(|| {
                    #[cfg(test)]
                    OUTPUT_SAMPLES.set(OUTPUT_SAMPLES.get() + 1);
                    self.layout
                        .routing
                        .live(self.stages.len() - 1, self.valves(), 1., self.time, 0.)
                        .outputs
                });
                return outputs[slot];
            }
            self.instant_output(slot)
        }
    }

    fn instant_output(&self, slot: usize) -> f64 {
        let raw = self.reaction.outputs.get(slot).copied().unwrap_or_else(|| {
            self.stages
                .last()
                .unwrap()
                .engine_output(slot, self.throttle)
        });
        if raw > 0.
            && self.stages.last().unwrap().ion_kw > 0.
            && self.display_group().instances[slot].part.spec().ion_kw > 0.
        {
            raw * self.electricity().ion_scale()
        } else {
            raw
        }
    }
    pub fn jet_controlled(&self, slot: usize) -> bool {
        self.reaction.mask.contains(slot)
    }

    pub(super) fn valves(&self) -> Valves<'_> {
        self.layout.routing.controlled(
            self.stages.len() - 1,
            self.time,
            self.throttle,
            &self.reaction.fractions,
            if self.rcs() {
                self.reaction.supply
            } else {
                None
            },
        )
    }

    pub(super) fn refresh_valves(&mut self) {
        if self.reaction.last.is_some() {
            let pulse =
                self.layout
                    .routing
                    .live(self.stages.len() - 1, self.valves(), 1., self.time, 0.);
            self.reaction.delivered = pulse.thrust;
            let out = &mut self.reaction.outputs;
            let n = out.len();
            out.copy_from_slice(&pulse.outputs[..n]);
        }
    }

    /// Correct the recorded loads on a shorter preflight sample without
    /// allocating a second set of valves or changing the requested wrench.
    pub(super) fn resample_reaction(&mut self, row: usize, burn: &Pulse) {
        let Some(last) = &mut self.reaction.last else {
            return;
        };
        let center = self.airframe.properties(&self.stages).center;
        for &(slot, _) in &self.reaction.work.ports {
            let (point, axis) = self.airframe.nozzle(row, slot);
            let change = burn.outputs[slot] - self.reaction.outputs[slot];
            let delta = Wrench::at(point - center, axis * change);
            last.achieved.force = last.achieved.force + delta.force;
            last.achieved.torque = last.achieved.torque + delta.torque;
            last.residual.force = last.residual.force + delta.force;
            last.residual.torque = last.residual.torque + delta.torque;
        }
        last.flow = burn.reaction_flow;
        self.reaction.delivered = burn.thrust;
        let n = self.reaction.outputs.len();
        self.reaction.outputs.copy_from_slice(&burn.outputs[..n]);
    }

    // Even without steering or translation, an armed Shared airbreather
    // draws from a capped jet feed. Check the installed main column since
    // a cold engine still reads zero at this instant.
    pub(super) fn metered_shared_air(&self) -> bool {
        let row = self.stages.len() - 1;
        let stage = &self.stages[row];
        self.reaction.supply.is_some()
            && self.rcs()
            && self.air_starting()
            && stage.reaction_mask.iter().any(|i| {
                stage.engine_output(i, 1.) > 0.
                    && self.layout.groups[row].instances[i]
                        .part
                        .spec()
                        .airbreathing
            })
    }

    /// The jet envelope informs the other actuators' pointing demand.
    /// The only physical impulse from the jets is in the pulse itself.
    pub(super) fn motor_pulse(&mut self, row: usize, assisted: bool, dt: f64) -> (Pulse, Vec3) {
        let routing = &self.layout.routing;
        self.reaction.invalidate();
        if !self.rcs()
            || !self.has_rcs()
            || (!assisted
                && !self.reaction.busy()
                && self.attitude.axes == Vec3::ZERO
                && !self.metered_shared_air())
        {
            return (
                routing.live(row, Valves::direct(self.throttle), 1., self.time, dt),
                Vec3::ZERO,
            );
        }

        let props = self.airframe.properties(&self.stages);
        let stage = &self.stages[row];
        let count = self.layout.groups[row].instances.len();
        let omega = self.attitude.omega(props.inertia);
        // At rest between translations the wheel servo can finish damping.
        // Do not spend a fractional jet pulse (and rebase the coast) on
        // residual spin below one microradian/s. Preserve explicit demands,
        // steering, pointing and trim on a powered main engine.
        if self.reaction.request.is_none()
            && self.reaction.axes == Vec3::ZERO
            && self.attitude.axes == Vec3::ZERO
            && self.attitude.aim.is_none()
            && omega.dot(omega) < 1e-12
            && !self.air_starting()
            && self.main_thrust() == 0.
        {
            return (
                routing.live(row, Valves::direct(self.throttle), 1., self.time, dt),
                Vec3::ZERO,
            );
        }
        let damping = assisted
            && (self.attitude.aim.is_some()
                || self.attitude.axes != Vec3::ZERO
                || omega.dot(omega) > 1e-24);
        let power = if stage.ion_kw > 0. {
            self.electricity().ion_scale()
        } else {
            1.
        };
        let fixed = routing
            .turbines
            .then(|| routing.live(row, Valves::direct(self.throttle), 1., self.time, dt));
        let fixed_output = |i: usize| {
            fixed.as_ref().map_or_else(
                || stage.engine_output(i, self.throttle),
                |pulse| pulse.outputs[i],
            )
        };
        let r = &mut self.reaction;
        let w = &mut r.work;
        w.jets.clear();
        w.ports.clear();
        let mut shared_force = Vec3::ZERO;
        routing.reaction_sites(row, self.throttle, |slot, main, limit, cost, valve| {
            let (point, axis) = self.airframe.nozzle(row, slot);
            if main > 0. {
                shared_force = shared_force + axis * main;
            }
            r.mask.insert(slot);
            w.ports.push((slot, valve));
            w.jets
                .push(Jet::new(point - props.center, axis, limit, cost));
        });
        let supply = r.supply.unwrap_or(f64::INFINITY);
        let braking = if damping && self.attitude.aim.is_some() && r.request.is_none() {
            Jet::braking(&w.jets, supply)
        } else {
            Vec3::ZERO
        };
        let mut demand = r.request.unwrap_or_else(|| Wrench {
            force: r.axes * props.mass,
            torque: if damping {
                let mix = self.airframe.gimbals(props, |i| {
                    if stage.reaction_motor(i) {
                        0.
                    } else {
                        fixed_output(i)
                    }
                });
                self.attitude.servo(
                    props.inertia,
                    self.attitude.wheel_limit + mix.capacity + braking,
                )
            } else {
                props.inertia.body.apply(self.attitude.axes)
            },
        });
        demand.force = demand.force + shared_force;
        // Main-only and solid motors are fixed inputs. A shared motor
        // contributes its throttle request above and has no fixed output.
        for i in 0..count {
            let mut fixed = fixed_output(i);
            if power < 1. && self.layout.groups[row].instances[i].part.spec().ion_kw > 0. {
                fixed *= power;
            }
            if fixed > 0. && !r.mask.contains(i) {
                let (p, axis) = self.airframe.nozzle(row, i);
                demand.torque = demand.torque - (p - props.center).cross(axis * fixed);
            }
        }
        w.newtons.resize(w.jets.len(), 0.);
        #[cfg(test)]
        MIXER_CALLS.set(MIXER_CALLS.get() + 1);
        let mut allocation = w
            .mixer
            .allocate(&w.jets, demand, r.priority, supply, &mut w.newtons);
        r.fractions.resize(count, 0.);
        for (&(slot, valve), &output) in w.ports.iter().zip(&w.newtons) {
            r.fractions[slot] = valve.fraction(output);
        }
        let burn = routing.live(
            row,
            routing.controlled(row, self.time, self.throttle, &r.fractions, r.supply),
            1.,
            self.time,
            dt,
        );
        if routing.turbines
            && w.ports.iter().any(|&(slot, _)| {
                self.layout.groups[row].instances[slot]
                    .part
                    .spec()
                    .airbreathing
            })
        {
            // The mixer's steady envelope commands the valves. Report the
            // wrench the lagging engines actually sent to the mounts.
            let mut achieved = Wrench::default();
            for &(slot, _) in &w.ports {
                let (point, axis) = self.airframe.nozzle(row, slot);
                let load = Wrench::at(point - props.center, axis * burn.outputs[slot]);
                achieved.force = achieved.force + load.force;
                achieved.torque = achieved.torque + load.torque;
            }
            allocation.achieved = achieved;
            allocation.flow = burn.reaction_flow;
            allocation.residual = Wrench {
                force: achieved.force - demand.force,
                torque: achieved.torque - demand.torque,
            };
        }
        r.last = Some(allocation);
        r.outputs.extend_from_slice(&burn.outputs[..count]);
        r.delivered = burn.thrust;
        (burn, braking)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::{Craft, EngineRole, Part},
        flight::{Body, G0, ORBIT_TEST_RADIUS},
    };

    fn orbit(role: EngineRole, staged: bool, fuel: u8, angle: i16) -> Flight {
        let mut craft = Craft::empty();
        for p in [Part::Capsule, Part::Split, Part::Tank, Part::Engine] {
            if p == Part::Split && !staged {
                continue;
            }
            let slot = craft.stack_len();
            craft.insert(p, slot).unwrap();
            let mut c = craft.config(slot).unwrap();
            if p == Part::Engine {
                c.role = role;
                let mut pose = craft.pose(slot).unwrap();
                pose.rotation[2] = angle;
                craft.set_pose(slot, pose).unwrap();
            }
            if p == Part::Tank {
                c.fuel = fuel;
                c.oxidizer = fuel;
            }
            craft.set_config(slot, c).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.ground.release();
        f.pos = Vec3::Y * ORBIT_TEST_RADIUS;
        f.vel = Vec3::X * (Body::Earth.mu() / f.pos.len()).sqrt();
        f.step(1.);
        assert_eq!(f.coast_epoch(), Some(0.));
        f.set_rcs(true);
        f
    }

    #[test]
    fn spool_batch_shares_one_air_sample_and_does_not_cache_a_valve_change() {
        let mut craft = Craft::empty();
        for p in [Part::WrenProp, Part::WrenCabin, Part::Fuselage, Part::HF120] {
            craft.insert(p, craft.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.step(0.15);
        let inventory = f.propellants(2);
        OUTPUT_SAMPLES.set(0);
        let scalar = [0, 1, 2, 3].map(|i| f.engine_output(i));
        assert!(scalar[0] > 0. && scalar[3] > 0.);
        assert_eq!(scalar[0], f.propeller_output(0).unwrap().thrust);
        assert_eq!(OUTPUT_SAMPLES.get(), 2);
        OUTPUT_SAMPLES.set(0);
        {
            let mut output = f.engine_outputs();
            assert_eq!(output(1), 0.);
            assert_eq!(OUTPUT_SAMPLES.get(), 0);
            for i in [3, 2, 1, 0, 3, 0] {
                assert_eq!(output(i), scalar[i]);
            }
            assert_eq!(OUTPUT_SAMPLES.get(), 1);
        }
        assert!(f.set_engine_active(0, false));
        assert_eq!([0, 3].map(f.engine_outputs()), [0., scalar[3]]);
        assert_eq!(OUTPUT_SAMPLES.get(), 2);
        assert_eq!(f.propellants(2), inventory);

        let rocket = orbit(EngineRole::Main, false, 100, 0);
        OUTPUT_SAMPLES.set(0);
        assert_eq!([0, 1, 2].map(rocket.engine_outputs()), [0.; 3]);
        assert_eq!(OUTPUT_SAMPLES.get(), 0);
    }

    #[test]
    fn spool_reaction_column_reports_actual_off_axis_thrust_torque_and_draw() {
        let mut craft = Craft::empty();
        for p in [Part::Capsule, Part::Fuselage, Part::HF120] {
            craft.insert(p, craft.stack_len()).unwrap();
        }
        let mut cfg = craft.config(2).unwrap();
        cfg.role = EngineRole::Reaction;
        craft.set_config(2, cfg).unwrap();
        let mut pose = craft.pose(2).unwrap();
        pose.rotation[2] = 5;
        craft.set_pose(2, pose).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_rcs(true);
        let props = f.airframe.properties(&f.stages);
        let (point, axis) = f.airframe.nozzle(0, 2);
        let requested = Wrench::at(point - props.center, axis * 4000.);
        assert!(requested.torque.len() > 1.);
        f.request_rcs(Some(requested)).unwrap();
        let (pulse, _) = f.motor_pulse(0, false, 1. / 60.);
        let mix = f.rcs_allocation().unwrap();
        let applied = Wrench::at(point - props.center, axis * pulse.outputs[2]);
        assert!(pulse.thrust > 0. && pulse.thrust < 4000.);
        assert_eq!(mix.achieved, applied);
        assert_eq!(mix.flow, pulse.flow);
        assert_eq!(mix.residual.force, applied.force - requested.force);
        assert_eq!(mix.residual.torque, applied.torque - requested.torque);
        // Sampling and reallocation alone must not light a cold engine.
        assert_eq!(f.engine_response(2), Some(0.));
        assert_eq!(f.engine_output(2), 0.);
        f.step(1. / 60.);
        assert!(f.engine_output(2) > 0.);
        let hot = f.engine_response(2).unwrap();
        let cap = 0.0001;
        let before = f.propellants(1).unwrap();
        f.set_rcs_supply(Some(cap)).unwrap();
        let (limited, _) = f.motor_pulse(0, false, 1. / 60.);
        assert!(limited.flow > 0. && limited.flow <= cap * (1. + 1e-10));
        assert_eq!(limited.flow, f.rcs_allocation().unwrap().flow);
        f.step(1. / 60.);
        let after = f.propellants(1).unwrap();
        assert!((before[0] - after[0] - limited.flow / 60.).abs() < 1e-10);
        assert!(f.engine_response(2).unwrap() < hot);
        assert!(f.engine_output(2) <= cap * f.engine_rating(2).isp * G0 * (1. + 1e-8));
        f.set_rcs_supply(Some(0.)).unwrap();
        assert_eq!(f.engine_output(2), 0.);
        let mut loose = super::super::debris::release_whole(&f);
        assert_eq!(loose.engine_output(2), 0.);
        loose.step_to(f.time + 1. / 60., &f.terrain);
        assert_eq!(loose.propellants(1).unwrap(), after);
        f.step(1. / 60.);
        assert_eq!(f.propellants(1).unwrap(), after);
        f.set_rcs(false);
        assert_eq!(f.engine_output(2), 0.);
    }

    #[test]
    fn r4d_only_pointing_brakes_with_live_jets_in_both_planes() {
        use super::super::Hold;
        let design = include_str!("../examples/rendezvous.craft");
        let craft = Craft::decode(design).unwrap();
        assert_eq!(craft.encode(), design.trim());
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        assert_eq!(f.electricity().wheels, Vec3::ZERO);
        let start = f.mass();
        let nose = f.direction();
        f.set_hold(Hold::Normal);
        f.set_rcs_supply(Some(0.)).unwrap();
        f.step(1.);
        assert_eq!(f.mass(), start);
        assert_eq!(f.direction(), nose);
        assert_eq!(f.angular_velocity(), Vec3::ZERO);
        f.set_rcs_supply(None).unwrap();
        for hold in [
            Hold::Normal,
            Hold::RadialIn,
            Hold::AntiNormal,
            Hold::RadialOut,
        ] {
            f.set_hold(hold);
            f.step(22.);
            let alignment = f.direction().dot(f.hold_direction(hold).unwrap());
            eprintln!(
                "{hold:?}  {alignment}  spin {:?}  used {} kg",
                f.angular_velocity(),
                start - f.mass()
            );
            assert!(alignment > 0.9999, "{hold:?} {alignment}");
            assert!(f.angular_velocity().len() < 0.003);
            assert_eq!(f.engine_output(2), 0.);
        }
        assert!(f.mass() < start && f.mass() > start - 40.);
    }

    #[test]
    fn r4d_roll_hold_uses_the_couple_and_respects_an_empty_feed() {
        let mut c = Craft::decode(include_str!("../examples/rendezvous.craft")).unwrap();
        for full in [true, false] {
            if !full {
                let mut cfg = c.config(1).unwrap();
                cfg.fuel = 0;
                c.set_config(1, cfg).unwrap();
            }
            let mut f = Flight::try_new(&c).unwrap();
            f.orbit_test();
            let start = f.mass();
            let goal = f.right();
            f.set_hold(super::super::Hold::Stability);
            let right = goal.rotated(f.direction(), 1.);
            f.attitude.basis.right = right;
            f.step(15.);
            if full {
                assert!(f.right().dot(goal) > 0.99999);
                assert!(f.angular_velocity().len() < 1e-5);
                assert!(f.mass() < start);
            } else {
                assert_eq!(f.right(), right);
                assert_eq!(f.mass(), start);
            }
        }
    }

    #[test]
    fn jet_braking_requires_opposed_moments_and_available_flow() {
        let jets = [
            Jet::new(Vec3::Y, Vec3::Z, 20., 0.01),
            Jet::new(Vec3::Y * -1., Vec3::Z, 10., 0.01),
        ];
        assert_eq!(Jet::braking(&jets[..1], 1.), Vec3::ZERO);
        assert_eq!(Jet::braking(&jets, 1.), Vec3::X * 5.);
        assert!((Jet::braking(&jets, 0.12).x - 2.).abs() < 1e-10);
    }

    #[test]
    fn wheels_finish_damping_after_jet_release_without_rebasing_the_coast() {
        let craft = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        let props = f.airframe.properties(&f.stages);
        let spin = Vec3::X * 2e-8;
        f.attitude.momentum = f.attitude.basis.world(props.inertia.body.apply(spin));
        let mass = f.mass();
        f.step(1. / 60.);
        assert!(!f.under_thrust() && f.angular_velocity().len() < spin.len());
        f.time_warp_to(1., 50.);
        assert_eq!(f.time, 1.);
        assert_eq!(f.coast_epoch(), Some(0.));
        assert_eq!(f.mass(), mass);
        f.request_rcs(Some(Wrench {
            torque: Vec3::X * 0.01,
            ..Default::default()
        }))
        .unwrap();
        f.step(1. / 60.);
        assert!(f.under_thrust() && f.mass() < mass);
    }

    #[test]
    fn t06_vernier_vehicle_drives_every_axis_from_the_tank() {
        let text = include_str!("../examples/vernier.craft");
        let craft = Craft::decode(text).unwrap();
        assert_eq!(craft.encode(), text.trim());
        assert_eq!(craft.count(), 19);
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        f.set_sas(false);
        let mut worst = 0.0_f64;
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            for s in [-1., 1.] {
                for turn in [false, true] {
                    let mut flight = f.clone();
                    let mut ask = Wrench::default();
                    if turn {
                        ask.torque = axis * (3000. * s);
                    } else {
                        ask.force = axis * (flight.mass() * s);
                    }
                    flight.request_rcs(Some(ask)).unwrap();
                    let mut cost = 0.0_f64;
                    let mut iters = 0;
                    let mut maxerr = 0.0_f64;
                    for _ in 0..120 {
                        flight.step(1. / 60.);
                        let b = flight.rcs_allocation().unwrap();
                        let err = b.residual.force.len().max(b.residual.torque.len());
                        cost = cost.max(b.flow);
                        assert!(!b.exhausted && b.flow > 0.);
                        iters = iters.max(b.iterations);
                        maxerr = maxerr.max(err);
                    }
                    worst = worst.max(maxerr);
                    eprintln!(
                        "target {:?} turn {turn:?}, max {maxerr:.9}, flow {cost:.6}, pivots {iters}",
                        axis * s
                    );
                    // Tangential jets now turn at the wall, shortening the roll lever arm.
                    let flow_limit = if turn {
                        1.86
                    } else {
                        f.mass() / (260. * G0) + 0.002
                    };
                    assert!(cost < flow_limit, "{cost} kg/s exceeds {flow_limit} kg/s");
                    assert!(flight.propellants(1).unwrap()[0] < f.propellants(1).unwrap()[0]);
                    assert_eq!(flight.engine_output(2), 0.);
                }
            }
        }
        assert!(worst < 0.01, "{worst}");
    }

    #[test]
    fn t06_rcs_shared_valve_orbit_and_separation() {
        let mut f = orbit(EngineRole::Shared, true, 100, 0);
        let mass = f.mass();
        let request = |newtons| {
            Some(Wrench {
                force: Vec3::Y * newtons,
                torque: Vec3::ZERO,
            })
        };
        // Sideways thrust is impossible. Do not rebase the conic or
        // consume fuel for a command that the hardware cannot deliver.
        f.translate(Vec3::X);
        f.step(0.5);
        let miss = f.rcs_allocation().unwrap();
        assert_eq!(f.coast_epoch(), Some(0.));
        assert_eq!(f.mass(), mass);
        assert_eq!(miss.residual.force, Vec3::X * -mass);

        f.set_throttle(0.5);
        f.request_rcs(request(50_000.)).unwrap();
        f.step(0.1);
        let full = f.rcs_allocation().unwrap();
        assert_eq!(f.coast_epoch(), None);
        assert_eq!(f.engine_output(3), 60_000.);
        assert!((full.residual.force.y + 20_000.).abs() < 1e-7);
        f.set_rcs_supply(Some(12.)).unwrap();
        f.step(0.1);
        let capped = f.rcs_allocation().unwrap();
        let expected = 12. * 345. * G0;
        assert!((capped.achieved.force.y - expected).abs() < 1e-7);
        assert!((f.engine_output(3) - expected).abs() < 1e-7);
        assert!((mass - f.mass() - 0.1 * (60_000. / (345. * G0) + 12.)).abs() < 1e-7);
        assert!(f.stage());
        assert!(f.rcs_allocation().is_none() && !f.reaction.busy());
        let d = &f.debris()[0];
        let actual = d.engine_output(2);
        eprintln!(
            "shared {:.1} N, deficit {:.1} N, capped {:.4} N, cut {actual:.4} N, spent {:.6} kg",
            full.achieved.force.y,
            -full.residual.force.y,
            capped.achieved.force.y,
            mass - f.mass() - d.mass()
        );
        assert!((actual - expected).abs() < 1e-7);
        assert_eq!(f.engine_output(0), 0.);
        f.set_throttle(0.);
        f.set_rcs(false);
        let mut stage = f.debris()[0].clone();
        let before = stage.mass();
        stage.step_to(f.time + 0.25, &f.terrain);
        assert!((before - stage.mass() - 3.).abs() < 1e-7);
    }

    #[test]
    fn t06_rcs_translation_depletes_on_its_own_clock() {
        let mut f = orbit(EngineRole::Reaction, false, 1, 0);
        let initial = f.mass();
        let reserve = f.propellants(1).unwrap().iter().sum::<f64>();
        f.set_throttle(1.);
        f.step(0.1);
        assert_eq!(initial, f.mass());
        f.translate(Vec3::Y);
        f.step(0.01);
        assert!((f.engine_output(2) - initial).abs() < 1e-8);
        assert!(f.under_thrust() && f.time_warp_limit().0 == 1.);
        let expected = f.time + f.propellants(1).unwrap().iter().sum::<f64>() * 345. * G0 / 60_000.;
        f.request_rcs(Some(Wrench {
            force: Vec3::Y * 100_000.,
            torque: Vec3::ZERO,
        }))
        .unwrap();
        f.step_to(expected);
        assert!(!f.under_thrust() && f.engine_output(2) == 0.);
        f.step(3.);
        eprintln!(
            "RCS-only {reserve:.6} kg   expected {expected:.9} actual {:?} s",
            f.coast_epoch()
        );
        assert!((f.coast_epoch().unwrap() - expected).abs() < 1e-9 && !f.under_thrust());
        assert_eq!(f.engine_output(2), 0.);
        assert!((initial - f.mass() - reserve).abs() < 1e-7);
    }

    #[test]
    fn t06_rcs_unpaired_side_jet_obeys_priority_and_applies_moment_once() {
        let mut f = orbit(EngineRole::Reaction, false, 100, -90);
        f.set_sas(false);
        f.translate(Vec3::X);
        f.step(0.1);
        let hold = f.rcs_allocation().unwrap();
        assert_eq!(hold.achieved, Wrench::default());
        assert_eq!(f.coast_epoch(), Some(0.));
        f.set_rcs_priority(Priority::Translation);
        let initial = f.angular_momentum();
        let basis = f.attitude.basis;
        let mass = f.mass();
        let dt = 0.001;
        f.step(dt);
        let move_jet = f.rcs_allocation().unwrap();
        let impulse = basis.world(move_jet.achieved.torque) * dt;
        let measured = f.angular_momentum() - initial;
        eprintln!(
            "side jet {mass:.2} N, moment {:.2} N m, predicted {impulse:?}, measured {measured:?}",
            move_jet.achieved.torque.z
        );
        assert!(move_jet.residual.force.len() < mass * 1e-6);
        assert!(move_jet.achieved.torque.z > mass * 0.5);
        assert!((impulse - measured).len() < impulse.len() * 1e-5);
    }
}

#[cfg(test)]
#[path = "rcs/air.rs"]
mod air;

#[cfg(test)]
#[path = "rcs/air_cut.rs"]
mod air_cut;
