//! Loss of propellant through damaged shells. A leak removes mass at the
//! local material velocity, with no directed exhaust or free thrust.
use super::*;

impl Flight {
    fn slot_count(&self, body: usize) -> usize {
        if let Some(ship) = self.ship(body) {
            ship.impact_damage().len()
        } else {
            self.piece(body).instances().len()
        }
    }

    /// Kilograms per second. As with collisions,
    /// body zero is the pilot or wreck. A fully failed shell is accounted
    /// for by its rupture alone, including when heat was the cause.
    fn partial_leak(&self, body: usize, slot: usize) -> Option<f64> {
        let (part, impact, heat) = if let Some(ship) = self.ship(body) {
            let impact = *ship.impact_damage().get(slot)?;
            (
                ship.display_group().instances[slot].part,
                impact,
                ship.part_heat(slot)?,
            )
        } else {
            let piece = self.debris.get(body - 1 - self.companions.len())?;
            (
                piece.instances().get(slot)?.part,
                piece.impact_damage()[slot],
                piece.part_heat(slot)?,
            )
        };
        let damage = (f64::from(impact) * 0.01).max(heat.damage);
        if damage <= 0. || damage >= 1. || part.spec().fuel == 0. {
            return None;
        }
        let [fuel, oxidizer, local] = if let Some(ship) = self.ship(body) {
            ship.propellants(slot)?
        } else {
            self.piece(body).propellants(slot)?
        };
        // Gameplay tuning: a half-damaged tank loses one full load in
        // a minute. Both liquids vent in their actual remaining ratio.
        let capacity = self.collider(body).hull.release_capacity(slot);
        let rate = capacity * damage * damage / 15.;
        (fuel + oxidizer > 0. || local > 0. && part.spec().ion_kw > 0.).then_some(rate)
    }

    /// Partial liquid or xenon leak in kg/s at one physical slot of one body.
    pub fn leak_rate(&self, body: usize, slot: usize) -> f64 {
        self.partial_leak(body, slot).unwrap_or(0.)
    }

    pub fn leaking(&self) -> bool {
        (0..self.body_count()).any(|body| {
            (0..self.slot_count(body)).any(|slot| self.partial_leak(body, slot).is_some())
        })
    }

    fn incoming_leak(&mut self, body: usize, slot: usize) -> &mut f64 {
        if body <= self.companions.len() {
            let ship = self.ship_mut(body).unwrap();
            let id = ship.ground.hulls[ship.stages.len() - 1].id(slot);
            ship.layout.routing.incoming_leak(id)
        } else {
            self.piece_mut(body).incoming_leak(slot)
        }
    }

    /// A coast can end on first contact. Snapshot the incoming rate with
    /// the inventory, as a cut can change both body and slot before debit.
    pub(super) fn begin_leaks(&mut self) -> bool {
        let mut any = false;
        for body in 0..self.body_count() {
            for slot in 0..self.slot_count(body) {
                if let Some(rate) = self.partial_leak(body, slot) {
                    *self.incoming_leak(body, slot) = rate;
                    any = true;
                }
            }
        }
        any
    }

    fn debit(&mut self, body: usize, slot: usize, fraction: f64) -> [f64; 3] {
        if body <= self.companions.len() {
            let ship = self.ship_mut(body).unwrap();
            let id = ship.ground.hulls[ship.stages.len() - 1].id(slot);
            let vent = ship.layout.routing.drain(id, fraction);
            ship.stress.pulse_loss += ship.ground.pending[slot].vent(vent.retained);
            vent.removed
        } else {
            self.piece_mut(body).debit(slot, fraction)
        }
    }

