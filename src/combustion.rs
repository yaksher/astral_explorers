//! Service failed tanks only after all bodies have reached the same accepted
//! epoch. A pulse may open more tanks, but it cannot compact physical slots.
//! The resource inventory is the sole authority. No reads from effect history.
use super::*;
use crate::craft::routing::combustible;

impl Flight {
    fn ruptures_from(
        &self,
        first: usize,
    ) -> impl Iterator<Item = (usize, usize, bool, [f64; 3])> + '_ {
        std::iter::once(self)
            .chain(&self.companions)
            .enumerate()
            .skip(first)
            .flat_map(|(id, ship)| {
                ship.layout
                    .routing
                    .ruptures(ship.stages.len() - 1)
                    .map(move |(slot, sudden, fuel)| (id, slot, sudden, fuel))
            })
            .chain(
                self.debris
                    .iter()
                    .enumerate()
                    .skip(first.saturating_sub(self.companions.len() + 1))
                    .flat_map(move |(i, d)| {
                        d.ruptures().map(move |(slot, sudden, fuel)| {
                            (i + 1 + self.companions.len(), slot, sudden, fuel)
                        })
                    }),
            )
    }

    pub fn rupturing(&self) -> bool {
        self.ruptures_from(0).next().is_some()
    }

    /// Remains unchanged by staging and fracture. Before any inventory
    /// is vented a rise means the current solver pass opened a new shell.
    pub(super) fn rupture_count(&self) -> usize {
        self.ruptures_from(0).count()
    }

    fn source(&self, body: usize, slot: usize) -> (Part, Event) {
        let view = self.collider(body);
        let (part, center) = view.hull.member(slot);
        let arm = view.basis.world(center - view.props.center);
        (
            part,
            Event {
                id: 0,
                time: self.time,
                pos: view.pos + arm,
                vel: view.vel + view.spin.cross(arm),
                cockpit: body == 0,
                cue: Cue::Fire { part },
            },
        )
    }

    pub(super) fn vent(&mut self, body: usize, slot: usize, rate: f64) {
        let (part, mut e) = self.source(body, slot);
        let view = self.collider(body);
        let direction = view.basis.world(view.hull.member_right(slot));
        let edge = direction * (0.5 * f64::from(part.spec().width));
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
        let burning: Vec<_> = self.ruptures_from(0).filter(|r| dt > 0. && !r.2).collect();
        for (body, slot, _, amounts) in burning {
            let (part, e) = self.source(body, slot);
            let mass = amounts.iter().sum::<f64>();
            let rate = part.spec().fuel / 1.2;
            let spent = self.drain_tank(body, slot, rate * dt / mass);
            let kg = combustible(spent);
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
        // can therefore produce at most one burst per original physical tank.
        // Detached tanks outlive their launch vehicles. The number of
        // pilots no longer gives a bound on the world's inventory.
        let mut first = 0;
        loop {
            let next = self.ruptures_from(first).find(|r| r.2);
            let Some((body, slot, _, amounts)) = next else {
                break;
            };
            // Only this body or a struck recipient can have opened an
            // earlier tank. Resume there to preserve strict roster order.
            first = self.sudden(&mut batch, body, slot, amounts);
        }
    }

    fn sudden(
        &mut self,
        batch: &mut blast::Batch,
        body: usize,
        slot: usize,
        amounts: [f64; 3],
    ) -> usize {
        let (part, mut e) = self.source(body, slot);
        let removed = self.drain_tank(body, slot, 1.);
        assert_eq!(removed, amounts, "rupture must empty its physical tank");
        let kg = combustible(removed);
        if kg > 0. {
            e.cue = Cue::Explosion { part, kg };
            self.feedback.share(&mut self.companions, &[body], e);
        } else {
            self.vent(body, slot, removed.iter().sum());
        }
        self.burst(batch, body, slot, kg, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        f.pos = Vec3::Y * 1_265_000.;
        f.vel = Vec3::Y * speed;
        f.debris[0].pos = f.pos + Vec3::Y * (5. * speed + 2.65);
        f.debris[0].vel = Vec3::ZERO;
        f
    }

    // Each initially failed tank can open just its intact neighbor. Put
    // the receiver first so a forward-only scan would miss the return burst.
    fn tank_pairs(count: usize) -> Flight {
        let mut f = approach(0.);
        f.pos = Vec3::Y * (VALE_RADIUS + 100.);
        let seed = f.debris.pop().unwrap();
        f.debris.reserve(2 * count);
        for i in 1..=count {
            let mut low = seed.clone();
            low.pos = f.pos + Vec3::X * (40. * i as f64);
            let mut high = low.clone();
            high.pos = low.pos + Vec3::Y * 3.;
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
            f.pos = Vec3::Y * (VALE_RADIUS + height);
            let n = f.debris.len();
            // Mixed starts, screen distances and later hits to lower IDs.
            // The widest axis here is independent of roster order.
            for (i, d) in f.debris.iter_mut().enumerate() {
                let lane = i / 4;
                let x = ((i % 4) as f64 - 1.) * 3.;
                d.pos = f.pos + Vec3::Z * (40. * (1 + lane) as f64) + Vec3::X * x;
            }
            for i in 0..n {
                f.debris.swap(i, (37 * i + 7) % n);
            }
            let mut reference = f.clone();
            loop {
                let next = reference.ruptures_from(0).find(|r| r.2);
                let Some((id, slot, _, fuel)) = next else {
                    break;
                };
                // A fresh batch forces a complete search on every release.
                reference.sudden(&mut blast::Batch::default(), id, slot, fuel);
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
        f.rendezvous_test(&tank(), Approach::Formation).unwrap();
        f.attitude.basis.nose = Vec3::Y;
        f.attitude.basis.right = Vec3::X;
        f.pos = pad + Vec3::Y * 0.03;
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 42.;
        f.debris[0].pos = f.pos + Vec3::X * 5. + Vec3::Y * 1.;
        f.debris[0].vel = f.body.surface_velocity(f.debris[0].pos);
        let mut replay = f.clone();
        f.step(CONTROL_DT);
        replay.step(CONTROL_DT);
        assert_eq!(f.events(), replay.events());
        assert_eq!(f.vel, replay.vel);
        assert_eq!(f.propellants(0), Some([0.; 3]));
        assert!(f.debris[0].vel.x > VALE_RADIUS * f.body.angular_speed() + 0.1);
        assert!(f.debris[0].impact_damage()[0] > 0);
        assert!(
            f.events().iter().any(|e| e.cockpit
                && matches!(e.cue, Cue::Explosion { kg, .. } if (kg-2200.).abs()<1e-6))
        );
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
        f.pos = Vec3::Y * (VALE_RADIUS + 100.);
        f.debris[0].pos = f.pos + Vec3::Y * 3.;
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
