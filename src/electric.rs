//! A connected vehicle shares one electric bus independent of fuel crossfeed.
//! Each battery keeps its original physical ID through cuts and fractures.
use super::*;
#[path = "electric/sun.rs"]
mod sun;

/// Charge and capacity in EC (kJ), power in EC/s (kW).
#[derive(Debug, Clone, Default)]
pub struct Electricity {
    pub charge: f64,
    pub capacity: f64,
    pub generation: f64,
    pub demand: f64,
    pub seats: u32,
    pub probes: usize,
    pub sunlight: bool,
    pub control: bool,
    pub wheels: Vec3,
    idle: f64,
    ion_kw: f64,
    ion_scale: f64,
    wheel_cost: f64,
    batteries: Slots,
    panels: bool,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Bus {
    charge: Vec<f64>,
    command_required: bool,
    last_draw: f64,
}

impl Bus {
    #[cfg(test)]
    pub(super) fn drain_test(&mut self) {
        self.charge.fill(0.);
    }
    pub fn new(report: &Report) -> Self {
        Self {
            charge: report
                .instances()
                .iter()
                .map(|v| v.part.spec().charge * v.part.equipment_scale(v.tank))
                .collect(),
            command_required: report.instances().iter().any(|v| v.part.command()),
            last_draw: 0.,
        }
    }
}

impl Electricity {
    /// First supply the housekeeping loads, then share the remaining
    /// power across ion grids in proportion to their requested current.
    /// Reserve a whole control interval as a step can stop at any contact.
    pub fn ion_scale(&self) -> f64 {
        self.ion_scale
    }

    // Bound wheel draw after propulsion for a whole control interval.
    pub fn wheel_scale(&self) -> f64 {
        if !self.control || self.wheel_cost == 0. {
            return 0.;
        }
        ((self.charge / CONTROL_DT + self.generation - self.idle - self.ion_kw) / self.wheel_cost)
            .clamp(0., 1.)
    }
    pub fn limit(&self, dt: f64) -> f64 {
        if self.panels { dt.min(2.) } else { dt }
    }
}

pub(super) fn authority(spec: &crate::craft::Spec) -> Vec3 {
    Vec3::new(spec.torque, spec.roll_torque, spec.torque)
}

impl Flight {
    /// Block the segment to the star, ignoring bodies behind either end.
    pub fn sunlit(&self) -> bool {
        self.solar_flux() > 0.
    }

    /// Irradiance relative to a perfectly tracking collector at Earth’s
    /// orbital radius. Zero in eclipse and capped at the solar surface.
    pub fn solar_flux(&self) -> f64 {
        sun::flux(self.pos, self.time)
    }

    /// Irradiance available to exposed collectors on this vehicle.
    pub fn panel_generation(&self, slot: usize) -> f64 {
        self.exposed_solar(slot) * self.solar_flux()
    }
    fn exposed_solar(&self, slot: usize) -> f64 {
        let group = self.display_group();
        let panel = group.instances[slot];
        if panel.solar_output() == 0. {
            return 0.;
        }
        let covered = if self.status == Status::Pad && self.layout.pad.is_some() {
            group.instances.iter().any(|bay| bay.shelters(panel))
        } else {
            self.airframe.sheltered(self.stages.len() - 1, slot)
        };
        if covered { 0. } else { panel.solar_output() }
    }