    /// Only the owning assembly needs its moments and feed plan rebuilt.
    /// Preserve all material positions and spin at this same epoch.
    fn after_drain(&mut self, body: usize) {
        if body > self.companions.len() {
            self.piece_mut(body).after_drain();
        } else if body != 0 {
            self.companions[body - 1].after_drain(0);
        } else {
            let before = self.airframe.properties(&self.stages);
            // Floating equilibrium changes when mass is lost.
            if self.ground.stationary().is_some() && self.attitude.buoyant_rest(before.mass) {
                self.wake();
            }
            let on_pad = self.ground.on_pad() && self.grounded();
            for (row, stage) in self.stages.iter_mut().enumerate() {
                self.layout.routing.update(row, stage);
                self.airframe.set_outputs(row, &stage.outputs);
            }
            // The same deflection has a different mean after a tank
            // drains. Keep the hull where it is when the next material
            // step removes the free translations and rotations.
            self.structure.rebase(&self.stages);
            self.prune_stages();
            self.refresh_valves();
            let after = self.airframe.properties(&self.stages);
            let mut state = State {
                r: self.pos,
                v: self.vel,
            };
            self.attitude.recenter(&mut state, before, after);
            if self.pos != state.r || self.vel != state.v {
                self.coast = None;
            }
            self.pos = state.r;
            self.vel = state.v;
            if self.ground.stationary().is_some() {
                self.park_on_hardware();
            } else if on_pad {
                self.retain_support(after);
            }
        }
        self.recheck_supports();
    }

    /// Remove the given fraction of each remaining component, including
    /// solid propellant on rupture. Return the quantities actually removed.
    pub(super) fn drain_tank(&mut self, body: usize, slot: usize, fraction: f64) -> [f64; 3] {
        let removed = self.debit(body, slot, fraction);
        if removed != [0.; 3] {
            self.after_drain(body);
        }
        removed
    }

