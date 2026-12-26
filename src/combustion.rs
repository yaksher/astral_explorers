//! Service damaged tanks and burst charges only after all bodies have reached the same accepted
//! epoch. A pulse may open more tanks, but it cannot compact physical slots.
//! The resource inventory is the sole authority. No reads from effect history.
use super::*;
use crate::craft::routing::{Rupture, combustible};

impl Flight {
    pub(super) fn stages_charge(&self, row: usize) -> bool {
        let g = self.group(row);
        g.instances.iter().enumerate().any(|(slot, v)| {
            v.part.spec().burst_energy > 0.
                && g.actions.contains(&v.index)
                && self.layout.routing.charged(self.ground.hulls[row].id(slot))
        })
    }

    // Fire the command on the intact assembly. A simultaneous separation
    // then takes the running timer with the actual item.
    pub(super) fn arm_charges(&mut self, row: usize) {
        for i in 0..self.display_group().instances.len() {
            let v = self.display_group().instances[i];
            if v.part.spec().burst_energy > 0. && self.group(row).actions.contains(&v.index) {
                let id = self.hardware_id(i);
                self.layout
                    .routing
                    .arm(id, (self.time + 1.).max(self.time.next_up()));
            }
        }
    }

    fn ruptures_from(&self, first: usize) -> impl Iterator<Item = (usize, usize, Rupture)> + '_ {
        self.ships()
            .enumerate()
            .skip(first)
            .filter(|&(id, _)| !self.sealed_companion(id))
            .flat_map(|(id, ship)| {
                ship.layout
                    .routing
                    .ruptures(ship.stages.len() - 1)
                    .map(move |(slot, event)| (id, slot, event))
            })
            .chain(
                self.debris
                    .iter()
                    .enumerate()
                    .skip(first.saturating_sub(self.companions.len() + 1))
                    .flat_map(move |(i, d)| {
                        d.ruptures()
                            .map(move |(slot, event)| (i + 1 + self.companions.len(), slot, event))
                    }),
            )
    }

    pub(super) fn release_reason(&self) -> Option<&'static str> {
        self.ruptures_from(0)
            .next()
            .map(|(_, _, event)| match event {
                Rupture::Countdown(_) | Rupture::Discharge => "Burst charge",
                _ => "Tank rupture",
            })
    }

    pub fn rupturing(&self) -> bool {
        self.release_reason().is_some()
    }

    // Gather both in one pass, even in a debris field. Counting timers as
    // open would miss an early discharge and advance past the impact.
    pub(super) fn release_window(&self) -> (usize, f64) {
        let mut open = 0;
        let mut next = f64::INFINITY;
        for (_, _, event) in self.ruptures_from(0) {
            match event {
                Rupture::Countdown(at) => next = next.min(at),
                _ => open += 1,
            }
        }
        (open, next)
    }

    pub fn charge_remaining(&self) -> Option<f64> {
        let (_, at) = self.release_window();
        at.is_finite().then_some((at - self.time).max(0.))
    }

    /// Remains unchanged by staging and fracture. Before any inventory
    /// is vented a rise means the current solver pass opened a new shell.
    pub(super) fn rupture_count(&self) -> usize {
        self.ruptures_from(0).filter(|(_, _, e)| e.open()).count()
    }

    pub(super) fn open_releases(&self) -> usize {
        self.layout
            .routing
            .ruptures(self.stages.len() - 1)
            .filter(|(_, e)| e.open())
            .count()
    }

    fn source(&self, body: usize, slot: usize) -> (Part, Event) {
        let view = self.collider(body);
        let (part, center) = view.hull.release_site(slot);
        let arm = view.basis.world(center - view.props.center);
        (
            part,
            Event {
                id: 0,
                time: self.time,
                pos: view.pos + arm,
                vel: view.vel + view.spin.cross(arm),
                cockpit: body == 0,
                radius: view.hull.release_radius(slot),
                cue: Cue::Fire { part },
            },
        )
    }

    pub(super) fn vent(&mut self, body: usize, slot: usize, rate: f64) {
        let (part, mut e) = self.source(body, slot);
        let view = self.collider(body);
        let direction = view.basis.world(view.hull.member_right(slot));
        let edge = direction * f64::from(e.radius);
        e.pos = e.pos + edge;
        e.vel = e.vel + view.spin.cross(edge);
        e.cue = Cue::Leak {
            part,
            direction,
            rate,
        };
        self.feedback.share(&mut self.companions, &[body], e);
    }

    pub(super) fn combust(&mut self, dt: f64) {
        if !self.rupturing() {
            return;
        }
        // One dose per already burning tank. A full shell empties in 1.2 s.
        // Inert leftovers also escape but contribute no impulse or fire.
        let mut batch = blast::Batch::default();
        let burning: Vec<_> = self
            .ruptures_from(0)
            .filter_map(|(body, slot, r)| match r {
                Rupture::Gradual(amounts, mix) if dt > 0. => Some((body, slot, amounts, mix)),
                _ => None,
            })
            .collect();
        for (body, slot, amounts, mix) in burning {
            let (part, e) = self.source(body, slot);
            let mass = amounts.iter().sum::<f64>();
            let rate = self.collider(body).hull.release_capacity(slot) / 1.2;
            let spent = self.drain_tank(body, slot, rate * dt / mass);
            let kg = released_fuel(part, spent, mix);
            if (self.time * 10.).floor() > ((self.time - dt) * 10.).floor() || spent == amounts {
                if kg > 0. {
                    self.feedback.share(&mut self.companions, &[body], e);
                } else {
                    self.vent(body, slot, rate);
                }
            }
            self.burst(&mut batch, body, slot, kg, false);
        }

        // Drain before delivery. Even a closed cycle of secondary failures
        // can therefore produce at most one burst per original physical item.
        // Detached tanks outlive their launch vehicles. The number of
        // pilots no longer gives a bound on the world's inventory.
        let mut terrain = self.terrain.clone();
        let mut first = 0;
        loop {
            let next = self.ruptures_from(first).find(|&(_, _, e)| match e {
                Rupture::Gradual(..) => false,
                Rupture::Countdown(at) => self.time >= at,
                _ => true,
            });
            let Some((body, slot, event)) = next else {
                break;
            };
            // Only this body or a struck recipient can have opened an
            // earlier tank. Resume there to preserve strict roster order.
            let primary = self.collider(body).body;
            let pos = self.source(body, slot).1.pos;
            let before = self.encounters.release;
            first = match event {
                Rupture::Sudden(amounts, mix) => self.sudden(&mut batch, body, slot, amounts, mix),
                Rupture::Countdown(_) | Rupture::Discharge => {
                    self.discharge(&mut batch, body, slot)
                }
                Rupture::Gradual(..) => unreachable!(),
            };
            let after = self.encounters.release;
            if let Some(mark) = ground_damage::explosion(
                &self.terrain,
                primary,
                self.time,
                pos,
                after.released - before.released,
                after.sink() - before.sink(),
            ) {
                mark.apply(&mut terrain);
            }
        }
        // Simultaneous releases all see the same original floor and shielding.
        self.set_terrain(terrain);
    }

    fn discharge(&mut self, batch: &mut blast::Batch, body: usize, slot: usize) -> usize {
        let (part, mut event) = self.source(body, slot);
        let now = self.time;
        let energy = if let Some(ship) = self.ship_mut(body) {
            let id = ship.hardware_id(slot);
            ship.layout.routing.discharge(id, now)
        } else {
            self.piece_mut(body).discharge(slot, now)
        };
        // Drive the common pressure and ejecta model with the equivalent
        // game release. The spent casing keeps its dry mass.
        let kg = energy / blast::BURST_J_PER_KG;
        event.cue = Cue::Explosion { part, kg };
        self.feedback.share(&mut self.companions, &[body], event);
        self.burst(batch, body, slot, kg, true)
    }

    fn sudden(
        &mut self,
        batch: &mut blast::Batch,
        body: usize,
        slot: usize,
        amounts: [f64; 3],
        mix: [f64; 2],
    ) -> usize {
        let (part, mut e) = self.source(body, slot);
        let removed = self.drain_tank(body, slot, 1.);
        assert_eq!(removed, amounts, "rupture must empty its physical tank");
        let kg = released_fuel(part, removed, mix);
        if kg > 0. {
            e.cue = Cue::Explosion { part, kg };
            self.feedback.share(&mut self.companions, &[body], e);
        } else {
            self.vent(body, slot, removed.iter().sum());
        }
        self.burst(batch, body, slot, kg, true)
    }
}