    pub(super) fn circuit(&self, outputs: Option<&[f64]>) -> Electricity {
        // Bare engine and hull tests retain the existing test controls.
        let mut e = Electricity {
            control: !self.bus.command_required,
            ..Default::default()
        };
        let mut solar = 0.;
        let failed = self.thermal.failed();
        for (slot, v) in self.display_group().instances.iter().enumerate() {
            let id = self.hardware_id(slot);
            if self.ground.loss[id] >= 1. || failed.contains(id) {
                continue;
            }
            let s = v.part.spec();
            let scale = v.part.equipment_scale(v.tank);
            e.seats += u32::from(s.crew);
            e.control |= self.crew.pod == Some(id) && self.crew.outside.is_none();
            e.probes += usize::from(s.probe);
            e.idle += s.drain;
            if s.capacity > 0. {
                e.batteries.insert(id);
                e.capacity += s.capacity * scale;
                e.charge += self.bus.charge[id];
            }
            if s.solar > 0. {
                solar += self.exposed_solar(slot);
            }
            e.generation += s.generator;
            if s.alternator > 0. && self.status != Status::Pad {
                let thrust = outputs.map_or_else(|| self.engine_output(slot), |f| f[slot]);
                // Alternator output follows the valve setting, like mass flow.
                let full = self.layout.routing.rating(id).thrust;
                if full > 0. {
                    e.generation += s.alternator * (thrust / full).clamp(0., 1.);
                }
            }
            e.wheels = e.wheels + authority(s) * scale;
            e.wheel_cost += s.wheel_drain * scale;
        }
        e.panels = solar > 0.;
        if e.panels {
            let flux = self.solar_flux();
            e.sunlight = flux > 0.;
            e.generation += solar * flux;
        }
        e.control |= e.probes > 0 && (e.charge > 0. || e.generation >= e.idle);
        e.ion_scale = 1.;
        if matches!(self.status, Status::Flying | Status::Crashed) {
            let request = self.stages.last().unwrap().ion_kw * self.throttle;
            if request > 0. {
                let available = e.charge / CONTROL_DT + e.generation - e.idle;
                e.ion_kw = available.clamp(0., request);
                e.ion_scale = e.ion_kw / request;
            }
        }
        e.demand = e.idle + e.ion_kw + self.bus.last_draw;
        e
    }

    pub fn electricity(&self) -> Electricity {
        self.circuit(None)
    }
    pub fn has_control(&self) -> bool {
        self.status != Status::Crashed && self.electricity().control
    }
    pub(super) fn hardware_id(&self, slot: usize) -> usize {
        if self.status == Status::Pad {
            slot
        } else {
            self.ground.hulls[self.stages.len() - 1].id(slot)
        }
    }
    pub fn part_charge(&self, slot: usize) -> f64 {
        self.bus.charge[self.hardware_id(slot)]
    }
    pub(crate) fn neutralize(&mut self) {
        self.throttle = 0.;
        self.set_rcs(false);
        self.rover = [0; 2];
        self.autopilot = false;
        self.hold = Hold::Inertial;
        self.attitude.sas = false;
        self.attitude.axes = Vec3::ZERO;
        self.attitude.aim = None;
        self.attitude.stability = None;
    }
}
impl Attitude {
    // Put each couple on the member that actually carries the wheel.
    pub(super) fn apply_wheels(&mut self, e: &Electricity, hull: &contact::Hull, failed: &Slots) {
        if self.wheel_limit == Vec3::ZERO || self.wheel_fraction == 0. {
            return;
        }
        let u = self.wheel_axes * e.wheel_scale();
        for (i, &damage) in hull.damage.iter().enumerate() {
            let s = hull.member(i).0.spec();
            if s.torque > 0. && damage < 100 && !failed.contains(hull.id(i)) {
                let part = &mut self.parts[i];
                let local = u * hull.wheel_scale(i);
                part.torque = part.torque
                    + Vec3::new(
                        s.torque * local.x,
                        s.roll_torque * local.y,
                        s.torque * local.z,
                    );
            }
        }
    }
}
impl Flight {
    pub(super) fn draw_drive(&mut self, e: &Electricity, cost: f64, dt: f64) {
        let fraction = (cost / e.charge).min(1.);
        for id in e.batteries.iter() {
            self.bus.charge[id] *= 1. - fraction;
        }
        self.bus.last_draw += cost / dt;
    }