    /// Debit the accepted interval only. Refresh once per affected assembly
    /// even when several tanks have been punctured on the same craft.
    pub(super) fn leak(&mut self, dt: f64) {
        let vent = (self.time * 10.).floor() > ((self.time - dt) * 10.).floor();
        for body in 0..self.body_count() {
            let mut changed = false;
            for slot in 0..self.slot_count(body) {
                let rate = std::mem::take(self.incoming_leak(body, slot));
                if rate == 0. || dt <= 0. {
                    continue;
                }
                // Running engines may already have spent some of the supply.
                let [fuel, oxidizer, local] = if let Some(ship) = self.ship(body) {
                    ship.propellants(slot)
                } else {
                    self.piece(body).propellants(slot)
                }
                .unwrap();
                let mass = fuel + oxidizer + local;
                if mass > 0. {
                    if vent {
                        self.vent(body, slot, rate);
                    }
                    changed |= self.debit(body, slot, rate * dt / mass) != [0.; 3];
                }
            }
            if changed {
                self.after_drain(body);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lander() -> Flight {
        Flight::try_new(&Craft::decode("KSP7 0 AaBaDa").unwrap()).unwrap()
    }

    #[test]
    fn centered_loss_preserves_the_original_coast_across_warp() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Ba").unwrap()).unwrap();
        f.orbit_test();
        f.step(1.);
        let epoch = f.coast_epoch().unwrap();
        let mut intact = f.clone();
        f.thermal.seed(
            0,
            PartHeat {
                damage: 0.5,
                ..PartHeat::default()
            },
        );
        f.time_warp_to(61., 10.);
        intact.time_warp_to(61., 10.);
        assert_eq!(f.coast_epoch(), Some(epoch));
        assert_eq!((f.pos, f.vel), (intact.pos, intact.vel));
        assert_eq!(f.propellants(0), Some([0.; 3]));
        assert!(!f.leaking());
    }

    #[test]
    fn fitted_leak_scales_with_capacity_after_identical_damage() {
        for design in [
            "KSP15 0 Ba[2.5:2.5:3.4:M]",
            "KSP15 0 Ba[0.65:1.1:0.9:F]",
            "KSP15 0 Ba[1.22:0.57:2.3:O]",
            "KSP7 0 ~02FDa",
        ] {
            let mut f = Flight::try_new(&Craft::decode(design).unwrap()).unwrap();
            f.orbit_test();
            let mass = |f: &Flight| f.propellants(0).unwrap().iter().sum::<f64>();
            let wet = mass(&f);
            f.thermal.seed(
                0,
                PartHeat {
                    damage: 0.5,
                    ..PartHeat::default()
                },
            );
            assert!((f.leak_rate(0, 0) - wet / 60.).abs() < 1e-8);
            assert!(f.begin_leaks());
            f.leak(15.);
            assert!((mass(&f) - 0.75 * wet).abs() < 1e-8);
        }
    }

    #[test]
    fn thermal_leak_preserves_spinning_hull_pose_and_site_velocity() {
        let mut f = lander();
        f.orbit_test();
        f.step(1.);
        assert!(f.coast_epoch().is_some() && !f.leaking());
        f.attitude.momentum = Vec3::Z * 100.;
        let tip = |f: &Flight| {
            let arm = f.model_tip_offset();
            let spin = f.attitude.basis.world(f.angular_velocity());
            (f.pos + arm, f.vel + spin.cross(arm))
        };
        let (pos, vel) = tip(&f);
        let mass = f.mass();
        let wet = f.propellants(1).unwrap();
        f.thermal.seed(
            1,
            PartHeat {
                damage: 0.5,
                ..PartHeat::default()
            },
        );
        assert!(f.leaking());
        assert!(f.begin_leaks());
        f.leak(15.);
        assert_eq!(f.propellants(1), Some(wet.map(|v| 0.75 * v)));
        assert!((mass - f.mass() - 0.25 * Part::Tank.spec().fuel).abs() < 1e-8);
        assert!((tip(&f).0 - pos).len() < 1e-8);
        assert!((tip(&f).1 - vel).len() < 1e-8);
        assert!(f.coast_epoch().is_none());
        assert_eq!(f.thrust_delta_v, Vec3::ZERO);
        assert_eq!(f.drain_tank(0, 1, 1.), wet.map(|v| 0.75 * v));
        assert!(f.delta_v() == 0. && !f.leaking());
    }

    #[test]
    fn a_rupture_carries_away_the_same_load_on_a_ship_and_a_loose_stage() {
        let mut f = lander();
        f.orbit_test();
        let slot = 1;
        f.strike(intercraft::Strike {
            slot,
            arm: Vec3::X,
            impulse: Vec3::Z * 8_000.,
            joules: 10_000.,
            work: 0.,
        });
        let initial = f.ground.pending[slot];
        let dry = f.display_group().instances[slot].part.spec().dry;
        let mass = dry + f.propellants(slot).unwrap().iter().sum::<f64>();
        f.debris.push(debris::release_whole(&f));
        // A partial leak followed by complete rupture must debit the
        // same budget as an immediate rupture on the detached copy.
        f.drain_tank(0, slot, 0.25);
        f.drain_tank(0, slot, 1.);
        f.drain_tank(1, slot, 1.);
        let retained = dry / mass;
        let p = f.ground.pending[slot];
        assert!((p.force - initial.force * retained).len() < 1e-9);
        assert!(p.torque == initial.torque && p.torque != Vec3::ZERO);
        for (available, loss) in [
            (f.pending_work(), f.stress.pulse_loss),
            (
                f.debris[0].pending_work(),
                f.debris[0].stress().unwrap().pulse_loss,
            ),
        ] {
            assert!((available - initial.joules * retained).abs() < 1e-9);
            assert!((available + loss - initial.joules).abs() < 1e-9);
        }
    }

    #[test]
    fn venting_a_flexing_tank_does_not_jump_the_next_contact_pose() {
        let mut f = lander();
        f.orbit_test();
        f.set_sas(false);
        let impulse = Vec3::Z * 8_000.;
        f.strike(intercraft::Strike {
            slot: 0,
            arm: Vec3::ZERO,
            impulse,
            joules: 0.5 * impulse.dot(impulse) / f.mass(),
            work: 0.,
        });
        f.advance_vehicle(0.004, None);
        assert!(f.structure.vibrating());
        // Compare the same physical nose on an active ship and a
        // released stage. Neither has time to spring back on this step.
        let tip = f.part_poses()[0].point(Vec3::ZERO);
        assert!(tip.len() > 1e-4);
        let mut piece = debris::release_whole(&f);
        piece.pos = piece.pos + Vec3::X * 100.;
        f.debris.push(piece);
        let removed = f.drain_tank(0, 1, 1.);
        assert_eq!(removed, f.drain_tank(1, 1, 1.));
        let end = f.time + 1e-9;
        f.advance_vehicle(end, None);
        f.debris[0].step_to(end, &f.terrain);
        assert_eq!((f.time, f.debris[0].time), (end, end));
        for poses in [f.part_poses(), f.debris[0].part_poses()] {
            let drift = poses[0].point(Vec3::ZERO) - tip;
            assert!(drift.len() < 1e-7, "{drift:?}");
        }
    }

    #[test]
    fn parked_leak_moves_the_rotation_anchor_with_the_remaining_mass() {
        let mut f = lander();
        f.launch();
        f.set_throttle(0.);
        f.ground.release();
        f.park_on_hardware();
        let tip = f.pos + f.model_tip_offset();
        let mass = f.mass();
        f.thermal.seed(
            1,
            PartHeat {
                damage: 0.5,
                ..PartHeat::default()
            },
        );
        f.step(15.);
        f.step(15.);
        let rotated = f.body.rotation().carry(tip, f.time);
        assert!((f.pos + f.model_tip_offset() - rotated).len() < 1e-7);
        assert!((mass - f.mass() - 0.5 * Part::Tank.spec().fuel).abs() < 1e-8);
        assert!(f.grounded() && f.vel == f.body.surface_velocity(f.pos));
    }

    #[test]
    fn an_incoming_leak_stays_with_its_store_across_a_cut() {
        let mut f = Flight::try_new(&Craft::direct_boosters()).unwrap();
        f.orbit_test();
        let slot = f
            .display_group()
            .instances
            .iter()
            .rposition(|v| v.part.tank())
            .unwrap();
        let tank = f.display_group().instances[slot].part;
        f.strike(intercraft::Strike {
            slot,
            arm: Vec3::ZERO,
            impulse: Vec3::ZERO,
            joules: 0.,
            work: tank.spec().impact * 0.5,
        });
        let rate = f.leak_rate(0, slot);
        assert!(rate > 0. && f.begin_leaks());
        assert!(f.stage());
        let pilot = f.mass();
        let released = f.debris[0].mass();
        f.leak(2.);
        assert_eq!(f.mass(), pilot);
        assert!((released - f.debris[0].mass() - rate * 2.).abs() < 1e-8);
    }

    #[test]
    fn a_punctured_drop_loses_liquids_and_cuts_its_own_engine_only() {
        let mut f = Flight::try_new(&Craft::direct_boosters()).unwrap();
        f.orbit_test();
        f.set_throttle(0.6);
        assert!(f.stage());
        let pilot = f.mass();
        let lower = &mut f.debris[0];
        let wet = lower.mass();
        let solid = lower.propellants(4);
        assert!(lower.engine_output(3) > 0.);
        for slot in [2, 4] {
            lower.strike(intercraft::Strike {
                slot,
                arm: Vec3::ZERO,
                impulse: Vec3::ZERO,
                joules: 0.,
                work: lower.instances()[slot].part.spec().impact * 0.5,
            });
        }
        assert!(f.leak_rate(1, 2) > 0. && f.leak_rate(1, 4) == 0.);
        assert!(f.begin_leaks());
        f.leak(90.);
        let lower = &f.debris[0];
        assert_eq!(lower.propellants(2), Some([0.; 3]));
        assert_eq!(lower.propellants(4), solid);
        assert!(lower.engine_output(3) == 0. && lower.engine_output(4) > 0.);
        assert!((wet - lower.mass() - lower.instances()[2].part.spec().fuel).abs() < 1e-8);
        assert_eq!(pilot, f.mass());
    }
}