// Local motor inventory is combustible in a solid case. A torn
// electric drive loses the mass of its inert xenon without a flame.
fn released_fuel(part: Part, amounts: [f64; 3], mix: [f64; 2]) -> f64 {
    if part.spec().ion_kw > 0. {
        0.
    } else {
        combustible(amounts, mix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nstar_rupture_vents_inert_xenon_without_fire_or_blast() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 ~02EEa~02FDa").unwrap()).unwrap();
        f.orbit_test();
        let before = f.mass();
        f.layout.routing.crush(Slots::one(1));
        f.combust(0.);
        assert!((before - f.mass() - 81.5).abs() < 1e-9);
        assert_eq!(f.propellants(1), Some([0.; 3]));
        assert!(f.events().iter().any(|e| matches!(
            e.cue,
            Cue::Leak {
                part: Part::NSTAR,
                ..
            }
        )));
        assert!(
            f.events()
                .iter()
                .all(|e| !matches!(e.cue, Cue::Fire { .. } | Cue::Explosion { .. }))
        );
        assert!(!f.rupturing());
    }

    fn charge(cut: bool, copies: u8) -> Craft {
        let mut c = Craft::decode(if cut { "KSP7 0 AaEaBa" } else { "KSP7 0 AaBa" }).unwrap();
        let tank = if cut { 2 } else { 1 };
        let mut dry = c.config(tank).unwrap();
        dry.fuel = 0;
        dry.oxidizer = 0;
        c.set_config(tank, dry).unwrap();
        let x = Part::from_code(b'X'.into()).unwrap();
        let mount = c.attach(x, tank, 90, 0, copies).unwrap();
        if cut {
            c.assign_stage(mount, 1).unwrap()
        } else {
            c
        }
    }

    fn bursts(f: &Flight) -> impl Iterator<Item = &Event> {
        f.events()
            .iter()
            .filter(|e| matches!(e.cue,Cue::Explosion{part,..} if part.spec().burst_energy>0.))
    }

    #[test]
    fn t06_charge_default_and_first_ignition_row() {
        for part in [Part::from_code(b'X'.into()).unwrap(), Part::Nova] {
            for first_row in [false, true] {
                let mut c = Craft::decode("KSP7 0 AaBa").unwrap();
                let mut dry = c.config(1).unwrap();
                dry.fuel = 0;
                dry.oxidizer = 0;
                c.set_config(1, dry).unwrap();
                let mount = c.attach(part, 1, 90, 0, 1).unwrap();
                assert_eq!(c.stage_rows()[0], [mount]);
                assert!(!c.stage_rows()[1].contains(&mount));
                if first_row {
                    c = c.assign_stage(mount, 1).unwrap();
                    assert!(c.stage_rows()[1].contains(&mount));
                }
                {
                    use crate::pilot::Command;
                    use crate::recording::{Recording, Session, Start};
                    let mut live = Session::recorded(c.clone(), Start::Orbit(Body::Earth)).unwrap();
                    for _ in 0..20 {
                        live.tick();
                    }
                    if !first_row {
                        live.command(Command::Stage);
                    }
                    for _ in 0..62 {
                        live.tick();
                    }
                    let bytes = live.recording().unwrap().encode().unwrap();
                    let replay = Recording::decode(&bytes).unwrap().resume().unwrap();
                    assert_eq!(live.run().sim.events(), replay.run().sim.events());
                    assert_eq!(bursts(&replay.run().sim).count(), 1);
                }
                let mut f = Flight::try_new(&c).unwrap();
                f.orbit_test();
                assert_eq!(f.charge_remaining(), first_row.then_some(1.));
                f.step_to(0.33);
                if !first_row {
                    assert_eq!(f.charge_remaining(), None);
                    assert!(f.stage());
                    assert_eq!(f.charge_remaining(), Some(1.));
                }
                let deadline = if first_row { 1. } else { 1.33 };
                f.step_to(deadline - 0.001);
                assert_eq!(bursts(&f).count(), 0);
                f.step_to(deadline + 0.001);
                let event = bursts(&f).next().unwrap();
                assert!((event.time - deadline).abs() < 1e-9);
                assert_eq!(bursts(&f).count(), 1);
            }
        }
    }

    #[test]
    fn nova_charge_reaches_a_neighbor_at_the_fleet_orbit_spacing() {
        let mut carrier = Craft::decode("KSP7 0 AaBa").unwrap();
        let mut dry = carrier.config(1).unwrap();
        dry.fuel = 0;
        dry.oxidizer = 0;
        carrier.set_config(1, dry).unwrap();
        let target = carrier.clone();
        carrier.attach(Part::Nova, 1, 90, 0, 1).unwrap();
        let mut world = Flight::formation(&carrier, Site::Orbit).unwrap();
        world.add_ship(&target, Site::Orbit).unwrap();
        assert!(((world.pos - world.companions[0].pos).len() - 80.).abs() < 0.01);
        let mut control = world.clone();
        control.step_to(1.001);
        let intact = &control.companions[0];
        assert!(world.stage());
        for receiver in [0, 1] {
            let mut f = world.clone();
            f.focus_ship(1 - receiver).unwrap();
            f.step_to(1.001);
            let ship = f.ship(receiver).unwrap();
            assert!(ship.impact_damage().iter().any(|&d| d > 0));
            assert!((ship.vel - intact.vel).dot(ship.pos - f.ship(1 - receiver).unwrap().pos) > 0.);
            assert!(
                (0..2).any(
                    |i| ship.part_heat(i).unwrap().kelvin > intact.part_heat(i).unwrap().kelvin
                )
            );
            assert_eq!(
                f.encounters.release.released,
                Part::Nova.spec().burst_energy
            );
            assert!(f.encounters.release.sink() >= -1e-6);
            f.step_to(1.02);
            assert_eq!(bursts(&f).count(), 1);
            assert_eq!(f.encounters.release.released, 0.);
        }
    }

    #[test]
    fn nova_charge_extends_the_visible_release_without_spending_twice() {
        for part in [Part::from_code(b'X'.into()).unwrap(), Part::Nova] {
            let mut c = Craft::decode("KSP7 0 AaBa").unwrap();
            let mut dry = c.config(1).unwrap();
            dry.fuel = 0;
            dry.oxidizer = 0;
            c.set_config(1, dry).unwrap();
            c.attach(part, 1, 90, 0, 1).unwrap();
            let mut f = Flight::try_new(&c).unwrap();
            f.orbit_test();
            let mut target = Debris::unfired(
                &Flight::try_new(&Craft::decode("KSP7 0 Ba").unwrap()).unwrap(),
                f.attitude.basis,
            );
            let v = f.collider(0);
            let arm = v.basis.world(v.hull.member(2).1 - v.props.center);
            target.pos = f.pos
                + arm
                + v.basis
                    .world(v.hull.member_right(2).cross(v.hull.member_axis(2)))
                    * 12.;
            target.vel = f.vel;
            f.debris.push(target);
            assert!(f.stage());
            f.step_to(1.0001);
            assert_eq!(bursts(&f).count(), 1);
            let budget = f.encounters.release;
            assert_eq!(budget.released, part.spec().burst_energy);
            assert!(budget.sink() >= -1e-6);
            assert_eq!(f.debris[0].impact_damage()[0] > 0, part == Part::Nova);
            f.step_to(1.01);
            assert_eq!(bursts(&f).count(), 1);
        }
    }

    #[test]
    fn t06_charge_countdown_survives_other_coasting_hulls() {
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let mut f = Flight::formation(&tank, Site::Orbit).unwrap();
        for craft in [&tank, &charge(false, 1), &tank] {
            let id = f.add_ship(craft, Site::Orbit).unwrap();
            f.ship_mut(id).unwrap().set_sas(false);
        }
        f.set_sas(false);
        for _ in 0..4 {
            f.step(CONTROL_DT);
        }
        assert!(f.sealed_companion(1) && f.sealed_companion(3));
        assert!(f.companions[1].stage());
        let deadline = f.time + 1.;
        for _ in 0..4 {
            f.step(CONTROL_DT);
            assert_eq!(f.release_window(), (0, deadline));
            assert_eq!(f.ruptures_from(2).next().unwrap().0, 2);
            assert!(f.ruptures_from(3).next().is_none());
        }
        f.step_to(deadline);
        assert_eq!(f.time, deadline);
        assert_eq!(f.charge_remaining(), None);
        assert_eq!(bursts(&f.companions[1]).next().unwrap().time, deadline);
    }

    #[test]
    fn t06_charge_spends_each_copy_once_at_its_exact_deadline() {
        let mut f = Flight::try_new(&charge(false, 2)).unwrap();
        f.orbit_test();
        f.step(0.000123);
        let end = f.time + 1.;
        assert!(f.stage());
        assert_eq!(f.time_warp_limit(), (1., "Burst charge"));
        assert_eq!(f.rupture_count(), 0);
        assert_eq!(f.charge_remaining(), Some(1.));
        f.step_to(end - 0.00031);
        assert_eq!(bursts(&f).count(), 0);
        f.step_to(end + 0.001);
        let release = f.encounters.release;
        let x = Part::from_code(b'X'.into()).unwrap();
        assert_eq!(release.released, 2. * x.spec().burst_energy);
        assert!(release.sink() >= -1e-7);
        assert!(bursts(&f).all(|e| e.time == end && e.cockpit));
        assert!(!f.rupturing());
        f.step(0.02);
        assert_eq!(bursts(&f).count(), 2);
    }

    #[test]
    fn t06_charge_separates_on_the_arming_row() {
        let mut f = Flight::try_new(&charge(true, 1)).unwrap();
        f.orbit_test();
        assert!(f.stage());
        assert!(matches!(
            f.ruptures_from(0).next(),
            Some((1, _, Rupture::Countdown(_)))
        ));
        f.step_to(1.01);
        let e = bursts(&f).next().unwrap();
        assert!(!e.cockpit);
        assert_eq!(e.time, 1.);
        assert_eq!(bursts(&f).count(), 1);
        assert!(!f.rupturing());
    }

    #[test]
    fn t06_charge_failure_preempts_the_deadline() {
        for staged in [false, true] {
            let mut f = Flight::try_new(&charge(false, 1)).unwrap();
            f.orbit_test();
            if staged {
                assert!(f.stage());
            }
            f.step(0.25);
            f.strike(intercraft::Strike {
                slot: 2,
                arm: Vec3::ZERO,
                impulse: Vec3::ZERO,
                joules: 0.,
                work: 1e6,
            });
            assert_eq!(f.rupture_count(), 1);
            f.combust(0.);
            assert_eq!(bursts(&f).next().unwrap().time, 0.25);
            assert!(!f.rupturing());
            f.step_to(1.01);
            assert_eq!(bursts(&f).count(), 1);
        }
    }

    fn tank() -> Craft {
        Craft::decode("KSP7 0 Ba").unwrap()
    }

    fn damage(f: &mut Flight, fraction: f64) {
        f.strike(intercraft::Strike {
            slot: 0,
            arm: Vec3::ZERO,
            impulse: Vec3::ZERO,
            joules: 0.,
            work: Part::Tank.spec().impact * fraction,
        });
    }

    fn approach(speed: f64) -> Flight {
        let mut f = Flight::try_new(&tank()).unwrap();
        f.rendezvous_test(&tank(), Approach::Formation).unwrap();
        f.pos = Vec3::Y * (EARTH_RADIUS + 665_000.);
        f.vel = Vec3::Y * speed;
        f.debris[0].pos = f.pos + Vec3::Y * (5. * speed + f64::from(Part::Tank.spec().width));
        f.debris[0].vel = Vec3::ZERO;
        f
    }

    // Each initially failed tank can open just its intact neighbor. Put
    // the receiver first so a forward-only scan would miss the return burst.
    fn tank_pairs(count: usize) -> Flight {
        let mut f = approach(0.);
        f.pos = Vec3::Y * (EARTH_RADIUS + 100.);
        let seed = f.debris.pop().unwrap();
        f.debris.reserve(2 * count);
        for i in 1..=count {
            let mut low = seed.clone();
            low.pos = f.pos + Vec3::X * (40. * i as f64);
            // The long row extends 20 km from the pad. A fixed deck
            // height would put some pairs inside the surrounding hills.
            low.pos.y += f.terrain.height(f.body, low.pos.normalized(), f.time);
            let mut high = low.clone();
            high.pos = low.pos + Vec3::Y * (f64::from(Part::Tank.spec().width) + 0.35);
            high.strike(intercraft::Strike {
                slot: 0,
                arm: Vec3::ZERO,
                impulse: Vec3::ZERO,
                joules: 0.,
                work: Part::Tank.spec().impact * 2.,
            });
            f.debris.extend([low, high]);
        }
        assert_eq!(f.rupture_count(), count);
        f
    }

    #[test]
    fn t06_simultaneous_tanks_include_earlier_slots_and_spend_each_source_once() {
        let mut f = tank_pairs(100);
        let initial = f.time;
        f.combust(0.);
        assert_eq!(f.rupture_count(), 0);
        assert_eq!(f.time, initial);
        let last = *f.events().last().unwrap();
        assert_eq!(last.id, 200);
        assert!(f.events().len() < 200);
        assert_eq!(last.pos, f.debris[198].pos);
        assert!(f.debris.iter().all(|d| d.mass() == Part::Tank.spec().dry));
        for pair in f.debris.chunks_exact(2) {
            assert!(pair[0].vel.y < 0. && pair[1].vel.y > 0.);
        }
        f.combust(CONTROL_DT);
        assert_eq!(f.events().last(), Some(&last));
    }

    #[test]
    fn t06_shuffled_chain_matches_full_search_with_screening() {
        for height in [100., 100_000.] {
            let mut f = tank_pairs(32);
            f.pos = Vec3::Y * (EARTH_RADIUS + height);
            let n = f.debris.len();
            // Mixed starts, screen distances and later hits to lower IDs.
            // The widest axis here is independent of roster order.
            for (i, d) in f.debris.iter_mut().enumerate() {
                let lane = i / 4;
                let x = ((i % 4) as f64 - 1.) * (f64::from(Part::Tank.spec().height) + 0.35);
                d.pos = f.pos + Vec3::Z * (40. * (1 + lane) as f64) + Vec3::X * x;
            }
            for i in 0..n {
                f.debris.swap(i, (37 * i + 7) % n);
            }
            let mut reference = f.clone();
            loop {
                let next = reference
                    .ruptures_from(0)
                    .find(|r| matches!(r.2, Rupture::Sudden(..)));
                let Some((id, slot, Rupture::Sudden(fuel, mix))) = next else {
                    break;
                };
                // A fresh batch forces a complete search on every release.
                reference.sudden(&mut blast::Batch::default(), id, slot, fuel, mix);
            }
            f.combust(0.);
            assert_eq!(f.events(), reference.events());
            for (d, other) in f.debris.iter().zip(&reference.debris) {
                assert_eq!(d.sample(), other.sample());
                assert_eq!(d.impact_damage(), other.impact_damage());
                assert_eq!(d.angular_momentum(), other.angular_momentum());
                assert_eq!(d.propellants(0), other.propellants(0));
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "release timing of simultaneous primary and secondary failures"]
    fn rupture_population() {
        for count in [1, 8, 50, 100, 250, 500] {
            let initial = tank_pairs(count);
            let mut f = initial.clone();
            let mut costs = [0; 15];
            for ns in &mut costs {
                f.clone_from(&initial);
                let start = thread_clock::thread_ns();
                f.combust(0.);
                *ns = thread_clock::thread_ns() - start;
                assert_eq!(f.events().last().unwrap().id, 2 * count as u64);
                assert!(f.debris.iter().all(|d| d.mass() == Part::Tank.spec().dry));
            }
            costs.sort_unstable();
            let drift: f64 = f.debris.iter().map(|d| d.vel.y.abs()).sum();
            println!(
                "{} tanks, total speed {:.9} m/s, median {:.4} ms, max {:.4} ms",
                2 * count,
                drift,
                costs[7] as f64 * 1e-6,
                costs[14] as f64 * 1e-6
            );
        }
    }

    #[test]
    fn a_burst_on_the_tick_boundary_does_not_hold_the_wreck_still() {
        let mut f = approach(48.);
        let start = 13.;
        f.time = start;
        f.debris[0].time = start;
        f.debris[0].pos = f.pos + Vec3::Y * f64::from(Part::Tank.spec().width);
        let mut warp = f.clone();
        warp.time_warp_to(start + 1., 1000.);
        assert_eq!(warp.time, start);
        assert_eq!(warp.status, Status::Crashed);
        f.step(CONTROL_DT);
        assert_eq!(f.status, Status::Crashed);
        assert_eq!(f.time, start + CONTROL_DT);
        assert_eq!(f.debris[0].time, f.time);
        assert_eq!(f.collision_starts()[0].time, start);
        assert_eq!(f.propellants(0), Some([0.; 3]));
    }

    #[test]
    fn warp_hit_only_spends_the_preexisting_leak_before_contact() {
        let mut first = approach(12.);
        first.time_warp_to(8., 1000.);
        assert!(first.leaking() && !first.rupturing());
        assert_eq!(first.mass(), Part::Tank.spec().dry + Part::Tank.spec().fuel);
        assert_eq!(first.debris[0].mass(), first.mass());
        let mut intact = approach(48.);
        intact.time_warp_to(8., 1000.);
        assert_eq!(
            intact
                .events()
                .iter()
                .filter(|e| matches!(e.cue, Cue::Explosion { .. }))
                .count(),
            2
        );
        let mut f = approach(48.);
        damage(&mut f, 0.5);
        let rate = f.leak_rate(0, 0);
        f.time_warp_to(8., 1000.);
        assert!((4.99..5.01).contains(&f.time));
        assert_eq!(f.collision_starts()[0].time, f.time);
        assert!(f.rupturing());
        let expected = Part::Tank.spec().fuel - rate * f.time;
        let remaining = f.propellants(0).unwrap().iter().sum::<f64>();
        assert!(
            (remaining - expected).abs() < 1e-7,
            "{remaining} {expected}"
        );
        f.step(CONTROL_DT);
        let later = f.propellants(0).unwrap().iter().sum::<f64>();
        assert!((remaining - later - Part::Tank.spec().fuel * CONTROL_DT / 1.2).abs() < 1e-7);
    }

    #[test]
    fn a_long_step_contains_separate_burn_pulses() {
        let mut f = Flight::try_new(&tank()).unwrap();
        f.orbit_test();
        damage(&mut f, 0.6);
        damage(&mut f, 0.5);
        let mut reference = f.clone();
        f.step(0.4);
        for _ in 0..24 {
            reference.step(CONTROL_DT);
        }
        assert!((f.mass() - reference.mass()).abs() < 1e-8);
        let fires = f
            .events()
            .iter()
            .filter(|v| matches!(v.cue, Cue::Fire { .. }))
            .collect::<Vec<_>>();
        assert!(fires.len() >= 3 && fires[0].time < 0.12);
    }

    #[test]
    fn ground_slam_consumes_the_charge_once_and_pushes_a_nearby_body() {
        let mut f = Flight::try_new(&tank()).unwrap();
        let pad = f.pos;
        let charge = Part::Tank.spec().fuel;
        f.rendezvous_test(&tank(), Approach::Formation).unwrap();
        f.attitude.basis.nose = Vec3::Y;
        f.attitude.basis.right = Vec3::X;
        f.pos = pad + Vec3::Y * 0.03;
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 42.;
        f.debris[0].pos = f.pos + Vec3::X * 5. + Vec3::Y * 1.;
        f.debris[0].vel = f.body.surface_velocity(f.debris[0].pos);
        let mut replay = f.clone();
        for tick in 1..=4 {
            let time = f64::from(tick) * CONTROL_DT;
            f.step_to(time);
            replay.step_to(time);
            assert_eq!(f.events(), replay.events());
            assert_eq!(f.vel, replay.vel);
            if tick == 1 {
                assert!(f.propellants(0).unwrap()[0] > 0.);
                assert_eq!(f.debris[0].impact_damage()[0], 0);
            }
        }
        assert_eq!(f.propellants(0), Some([0.; 3]));
        assert!(f.debris[0].vel.x > EARTH_RADIUS * f.body.angular_speed() + 0.1);
        assert!(f.debris[0].impact_damage()[0] > 0);
        assert!(f.events().iter().any(|e| e.cockpit
            && matches!(e.cue, Cue::Explosion { kg, .. } if (kg - charge).abs() < 1e-6)));
        f.step(CONTROL_DT);
        assert_eq!(
            f.events()
                .iter()
                .filter(|e| matches!(e.cue, Cue::Explosion { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn t06_a_collapsing_end_spends_only_the_remaining_mixture() {
        let mut loaded = Flight::try_new(&tank()).unwrap();
        loaded.launch();
        loaded.set_throttle(0.);
        loaded.pos = loaded.pos + Vec3::Y * (0.001 - loaded.altitude());
        loaded.vel = loaded.body.surface_velocity(loaded.pos) - Vec3::Y * 48.;
        for leaking in [true, false] {
            let mut f = loaded.clone();
            if leaking {
                damage(&mut f, 0.98);
                damage(&mut f, 0.03);
                assert!(f.rupturing());
            }
            let initial = combustible(
                f.propellants(0).unwrap(),
                f.part_supply(0).unwrap().tank_mix,
            );
            let blast = |f: &Flight| {
                f.events()
                    .iter()
                    .filter_map(|e| {
                        if let Cue::Explosion { kg, .. } = e.cue {
                            Some(kg)
                        } else {
                            None
                        }
                    })
                    .sum::<f64>()
            };
            f.step_to(CONTROL_DT);
            if f.time < CONTROL_DT {
                f.step_to(CONTROL_DT);
            }
            assert_eq!(blast(&f), 0.);
            assert!(f.part_crush()[0].axial < Part::Tank.crush_depth());
            for tick in 2..=20 {
                f.step_to(f64::from(tick) * CONTROL_DT);
            }
            let kg = blast(&f);
            assert!(kg > 0. && kg <= initial);
            assert_eq!(kg < initial, leaking, "{kg} {initial}");
            assert!(f.part_crush()[0].axial > Part::Tank.crush_depth());
            assert_eq!(f.mass(), Part::Tank.spec().dry);
            assert!(!f.rupturing());
            f.step(0.5);
            assert_eq!(blast(&f), kg);
        }
    }

    #[test]
    fn gradual_burn_uses_the_placed_tank_size() {
        for shape in ["2.5:2.5:3.5", "1.28:0.45:1.8"] {
            let c = Craft::decode(&format!("KSP15 0 Ba[{shape}:M]")).unwrap();
            let mut f = Flight::try_new(&c).unwrap();
            f.orbit_test();
            let before = f.propellants(0).unwrap();
            damage(&mut f, 0.98);
            damage(&mut f, 0.03);
            assert!(f.rupturing());
            f.step(0.3);
            let partial = f.propellants(0).unwrap();
            for i in 0..2 {
                assert!((partial[i] - 0.75 * before[i]).abs() < 1e-8);
            }
            f.step(0.91);
            assert_eq!(f.propellants(0), Some([0.; 3]));
            assert!(!f.rupturing());
        }
    }

    #[test]
    fn a_leaking_tank_burns_out_in_stages_and_cannot_redetonate() {
        let mut f = Flight::try_new(&tank()).unwrap();
        f.orbit_test();
        damage(&mut f, 0.98);
        f.step(0.12);
        assert!(f.events().iter().any(|e| matches!(e.cue, Cue::Leak { .. })));
        let leaked = f.mass();
        damage(&mut f, 0.03);
        assert!(f.rupturing() && !f.leaking());
        assert_eq!(f.time_warp_limit().0, 1.);
        f.step(0.1);
        assert!(f.mass() < leaked && f.mass() > 2000.);
        assert!(f.events().iter().any(|e| matches!(e.cue, Cue::Fire { .. })));
        damage(&mut f, 2.);
        for _ in 0..80 {
            f.step(CONTROL_DT);
            assert!(
                !f.events()
                    .iter()
                    .any(|e| matches!(e.cue, Cue::Explosion { .. }))
            );
        }
        assert_eq!(f.mass(), Part::Tank.spec().dry);
        assert!(!f.rupturing());
    }

    #[test]
    fn fire_spreads_only_to_loaded_tanks_and_does_not_read_the_effect_buffer() {
        let mut f = Flight::try_new(&tank()).unwrap();
        f.rendezvous_test(&tank(), Approach::Formation).unwrap();
        f.pos = Vec3::Y * (EARTH_RADIUS + 100.);
        f.debris[0].pos = f.pos + Vec3::Y * (f64::from(Part::Tank.spec().width) + 0.35);
        damage(&mut f, 2.);
        let mut clean = f.clone();
        clean.feedback = Default::default();
        for world in [&mut f, &mut clean] {
            world.combust(CONTROL_DT);
            assert_eq!(
                world
                    .events()
                    .iter()
                    .filter(|e| matches!(e.cue, Cue::Explosion { .. }))
                    .count(),
                2
            );
            assert_eq!(world.debris[0].mass(), Part::Tank.spec().dry);
            assert!(!world.rupturing());
        }
        assert_eq!(f.vel, clean.vel);
        assert_eq!(f.debris[0].vel, clean.debris[0].vel);
    }

    #[test]
    fn missing_oxidizer_vents_without_an_explosion() {
        let mut c = tank();
        c.set_config(
            0,
            crate::craft::Config {
                oxidizer: 0,
                ..Default::default()
            },
        )
        .unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        damage(&mut f, 2.);
        f.step(CONTROL_DT);
        assert_eq!(f.mass(), Part::Tank.spec().dry);
        assert!(f.events().iter().any(|e| matches!(e.cue, Cue::Leak { .. })));
        assert!(
            !f.events()
                .iter()
                .any(|e| matches!(e.cue, Cue::Explosion { .. }))
        );
    }
}