    /// Only the accepted interval moves charge. Share discharge by remaining
    /// charge, and generation by headroom, so a full battery cannot overflow.
    pub(super) fn spend(&mut self, e: Electricity, wheel_fraction: f64, dt: f64) {
        if dt <= 0. {
            return;
        }
        self.bus.last_draw = wheel_fraction * e.wheel_cost * e.wheel_scale();
        let change = (e.generation - e.idle - e.ion_kw - self.bus.last_draw) * dt;
        if change == 0. || e.capacity == 0. {
            return;
        }
        let available = if change > 0. {
            e.capacity - e.charge
        } else {
            e.charge
        };
        if available <= 0. {
            return;
        }
        let fraction = (change.abs() / available).min(1.);
        for (slot, v) in self.layout.groups[self.stages.len() - 1]
            .instances
            .iter()
            .enumerate()
        {
            let id = self.hardware_id(slot);
            if !e.batteries.contains(id) {
                continue;
            }
            let capacity = v.part.spec().capacity * v.part.equipment_scale(v.tank);
            let old = self.bus.charge[id];
            let next = if change > 0. {
                old + fraction * (capacity - old)
            } else {
                old * (1. - fraction)
            };
            self.bus.charge[id] = next.clamp(0., capacity);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn orbit(parts: &str) -> Flight {
        let mut f = Flight::try_new(&Craft::decode(&format!("KSP7 0 {parts}")).unwrap()).unwrap();
        f.orbit_test();
        f.set_sas(false);
        f
    }

    #[test]
    fn nstar_debits_metered_xenon_and_power_and_stops_in_eclipse() {
        let c = Craft::decode("KSP15 0 ~02EEa~02AAa[0.6:0.6:1:M]~02FDa").unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        f.set_sas(false);
        let mixed = f.propellants(1);
        let start = f.electricity();
        assert!(start.sunlight && start.control);
        let mass = f.mass();
        let inventory = f.propellants(2).unwrap();
        assert_eq!(inventory, [0., 0., 81.5]);
        let nominal = 0.092;
        let use_rate = nominal / (3100. * G0);
        f.set_throttle(0.5);
        assert_eq!(f.engine_output(2), nominal * 0.5);
        assert!((f.electricity().demand - 1.262).abs() < 1e-9);
        f.step(2.);
        assert!((f.thrust_delta_v.len() - nominal / mass).abs() < 1e-9);
        assert!((inventory[2] - f.propellants(2).unwrap()[2] - use_rate).abs() < 1e-10);
        assert_eq!(f.propellants(1), mixed);
        let spent = start.charge - f.electricity().charge;
        assert!((spent - 2. * (1.262 - start.generation)).abs() < 1e-6);
        f.set_throttle(1.);
        f.bus.drain_test();
        let available = f.electricity().generation - 0.012;
        assert!((f.engine_output(2) - nominal * available / 2.5).abs() < 1e-12);
        let before = f.propellants(2).unwrap()[2];
        f.step(1.);
        assert!((before - f.propellants(2).unwrap()[2] - use_rate * available / 2.5).abs() < 1e-11);
        assert_eq!(f.electricity().charge, 0.);
        f.set_throttle(0.);
        assert_eq!(f.engine_output(2), 0.);
        // Two seconds at roughly 23 W cover the next full-power tick.
        f.step(2.);
        assert!(f.electricity().charge > 2.5 * CONTROL_DT);
        f.set_throttle(1.);
        assert_eq!(f.engine_output(2), nominal);
        // Empty storage in darkness cannot move the ship or consume gas.
        f.bus.drain_test();
        let sun = Body::Sun.relative_position(f.body, f.time).normalized();
        f.pos = f.body.position(f.time) - sun * (EARTH_RADIUS + 200_000.);
        f.coast = None;
        assert!(!f.sunlit());
        assert!(!f.under_thrust());
        let before = f.propellants(2);
        f.step(0.01);
        assert_eq!(f.propellants(2), before);
        assert_eq!(f.throttle, 0.);
    }

    #[test]
    fn nstar_will_not_fire_in_air_or_draw_from_another_tank() {
        let mut c = Craft::decode("KSP7 0 ~02F0a~02AAa~02FDa").unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        assert_eq!(f.engine_rating(2).thrust, 0.);
        assert!(f.burn_time(1.).is_none());
        let mut cfg = c.config(2).unwrap();
        cfg.fuel = 0;
        c.set_config(2, cfg).unwrap();
        f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        f.set_throttle(1.);
        assert_eq!(f.engine_rating(2).thrust, 0.092);
        let fuel = f.propellants(1);
        assert!(fuel.unwrap()[0] > 0.);
        f.step(0.1);
        assert!(!f.under_thrust());
        assert_eq!(fuel, f.propellants(1));
        assert_eq!(f.electricity().demand, 0.);
    }

    #[test]
    fn solar_station_example_crosses_eclipse() {
        let design = include_str!("../examples/solar-station.craft");
        let craft = Craft::decode(design).unwrap();
        assert_eq!(craft.encode().trim(), design.trim());
        let mut flight = Flight::try_new(&craft).unwrap();
        flight.orbit_test();
        flight.set_sas(false);
        let lit = flight.electricity();
        assert!(lit.control && lit.sunlight);
        assert_eq!(lit.probes, 1);
        assert_eq!(lit.capacity, 43200.);
        assert!((lit.generation - 10.11).abs() < 0.001);
        assert!((lit.demand - 4.12).abs() < 0.001);
        for _ in 0..4 {
            for _ in 0..400 {
                if !flight.sunlit() {
                    break;
                }
                flight.step(20.);
            }
            let shadow = flight.electricity();
            assert!(!shadow.sunlight && shadow.control);
            assert!((shadow.generation - 0.11).abs() < 0.001);
            assert!((shadow.demand - 4.12).abs() < 1e-9);
            assert!(shadow.charge > 40000.);
            flight.step(20.);
            assert!((flight.electricity().charge - (shadow.charge - 80.2)).abs() < 1e-6);
            for _ in 0..400 {
                if flight.sunlit() {
                    break;
                }
                flight.step(20.);
            }
            let sunrise = flight.electricity();
            assert!(sunrise.sunlight && sunrise.control && sunrise.charge < lit.capacity);
            flight.step(100.);
            assert!(flight.electricity().charge > sunrise.charge);
        }

        // A lab and a probe alone have no source for their housekeeping load.
        let unpowered = orbit("~02F8a~02EFa");
        let bus = unpowered.electricity();
        assert_eq!(bus.charge, 0.);
        assert_eq!(bus.generation, 0.);
        assert!((bus.demand - 2.12).abs() < 1e-9);
        assert!(!bus.control);
    }

    #[test]
    fn ion_probe_example_recovers_command_and_thrust_after_empty_battery_eclipse() {
        let design = include_str!("../examples/ion-probe.craft");
        let craft = Craft::decode(design).unwrap();
        assert_eq!(craft.encode().trim(), design.trim());
        let mut flight = Flight::try_new(&craft).unwrap();
        flight.orbit_test();
        flight.set_sas(false);
        flight.set_throttle(1.);
        flight.step(5.);
        assert!((160.3..160.5).contains(&flight.electricity().charge));
        assert_eq!(flight.engine_output(1), 0.092);
        flight.step(75.);
        assert_eq!(flight.electricity().charge, 0.);
        assert!(flight.has_control());
        assert!((0.00084..0.00086).contains(&flight.engine_output(1)));

        // Place the depleted probe behind Earth, then back in sunlight.
        let sun = Body::Sun
            .relative_position(flight.body, flight.time)
            .normalized();
        let center = flight.body.position(flight.time);
        flight.pos = center - sun * (EARTH_RADIUS + 200_000.);
        flight.coast = None;
        let xenon = flight.propellants(1).unwrap();
        assert!(!flight.sunlit() && !flight.has_control());
        assert_eq!(flight.engine_output(1), 0.);
        flight.step(0.1);
        assert_eq!(flight.throttle, 0.);
        assert_eq!(flight.propellants(1).unwrap(), xenon);
        flight.set_throttle(1.);
        assert_eq!(flight.throttle, 0.);

        flight.pos = flight.body.position(flight.time) + sun * (EARTH_RADIUS + 200_000.);
        flight.coast = None;
        assert!(flight.sunlit());
        flight.step(1.);
        assert!(flight.has_control() && flight.electricity().charge > 0.);
        flight.set_throttle(1.);
        assert!(flight.engine_output(1) > 0.);
        flight.step(0.1);
        assert!(flight.propellants(1).unwrap()[2] < xenon[2]);
    }

    #[test]
    fn marco_probe_example_maneuvers_and_recharges_in_orbit() {
        use crate::pilot::{Command, Run, Sticks};

        let design = include_str!("../examples/marco-probe.craft");
        let craft = Craft::decode(design).unwrap();
        assert_eq!(craft.encode().trim(), design.trim());
        let mut flight = Flight::try_new(&craft).unwrap();
        flight.orbit_test();
        assert!(!flight.in_atmosphere() && flight.has_control() && flight.rcs());
        let lit = flight.electricity();
        assert_eq!(lit.probes, 1);
        assert_eq!(lit.charge, 172.8);
        assert!((lit.generation - 0.07215).abs() < 0.00001);
        assert_eq!(flight.propellants(1), Some([9., 0., 0.]));

        let mut run = Run::new(flight.clone());
        run.command(Command::Priority);
        run.command(Command::Sticks(Sticks {
            translation: [1, 0, 0],
            ..Sticks::default()
        }));
        for _ in 0..120 {
            run.tick();
        }
        let allocation = run.sim.rcs_allocation().unwrap();
        assert!((allocation.achieved.force.x - 2.2).abs() < 1e-6);
        assert!(
            allocation.achieved.torque.len() > 0.001,
            "{:?}",
            allocation.achieved.torque
        );
        let [fuel, oxidizer, solid] = run.sim.propellants(1).unwrap();
        let spent = 2. * 2.2 / (Part::GR1.spec().isp * G0);
        assert!((9. - fuel - spent).abs() < 1e-8);
        assert_eq!([oxidizer, solid], [0., 0.]);
        assert!(run.sim.has_control());
        run.command(Command::Sticks(Sticks::default()));
        run.command(Command::Rcs);
        run.tick();
        assert_eq!(run.sim.propellants(1).unwrap()[0], fuel);

        // Use a separate coast from the same starting orbit to cross both
        // shadow boundaries without moving the spacecraft by hand.
        for _ in 0..300 {
            if !flight.sunlit() {
                break;
            }
            flight.step(20.);
        }
        let shadow = flight.electricity();
        assert_eq!(shadow.generation, 0.);
        assert!(shadow.control && !shadow.sunlight);
        flight.step(20.);
        assert!((flight.electricity().charge - (shadow.charge - 0.24)).abs() < 1e-8);
        for _ in 0..300 {
            if flight.sunlit() {
                break;
            }
            flight.step(20.);
        }
        let sunrise = flight.electricity();
        assert!(sunrise.control && sunrise.sunlight);
        assert!(sunrise.charge < lit.capacity - 1.);
        let gained = 2. * (sunrise.generation - 0.012);
        assert!((gained - 0.1203).abs() < 0.00002);
        flight.step(2.);
        assert!((flight.electricity().charge - sunrise.charge - gained).abs() < 1e-7);
        assert_eq!(flight.propellants(1), Some([9., 0., 0.]));
    }

    #[test]
    fn sized_equipment_scales_mass_charge_torque_and_power_together() {
        use crate::craft::Part;
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        for (part, yaw) in [(Part::GyroPod, 0), (Part::BrickCell, 180)] {
            let i = c.attach(part, 0, yaw, 0, 1).unwrap();
            let mut config = c.config(i).unwrap();
            let mut shape = config.tank_shape(part).unwrap();
            shape.height_um *= 2;
            shape.frame_pct = 125;
            config.tank = Some(shape);
            c.set_config(i, config).unwrap();
            assert!((config.dry(part) - 2.5 * part.spec().dry).abs() < 1e-9);
        }
        let design = c.encode();
        let mut f = Flight::try_new(&Craft::decode(&design).unwrap()).unwrap();
        f.orbit_test();
        let e = f.electricity();
        assert!((e.capacity - 250.).abs() < 1e-9);
        assert_eq!(e.charge, e.capacity);
        assert!((e.wheels.x - 10_000.).abs() < 1e-9);
        assert!((e.wheel_cost - 0.35).abs() < 1e-9);

        // Match the local structural couple to the body torque budget.
        f.attitude.wheel_limit = e.wheels;
        f.attitude.wheel_fraction = 1.;
        f.attitude.wheel_axes = Vec3::new(1., 0., 0.);
        let hull = &f.ground.hulls[f.stages.len() - 1];
        f.attitude.apply_wheels(&e, hull, f.thermal.failed());
        let torque = f
            .attitude
            .parts
            .iter()
            .map(|load| load.torque.x)
            .sum::<f64>();
        assert!((torque - e.wheels.x).abs() < 1e-9);

        f.spend(e, 1., 2.);
        let mut charging = f.electricity();
        assert!((charging.charge - 249.3).abs() < 1e-9);
        charging.generation = 1.;
        f.spend(charging, 0., 2.);
        assert!((f.electricity().charge - 250.).abs() < 1e-9);
    }

    #[test]
    fn workshop_electrical_ratings_enter_the_bus() {
        use crate::craft::Part;
        let mut c = Craft::empty();
        for (i, p) in [
            Part::CupolaCab,
            Part::CellBank,
            Part::GyroHeavy,
            Part::GyroMini,
            Part::DrumCell,
            Part::Core,
        ]
        .into_iter()
        .enumerate()
        {
            c.insert(p, i).unwrap();
        }
        for (i, p) in [
            Part::GyroPod,
            Part::BrickCell,
            Part::TileSolar,
            Part::StripSolar,
        ]
        .into_iter()
        .enumerate()
        {
            c.attach(p, 5, i as u16 * 90, 0, 1).unwrap();
        }
        let mut f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        let e = f.electricity();
        assert_eq!(e.seats, 1);
        assert_eq!(e.capacity, 4400.);
        assert_eq!(e.wheels.x, 48000.);
        assert!((e.generation - 0.53 * f.solar_flux()).abs() < 1e-9);
    }

    #[test]
    fn deployed_arrays_follow_solar_distance_but_the_radioisotope_source_does_not() {
        let mut f = orbit("~026Ca~026Fa 1,0,0,1,0,0,~026Ea 1,180,0,1,0,0,~026Da");
        let sun = Body::Sun.position(f.time);
        let au = Body::Earth.orbit_radius();
        for planet in [Body::Earth, Body::Mars, Body::Jupiter] {
            let center = planet.position(f.time);
            let toward_sun = (sun - center).normalized();
            let stand_off = planet.radius() + 400_000.;
            f.pos = center + toward_sun * stand_off;
            let light = f.electricity();
            let scale = (au / (planet.orbit_radius() - stand_off)).powi(2);
            assert!(light.sunlight);
            assert_eq!(light.capacity, 5184.);
            assert!((light.generation - 0.11 - (2.5 + 0.03715) * scale).abs() < 1e-10);
            if planet == Body::Mars {
                assert!((0.03715 * scale - 0.016).abs() < 0.00001);
            }
            f.pos = center - toward_sun * stand_off;
            let dark = f.electricity();
            assert!(!dark.sunlight);
            assert_eq!(dark.generation, 0.11);
        }
    }

    #[test]
    fn aster_turns_boosterless_kestrel_at_a_tenth_degree_per_second_squared() {
        // First cut in orbit leaves the core full. Measure a manual
        // command with no engine, jet, SAS or aerodynamic contribution.
        let mut full = Flight::try_new(&Craft::default()).unwrap();
        full.orbit_test();
        assert!(full.stage());
        full.set_sas(false);
        full.set_rcs(false);
        assert!(!full.under_thrust() && !full.in_atmosphere());
        let initial = full.angular_velocity();
        full.steer(1., -1., 0.);
        full.step(CONTROL_DT);
        let acceleration = (full.angular_velocity() - initial) * (1. / CONTROL_DT);
        // On the normal ascent the core has already spent fuel when the
        // boosters drop. Isolate the wheel term using that live inertia.
        let mut ascent = Flight::try_new(&Craft::default()).unwrap();
        ascent.set_autopilot(true);
        ascent.launch();
        for _ in 0..60 * 90 {
            ascent.step(CONTROL_DT);
            if ascent.stages().len() == 2 {
                break;
            }
        }
        assert_eq!(ascent.stages().len(), 2);
        let bus = ascent.electricity();
        let inertia = ascent.airframe.properties(&ascent.stages).inertia;
        let after = inertia.inverse.apply(bus.wheels * bus.wheel_scale());
        for (label, a) in [("full", acceleration), ("after boost", after)] {
            eprintln!(
                "{label} pitch {:.5} yaw {:.5} deg/s²",
                a.x.to_degrees(),
                a.z.to_degrees()
            );
            for value in [a.x, a.z] {
                assert!((value.to_degrees() - 0.1).abs() < 0.012, "{label}: {a:?}");
            }
        }
        assert!((after.y.to_degrees() - 0.1).abs() < 0.025);
    }

    #[test]
    fn manual_wheels_spend_only_delivered_torque_and_stop_at_empty() {
        let mut tank = orbit("Ba");
        tank.steer(1., 0., 0.);
        tank.step(CONTROL_DT);
        assert_eq!(tank.angular_momentum(), Vec3::ZERO);
        let mut f = orbit("PaWa");
        f.steer(1., 0., 0.);
        f.step(CONTROL_DT);
        assert!((f.angular_momentum().len() - 15600. * CONTROL_DT).abs() < 1e-9);
        assert!((f.electricity().charge - (30. - 0.61 * CONTROL_DT)).abs() < 1e-9);
        f.bus.charge[0] = 0.;
        let l = f.angular_momentum();
        f.step(CONTROL_DT);
        assert!(!f.has_control());
        assert_eq!(f.angular_momentum(), l);
        assert_eq!(f.electricity().charge, 0.);
    }

    #[test]
    fn probe_in_shadow_reboots_in_sunlight_and_ignores_unpowered_commands() {
        let mut f = orbit("PaBaDa 1,90,0,1,0,0,Sa");
        f.pos = Vec3::Y * -(EARTH_RADIUS + 100000.);
        f.vel = f.vel * -1.;
        f.bus.charge[0] = 0.001;
        f.step(0.02);
        assert!(!f.sunlit());
        assert!(!f.has_control());
        f.set_throttle(1.);
        assert_eq!(f.throttle, 0.);
        f.pos = f.pos * -1.;
        f.vel = f.vel * -1.;
        f.coast = None;
        assert!(f.sunlit());
        f.step(1.);
        assert!(f.has_control());
        assert!((f.electricity().charge - 1.5).abs() < 0.00015);
        let lit = f.electricity().generation;
        f.set_throttle(1.);
        assert_eq!(f.throttle, 1.);
        assert!((f.electricity().generation - lit - 0.6).abs() < 1e-9);
    }

    #[test]
    fn coast_and_stage_keep_only_the_retained_batteries_and_cabins() {
        let mut f = orbit("PaEaLaVa");
        assert_eq!(f.electricity().seats, 4);
        f.step(100.);
        let e = f.electricity();
        assert!((e.charge - 520.).abs() < 1e-8);
        let before = f.part_charge(0);
        assert!(f.stage());
        assert_eq!(f.electricity().charge, before);
        assert_eq!(f.electricity().capacity, 30.);
        assert_eq!(f.electricity().seats, 0);
        let mut pod = orbit("AaVa");
        pod.bus.charge[0] = 0.;
        assert!(pod.has_control());
        assert_eq!(pod.electricity().seats, 7);
        assert_eq!(pod.electricity().wheel_scale(), 0.);
    }
}
