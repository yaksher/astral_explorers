//! Local practice flights with a second, independently assembled craft.
use super::*;

/// Initial conditions only. Once placed, both vehicles are free to
/// drift, make contact or leave the vicinity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Approach {
    Formation,
    #[default]
    Closing,
    Impact,
    Dock,
    Station,
    Hypervelocity,
}

/// Practice locks the roster. The powered target owns the second ship
/// slot, whereas a passive target follows its remapped fragment index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum TargetSlot {
    Debris(usize),
    Station,
}

/// Relative motion of the two mass centres, sampled at the same
/// accepted time in the common inertial frame. Closing is positive.
#[derive(Clone, Copy, Debug)]
pub struct RelativeMotion {
    pub range: f64,
    pub closing: f64,
    pub drift: f64,
    pub bearing: Vec3,
}

impl Flight {
    pub fn relative_motion(&self) -> Option<RelativeMotion> {
        let target = self.target_sample()?;
        let offset = target.pos - self.pos;
        let range = offset.len();
        if range < 1e-6 {
            return None;
        }
        let bearing = offset * range.recip();
        let velocity = self.vel - target.vel;
        Some(RelativeMotion {
            range,
            closing: velocity.dot(bearing),
            drift: velocity.cross(bearing).len(),
            bearing,
        })
    }

    pub(super) fn tracking_target(&self) -> bool {
        matches!(self.hold, Hold::Target | Hold::AntiTarget)
            || self.reference == Reference::Target
                && matches!(
                    self.hold,
                    Hold::Prograde
                        | Hold::Retrograde
                        | Hold::Normal
                        | Hold::AntiNormal
                        | Hold::RadialOut
                        | Hold::RadialIn
                )
    }

    pub fn target_sample(&self) -> Option<Sample> {
        self.tracked_ship
            .or_else(|| self.live_target().map(Flight::sample))
            .or_else(|| self.target().map(Debris::sample))
    }

    /// The target slot is stable. After a fracture it follows the
    /// component containing the first surviving physical member.
    pub fn target(&self) -> Option<&Debris> {
        match self.target? {
            TargetSlot::Debris(slot) => self.debris.get(slot),
            TargetSlot::Station => None,
        }
    }

    /// Only the Station exercise installs a live second controller.
    pub fn live_target(&self) -> Option<&Flight> {
        match self.target? {
            TargetSlot::Station => self.ship(1),
            TargetSlot::Debris(_) => None,
        }
    }

    pub fn target_radius(&self) -> Option<f64> {
        if let Some(t) = self.live_target() {
            let v = t.collider(0);
            Some(v.hull.radius(v.props.center))
        } else {
            self.target().map(Debris::radius)
        }
    }

    /// Start in the 180 km Earth orbit. Only Station brings the other
    /// craft online, including its initial staging and power system.
    pub fn rendezvous_test(&mut self, design: &Craft, mode: Approach) -> Result<(), &'static str> {
        if self.status != Status::Pad {
            return Err("Start rendezvous from the assembly bay");
        }
        if mode == Approach::Station {
            // Build on a scratch fleet. An incompatible first stage or
            // unpowered port must leave the original assembly on its pad.
            let mut pair = self.clone();
            pair.orbit_test();
            if pair.add_ship(design, Site::Orbit)? != 1 || !pair.debris.is_empty() {
                return Err("Station practice needs two intact first stages");
            }
            pair.start_docking_run()?;
            pair.target = Some(TargetSlot::Station);
            pair.reference = Reference::Target;
            *self = pair;
            return Ok(());
        }
        let other = Flight::try_new(design)?;
        let mut target = Debris::unfired(
            &other,
            rotation::Basis {
                nose: Vec3::X * -1.,
                right: Vec3::Y,
            },
        );
        let (hull, center) = self.geometry(self.airframe.properties(&self.stages));
        let reach = hull.radius(center) + target.radius();
        let distance = reach
            + match mode {
                Approach::Impact => 150.,
                Approach::Dock => 4.,
                _ => 24.,
            };
        let r = ORBIT_TEST_RADIUS;
        let speed = (EARTH_MU / r).sqrt();
        match mode {
            Approach::Station => unreachable!(),
            Approach::Hypervelocity => {
                // Aim the mass centres at the same point after eight seconds
                // of unpowered flight. Align the relative velocity with
                // the two noses, which stay on X as the orbit tangent turns.
                let lead = 8.;
                let orbit = Coast {
                    epoch: 0.,
                    initial: State {
                        r: Vec3::Y * r,
                        v: Vec3::X * speed,
                    },
                    mu: EARTH_MU,
                };
                let intercept = orbit.at(lead).ok_or("Cannot predict intercept")?;
                let incoming = Coast {
                    epoch: lead,
                    initial: State {
                        r: intercept.r,
                        v: intercept.v - Vec3::X * 8000.,
                    },
                    mu: EARTH_MU,
                };
                let start = incoming.at(0.).ok_or("Cannot place incoming target")?;
                target.pos = start.r;
                target.vel = start.v;
            }
            Approach::Formation => {
                // Place the target ahead by a chord of the requested
                // length. The angular separation on this ring is fixed.
                let (s, c) = (2. * (distance / (2. * r)).asin()).sin_cos();
                target.pos = (Vec3::X * s + Vec3::Y * c) * r;
                target.vel = (Vec3::X * c - Vec3::Y * s) * speed;
            }
            Approach::Closing | Approach::Impact | Approach::Dock => {
                let closing = match mode {
                    Approach::Impact => 25.,
                    Approach::Dock => 0.3,
                    _ => 1.,
                };
                target.pos = Vec3::Y * r + Vec3::X * distance;
                target.vel = Vec3::X * (speed - closing);
            }
        }
        self.orbit_test();
        self.target = Some(TargetSlot::Debris(self.debris.len()));
        self.debris.push(target);
        self.reference = Reference::Target;
        if mode == Approach::Dock {
            self.dock_command(DockState::Armed);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hypervelocity_pair() -> Flight {
        let mut f = Flight::try_new(&Craft::rcs_trainer()).unwrap();
        f.rendezvous_test(&Craft::rcs_target(), Approach::Hypervelocity)
            .unwrap();
        f
    }

    #[test]
    fn hypervelocity_coast_hits_at_eight_km_per_second_and_keeps_advancing() {
        let mut f = hypervelocity_pair();
        let start = f.relative_motion().unwrap();
        assert!((start.range - 64_000.).abs() < 2. && start.drift < 0.01);
        let mut warp = f.clone();
        warp.time_warp_to(12., 10.);
        for _ in 1..480 {
            f.step(CONTROL_DT);
        }
        assert_eq!(f.collision_count, 0);
        f.step(CONTROL_DT);
        let hit = f.collision_starts()[0];
        eprintln!(
            "coasting impact at {:.9} s, closing {:.6} m/s, warp stopped at {:.9} s",
            hit.time, hit.closing_speed, warp.time
        );
        assert!((7.999..8.).contains(&hit.time));
        assert!((hit.closing_speed - 8000.).abs() < 1e-3);
        assert_eq!(hit.bodies, [0, 1]);
        assert!(hit.impulse.len() > 0. && hit.dissipated > 0.);
        assert!(!f.encounters.limited && !warp.encounters.limited);
        assert!((warp.time - hit.time).abs() < 1e-6);
        assert_eq!(warp.collision_starts()[0].time, warp.time);
        for tick in 481..=510 {
            f.step(CONTROL_DT);
            assert!((f.time - f64::from(tick) / 60.).abs() < 1e-8);
            assert!(!f.encounters.limited);
        }
        assert!(!f.debris().is_empty());
    }

    #[test]
    fn hypervelocity_early_rcs_pulse_misses() {
        let mut f = hypervelocity_pair();
        f.translate(Vec3::Z);
        for tick in 1..=540 {
            f.step(CONTROL_DT);
            if tick == 180 {
                f.translate(Vec3::ZERO);
            }
            if tick == 480 {
                let range = f.relative_motion().unwrap().range;
                eprintln!("centre range at 8 s after three seconds of RCS: {range:.3} m");
                assert!((5.5..6.).contains(&range));
            }
        }
        assert_eq!(f.collision_count, 0);
        assert!(f.relative_motion().unwrap().closing < -7900.);
        assert!((f.time - 9.).abs() < 1e-8);
    }

    #[test]
    fn r4d_trainer_can_clear_the_slow_approach_with_a_short_pulse() {
        let mut flight = Flight::try_new(&Craft::rcs_trainer()).unwrap();
        let target = Craft::rcs_target();
        flight.rendezvous_test(&target, Approach::Closing).unwrap();
        let mut direct = flight.clone();
        direct.time_warp_to(45., 10.);
        assert!(direct.collision_count > 0);
        flight.translate(Vec3::Z);
        flight.step(1.);
        flight.translate(Vec3::ZERO);
        let mut min_range = f64::INFINITY;
        while flight.time < 45. {
            flight.step(0.1);
            min_range = min_range.min(flight.relative_motion().unwrap().range);
        }
        eprintln!(
            "coasting contact {:.4} s, avoided range {min_range:.3} m, mass {:.2} kg",
            direct.time,
            direct.mass()
        );
        assert_eq!(flight.collision_count, 0);
        assert!(min_range > 2.5);
        assert!(flight.angular_velocity().len() < 1e-5);
    }

    #[test]
    fn rendezvous_retains_the_assembled_target_across_pilot_staging() {
        let pilot = Craft::decode("KSP7 0 AaEaBaDa").unwrap();
        let cut = Craft::decode("KSP7 1 AaEaBaDa;1,0,0,0,0,0,0,0;3,0,0,0,0,0,0,0").unwrap();
        let yard = Craft::decode(include_str!("../examples/weld-yard.craft")).unwrap();
        let welded = yard
            .with_welds(
                yard.weld_sites()
                    .into_iter()
                    .filter(|w| !w.blocked)
                    .map(|w| w.slots)
                    .collect(),
            )
            .unwrap();
        assert!(!welded.welds().is_empty());
        for design in [&Craft::default(), &cut, &welded] {
            let mut f = Flight::try_new(&pilot).unwrap();
            assert!(
                f.rendezvous_test(&Craft::empty(), Approach::Formation)
                    .is_err()
            );
            assert_eq!(f.status, Status::Pad);
            f.rendezvous_test(design, Approach::Formation).unwrap();
            let target = f.target().unwrap();
            let separation = (target.pos - f.pos).len();
            let n = design.count();
            eprintln!(
                "coast {n} links {} gap {separation} wet mass {} expected {}",
                target.attachment_loads().count(),
                target.mass(),
                design.check().mass
            );
            assert_eq!(target.instances().len(), n);
            assert!((target.mass() - design.check().mass).abs() < 1e-8);
            assert_eq!(
                target.attachment_loads().count(),
                n - 1 + design.welds().len()
            );
            assert!((0..n).all(|id| target.engine_output(id) == 0.));
            f.time_warp_to(180., 50.);
            assert_eq!(f.time, 180.);
            assert!(((f.target().unwrap().pos - f.pos).len() - separation).abs() < 1e-6);
            assert_eq!(f.collision_count, 0);
            let before = f.target().unwrap().pos;
            assert!(f.stage());
            assert!(f.debris.len() > 1);
            assert_eq!(f.target().unwrap().pos, before);
            f.step(CONTROL_DT);
            assert!(f.time > 180.);
            assert_eq!(f.target().unwrap().instances().len(), n);
            assert_eq!(f.target().unwrap().time, f.time);
        }
    }

    #[test]
    fn rendezvous_steering_uses_the_same_target_time_at_each_tick() {
        let pilot = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        let mut f = Flight::try_new(&pilot).unwrap();
        f.set_hold(Hold::Target);
        assert_ne!(f.hold(), Hold::Target);
        f.rendezvous_test(&Craft::default(), Approach::Formation)
            .unwrap();
        f.set_rcs(false);
        f.set_hold(Hold::Target);
        let start = f.relative_motion().unwrap();
        assert!(
            start.closing.abs() < 1e-9
                && (start.drift - start.range * (EARTH_MU / ORBIT_TEST_RADIUS.powi(3)).sqrt())
                    .abs()
                    < 1e-9
        );
        assert!((start.drift - f.reference_velocity().len()).abs() < 1e-10);
        assert!((start.bearing + f.hold_direction(Hold::AntiTarget).unwrap()).len() < 1e-10);
        let mut direct = f.clone();
        for _ in 0..180 {
            f.step(CONTROL_DT);
        }
        direct.step_to(f.time);
        let end = direct.relative_motion().unwrap();
        eprintln!(
            "formation at {} s {:?} direction {:?} versus {:?}",
            direct.time,
            end,
            direct.direction(),
            f.direction()
        );
        assert!((direct.time - 3.).abs() < 1e-12);
        assert!((start.range - end.range).abs() < 1e-6);
        let sweep = (EARTH_MU / ORBIT_TEST_RADIUS.powi(3)).sqrt() * direct.time;
        assert!(((start.bearing - end.bearing).len() - 2. * (sweep / 2.).sin()).abs() < 1e-8);
        assert!((direct.direction() - f.direction()).len() < 1e-8);
        assert!((direct.angular_velocity() - f.angular_velocity()).len() < 1e-8);
        assert!(direct.direction().dot(end.bearing) > 0.9999);
    }

    #[test]
    fn t04_pressure_survives_the_first_wave_down_a_long_stack() {
        let ship = Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(14))).unwrap();
        let mut f = Flight::try_new(&ship).unwrap();
        f.rendezvous_test(&ship, Approach::Closing).unwrap();
        f.time_warp_to(60., 10.);
        let t = f.time;
        let mut fine = f.clone();
        let mut pressure_until = t;
        for i in 1..=6 {
            f.step_to(t + i as f64 * CONTROL_DT);
            if f.compression.is_some() {
                pressure_until = f.time;
            }
        }
        // The first few milliseconds can reverse the skin while the
        // rest of the column is still carrying load toward the contact.
        assert!(pressure_until - t >= 0.06);
        assert!(f.compression.is_none());
        assert!(f.relative_motion().unwrap().closing < 0.);
        for i in 1..=6 * 192 {
            fine.step_to(t + i as f64 * (CONTROL_DT / 192.));
        }
        let a = f.last_collision.unwrap();
        let b = fine.last_collision.unwrap();
        eprintln!(
            "T04 long columns {:.4} vs {:.4} N·s, {:.4} vs {:.4} J",
            a.impulse.x, b.impulse.x, a.dissipated, b.dissipated
        );
        assert_eq!((f.collision_count, fine.collision_count), (1, 1));
        assert_eq!(a.time, t);
        assert!((a.impulse - b.impulse).len() < 0.001 * b.impulse.len());
        assert!((a.dissipated - b.dissipated).abs() < 0.005 * b.dissipated);
    }

    #[test]
    fn t04_offset_contact_with_stabilization() {
        let ship = Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(62))).unwrap();
        let target = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut scene = Flight::try_new(&ship).unwrap();
        scene.rendezvous_test(&target, Approach::Closing).unwrap();
        // Offset the caps instead of relying on accumulated tidal drift.
        // The resulting moment calls for wheel torque during compression.
        scene.debris[0].pos.y += 0.075;
        scene.vel.x -= 0.35;
        scene.time_warp_to(100., 10.);
        assert!(scene.sas() && scene.compression.is_some());
        assert!((scene.debris[0].pos.y - scene.pos.y).abs() > 0.06);
        let run = |n| {
            let mut f = scene.clone();
            // Count retries over the same 50 ms for both step sizes. With
            // Aster's weaker wheel they cluster in the final coarse tick.
            let mut refinements = 0;
            for i in 1..=3 * n {
                f.step_to(scene.time + i as f64 * (CONTROL_DT / n as f64));
                assert!(!f.encounters.limited);
                refinements += f.encounters.refinements;
            }
            assert!(refinements <= 8, "{refinements} refinements at n={n}");
            assert!(f.compression.is_none() && f.relative_motion().unwrap().closing < 0.);
            assert_eq!(f.collision_count, 1);
            let hit = f.last_collision.unwrap();
            assert_eq!(hit.time, scene.time);
            (hit, f.angular_momentum(), f.debris[0].angular_momentum())
        };
        let (a, pilot, other) = run(1);
        let (b, x, y) = run(256);
        assert!(a.impulse.y.abs() > 1.);
        assert!((a.impulse - b.impulse).len() < 0.001 * b.impulse.len());
        assert!((a.dissipated - b.dissipated).abs() < 0.005 * b.dissipated);
        assert!((pilot - x).len() < 0.01 * x.len());
        assert!((other - y).len() < 0.01 * y.len());
    }

    // Compare momentum changes to an unopposed copy on the same orbit.
    // A small partial step has both a load and remaining closing velocity.
    // Neither an input nor a stage cut may apply that impulse again.
    #[test]
    fn t23_cloned_coast_reaches_the_exact_same_first_contact() {
        use crate::pilot::{Command, Run, WarpMode};
        let pilot = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        let target = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut flight = Flight::try_new(&pilot).unwrap();
        flight.set_autopilot(true);
        flight.rendezvous_test(&target, Approach::Closing).unwrap();
        let mut live = Run::new(flight);
        live.command(Command::Select(WarpMode::Time, 7));
        let mut reused = live.clone();
        for _ in 0..60 {
            let mut fresh = live.clone();
            reused.clone_from(&live);
            live.tick();
            for copy in [&mut fresh, &mut reused] {
                copy.tick();
                assert_eq!(copy.sim.time, live.sim.time);
                assert_eq!(copy.sim.sample(), live.sim.sample());
                assert_eq!(
                    copy.sim.target().unwrap().sample(),
                    live.sim.target().unwrap().sample()
                );
                assert_eq!(copy.sim.coast_epoch(), live.sim.coast_epoch());
                assert_eq!(copy.warp(), live.warp());
                assert_eq!(copy.sim.collision_count, live.sim.collision_count);
            }
            if live.sim.last_collision.is_some() {
                return;
            }
        }
        panic!("closing approach never made contact");
    }

    #[test]
    fn t04_gentle_approach_stops_at_touch_and_unloads_both_frames() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        for speed in [0.03, 0.1, 0.2] {
            let mut f = Flight::try_new(&craft).unwrap();
            f.rendezvous_test(&craft, Approach::Closing).unwrap();
            let span = f.collider(0).reach(Vec3::X) + f.collider(1).reach(Vec3::X * -1.);
            f.debris[0].pos = f.pos + Vec3::X * (span + 0.2);
            f.debris[0].vel = f.vel - Vec3::X * speed;
            f.time_warp_to(10., 10.);
            let event = f.last_collision.unwrap();
            assert_eq!(event.impulse, Vec3::ZERO);
            assert!(f.compression.is_some());
            assert!((span - f.relative_motion().unwrap().range).abs() < 1e-6);
            assert_eq!(event.time, f.time);
            let run = |steps| {
                let mut pair = f.clone();
                for i in 1..=3 * steps {
                    pair.step_to(event.time + i as f64 * (CONTROL_DT / steps as f64));
                    if i == 1 {
                        assert!(pair.encounters.coupled_steps > 0);
                        assert!(
                            pair.stress.vibration_energy > 0.
                                && pair.debris[0].stress().unwrap().vibration_energy > 0.
                        );
                    }
                    assert!(!pair.encounters.limited);
                }
                assert!(pair.compression.is_none() && pair.relative_motion().unwrap().closing < 0.);
                assert_eq!(pair.collision_count, 1);
                let hit = pair.last_collision.unwrap();
                assert_eq!(hit.time, event.time);
                assert!(hit.impulse.x > 0. && hit.dissipated > 0.);
                hit
            };
            let a = run(1);
            let b = run(128);
            eprintln!(
                "gentle {} t={} dp {} / {} diss {} / {}",
                speed, event.time, a.impulse.x, b.impulse.x, a.dissipated, b.dissipated
            );
            assert!((a.impulse - b.impulse).len() < 0.001 * b.impulse.len());
            assert!((a.dissipated - b.dissipated).abs() < 0.005 * b.dissipated);
        }
    }

    #[test]
    fn t04_a_single_tank_receives_the_finite_load_and_friction_torque() {
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let ship = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut f = Flight::try_new(&ship).unwrap();
        f.rendezvous_test(&tank, Approach::Closing).unwrap();
        f.set_sas(false);
        let span = f.collider(0).reach(Vec3::X) + f.collider(1).reach(Vec3::X * -1.);
        f.debris[0].pos = f.pos + Vec3::X * (span + 0.001);
        f.debris[0].vel = f.vel - Vec3::X * 0.5 + Vec3::Z * 0.006;
        // Retain the same tank as a second vehicle to get the full
        // one-member structural response at the same contact.
        let mut reference = Flight::formation(&ship, Site::Orbit).unwrap();
        reference.set_sas(false);
        reference.add_ship(&tank, Site::Orbit).unwrap();
        // Apply combined slip and twist to both targets.
        f.attitude.momentum = Vec3::X * (0.01 * f.collider(0).props.inertia.body.apply(Vec3::Y).y);
        reference.attitude.momentum = f.attitude.momentum;
        let target = &mut reference.companions[0];
        target.pos = f.debris[0].pos;
        target.vel = f.debris[0].vel;
        target.attitude.basis = f.collider(1).basis;
        target.set_sas(false);
        f.time_warp_to(1., 1.);
        reference.time_warp_to(1., 1.);
        assert!(reference.compression.is_some());
        let event = f.last_collision.unwrap();
        assert!(f.compression.is_some());
        assert_eq!(event.impulse, Vec3::ZERO);
        let mut free = f.clone();
        free.compression = None;
        f.step(0.00025);
        assert!(f.compression.is_some() && f.encounters.coupled_steps > 0);
        let partial = f.last_collision.unwrap();
        f.step_to(event.time + 0.05);
        let hit = f.last_collision.unwrap();
        let other = &f.debris[0];
        assert!(free.unopposed(f.time, None).is_none());
        let a = (free.vel - f.vel) * f.mass();
        let b = (other.vel - free.debris[0].vel) * other.mass();
        reference.step(0.00025);
        reference.step_to(f.time);
        let original = reference.last_collision.unwrap();
        let spin = reference.companions[0].angular_momentum();
        assert!(reference.compression.is_none());
        assert_eq!(reference.collision_count, 1);
        assert_eq!(original.time, event.time);
        assert!((original.impulse - hit.impulse).len() < 1e-5);
        assert!(spin.x > 0.01 && spin.y < -0.01);
        assert!((spin - other.angular_momentum()).len() < 1e-5);
        assert!((original.dissipated - hit.dissipated).abs() < 1e-5);
        assert!(partial.impulse.x > 0. && hit.impulse.x > partial.impulse.x);
        assert!(hit.impulse.z < 0. && other.angular_velocity().len() > 1e-5);
        assert!(other.stress().is_none() && hit.dissipated > 0.);
        assert!((a - hit.impulse).len() < 1e-4 && (b - hit.impulse).len() < 1e-4);
        assert!(f.compression.is_none() && f.relative_motion().unwrap().closing < 0.);
        assert_eq!(f.collision_count, 1);
    }

    #[test]
    fn t04_sliding_cap_transfers_spin_without_an_extra_couple() {
        // Keep the 2,640 kg reference and the full T-22. The lighter
        // target tilts further as the sliding faces unload.
        sliding_cap(&Craft::decode("KSP7 0 ~FF03a").unwrap(), 0.02, 0.8);
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        for slip in [0.8, -0.8] {
            sliding_cap(&tank, 0.02, slip);
        }
    }

    #[test]
    fn t04_sliding_cap_releases_a_tilted_rim_into_a_split_correction() {
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        for slip in [0.8, -0.8] {
            sliding_cap(&tank, 0.12, slip);
        }
    }

    // Gravity acts along both trajectories. Compare against a free
    // pair at the same epoch in its own mass frame.
    fn slide_balance(w: &Flight) -> (Vec3, f64) {
        let d = &w.debris[0];
        let reduced = (w.mass().recip() + d.mass().recip()).recip();
        let v = d.vel - w.vel;
        let left = w.angular_momentum();
        let right = d.angular_momentum();
        let angular = left + right + (d.pos - w.pos).cross(v) * reduced;
        let energy = 0.5
            * (reduced * v.dot(v) + w.collider(0).spin.dot(left) + w.collider(1).spin.dot(right));
        (angular, energy)
    }

    #[test]
    fn t04_sliding_cap_momentum_through_rim_release() {
        let mut largest = 0_f64;
        for code in ["KSP7 0 Ba", "KSP7 0 ~FF03a"] {
            let tank = Craft::decode(code).unwrap();
            for mm in [
                0, 20, 40, 50, 60, 80, 90, 100, 120, 150, 180, 200, 250, 300, 400, 480, 550,
            ] {
                for (speed, slip) in [(1.9, 0.8), (1.9, 0.4), (1.9, 0.), (1., 0.4)] {
                    let mut f = sliding_approach(&tank, f64::from(mm) * 0.001, speed, slip);
                    f.time_warp_to(1., 1.);
                    assert!(f.compression_active());
                    let mut free = f.clone();
                    free.compression = None;
                    let end = f.time + 3. * CONTROL_DT;
                    f.step_to(end);
                    assert_eq!(f.time, end);
                    assert_eq!(f.collision_count, 1);
                    assert!(free.unopposed(end, None).is_none());
                    let drift = (slide_balance(&f).0 - slide_balance(&free).0).len();
                    assert!(drift < 1e-4, "{code}, {mm} mm, {speed}/{slip} m/s: {drift}");
                    largest = largest.max(drift);
                }
            }
        }
        eprintln!("Largest angular error for 136 offsets and velocities: {largest:.9}");
    }

    fn sliding_approach(tank: &Craft, offset: f64, speed: f64, slip: f64) -> Flight {
        let ship = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut f = Flight::try_new(&ship).unwrap();
        f.rendezvous_test(tank, Approach::Closing).unwrap();
        f.set_sas(false);
        let span = f.collider(0).reach(Vec3::X) + f.collider(1).reach(Vec3::X * -1.);
        f.debris[0].pos = f.pos + Vec3::X * (span + 0.001) + Vec3::Y * offset;
        f.debris[0].vel = f.vel - Vec3::X * speed + Vec3::Z * slip;
        f
    }

    fn sliding_cap(tank: &Craft, offset: f64, slip: f64) {
        let mut f = sliding_approach(tank, offset, 1.9, slip);
        let mut glancing = f.clone();
        glancing.debris[0].vel = glancing.debris[0].vel + Vec3::Z * 0.4_f64.copysign(slip);
        glancing.time_warp_to(1., 1.);
        assert!(glancing.compression.is_none() && glancing.last_collision.unwrap().impulse.x > 0.);
        f.time_warp_to(1., 1.);
        assert!(f.compression.is_some());
        let mut fine = f.clone();
        let mut free = f.clone();
        free.compression = None;
        let start = f.time;
        f.step(CONTROL_DT);
        assert!(f.compression.is_some() && f.debris[0].angular_velocity().len() > 0.02);
        let mut restored: Flight = bincode::deserialize(&bincode::serialize(&f).unwrap()).unwrap();
        f.step_to(start + 3. * CONTROL_DT);
        restored.step_to(f.time);
        assert!(bincode::serialize(&f).unwrap() == bincode::serialize(&restored).unwrap());
        for i in 1..=768 {
            fine.step_to(start + i as f64 * (CONTROL_DT / 256.));
        }
        let a = f.last_collision.unwrap();
        let b = fine.last_collision.unwrap();
        for w in [&f, &fine] {
            assert_eq!(w.collision_count, 1);
            assert!(w.compression.is_none() && w.relative_motion().unwrap().closing < 0.);
        }
        assert!(a.impulse.z * slip < 0. && a.impulse.z.abs() < 0.45 * a.impulse.x);
        assert!((a.impulse - b.impulse).len() < 0.001 * b.impulse.len());
        assert!((a.dissipated - b.dissipated).abs() < 0.001 * b.dissipated);
        assert!(free.unopposed(f.time, None).is_none());
        let (initial, energy) = slide_balance(&free);
        for (hz, run, hit) in [(60, &f, a), (15_360, &fine, b)] {
            let (final_turn, remaining) = slide_balance(run);
            let drift = (initial - final_turn).len();
            let error = (energy - remaining - hit.dissipated).abs() / energy;
            let a = (free.vel - run.vel) * run.mass();
            let b = (run.debris[0].vel - free.debris[0].vel) * run.debris[0].mass();
            eprintln!(
                "{hz} Hz, {} kg, {offset} m, {slip} m/s, impulse {:?}, loss {:.6} J, angular error {drift:.8}, energy error {error:.7}, linear {:.10}, sides {:.10} {:.10}",
                run.debris[0].mass(),
                hit.impulse,
                hit.dissipated,
                (a - b).len(),
                (a - hit.impulse).len(),
                (b - hit.impulse).len()
            );
            assert!((a - b).len() < 1e-6);
            assert!((a - hit.impulse).len().max((b - hit.impulse).len()) < 1e-4);
            assert!(drift < 1e-4, "{drift}");
            assert!(error < 0.001, "{error}");
        }
    }

    #[test]
    fn t04_live_compression_and_interruption() {
        let target = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut f = Flight::try_new(&target).unwrap();
        f.rendezvous_test(&target, Approach::Closing).unwrap();
        f.set_sas(false);
        f.time_warp_to(60., 10.);
        let event = f.last_collision.unwrap();
        assert_eq!(f.collision_starts(), &[event]);
        assert_eq!(event.impulse, Vec3::ZERO);
        let instant = f.clone();
        let t = instant.time;
        f.step(0.00025);
        assert!(f.collision_starts().is_empty());
        let partial = f.last_collision.unwrap();
        assert!(f.compression.is_some());
        assert!(partial.impulse.x > 0. && f.relative_motion().unwrap().closing > 0.);
        assert_eq!(partial.time, t);
        let mut manual = f.clone();
        manual.steer(0., 1., 0.);
        manual.step(CONTROL_DT);
        assert!(manual.encounters.coupled_steps > 0);
        let mut idle = f.clone();
        idle.step(CONTROL_DT);
        assert!((manual.angular_momentum() - idle.angular_momentum()).len() > 0.1);
        manual.step(CONTROL_DT);
        assert!(manual.compression.is_none());
        assert_eq!(manual.collision_count, 1);
        assert!(manual.time > t + CONTROL_DT && !manual.encounters.limited);
        let mut straight = instant.clone();
        straight.step_to(t + 0.022);
        f.step_to(straight.time);
        assert_eq!(f.time, t + 0.022);
        assert!(f.compression.is_none() && straight.compression.is_none());
        let hit = f.last_collision.unwrap();
        let reference = straight.last_collision.unwrap();
        let mut free = instant;
        free.compression = None;
        assert!(free.unopposed(f.time, None).is_none());
        let a = (free.vel - f.vel) * f.mass();
        let b = (f.debris[0].vel - free.debris[0].vel) * f.debris[0].mass();
        let reduced = (f.mass().recip() + f.debris[0].mass().recip()).recip();
        let start = 0.5 * reduced * (free.vel - free.debris[0].vel).len().powi(2);
        let end = 0.5 * reduced * (f.vel - f.debris[0].vel).len().powi(2);
        eprintln!(
            "T04 live first {} final {} (one call {}) dP {} {} loss {}/{}",
            partial.impulse.x,
            hit.impulse.x,
            reference.impulse.x,
            (a - hit.impulse).len(),
            (b - hit.impulse).len(),
            hit.dissipated,
            start - end
        );
        assert_eq!(hit.time, event.time);
        assert!(hit.impulse.x > partial.impulse.x);
        assert!((hit.impulse - reference.impulse).len() < 1e-3 * reference.impulse.len());
        assert!((a - hit.impulse).len() < 1e-4 && (b - hit.impulse).len() < 1e-4);
        assert!((end + hit.dissipated - start).abs() < 0.001 * start);
        assert_eq!(f.collision_count, 1);
        assert_eq!(f.pending_work(), 0.);
        assert_eq!(f.debris[0].pending_work(), 0.);
        let pilot = Craft::decode("KSP7 0 AaEaBaDa").unwrap();
        let mut cut = Flight::try_new(&pilot).unwrap();
        cut.rendezvous_test(&target, Approach::Closing).unwrap();
        cut.time_warp_to(60., 10.);
        cut.step(0.00025);
        assert!(cut.compression.is_some());
        let before = cut.time;
        let old = cut.last_collision.unwrap();
        assert!(cut.stage());
        assert!(cut.debris.len() > 1);
        for _ in 0..4 {
            cut.step(CONTROL_DT);
            assert!(!cut.encounters.limited && cut.compression.is_none());
            assert!(cut.debris.iter().all(|b| b.time == cut.time));
        }
        assert!(cut.time > before + 3.99 * CONTROL_DT);
        assert_eq!(cut.collision_count, 1);
        assert_eq!(cut.last_collision.unwrap().time, old.time);
    }

    #[test]
    fn physics_warp_keeps_the_contact_and_advances_both_bodies() {
        use crate::pilot::{Command, Run, WarpMode};
        let pilot = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        let target = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut f = Flight::try_new(&pilot).unwrap();
        f.rendezvous_test(&target, Approach::Closing).unwrap();
        let mut run = Run::new(f);
        run.command(Command::Select(WarpMode::Physics, 4));
        for _ in 0..180 {
            let end = run.sim.time + 16. / 60.;
            assert!(!run.tick());
            assert_eq!(run.sim.time, end);
            if run.sim.collision_count > 0 {
                break;
            }
        }
        assert_eq!(run.sim.collision_starts().len(), 1);
        let hit = run.sim.collision_starts()[0];
        assert!(hit.time < run.sim.time);
        assert_eq!(run.warp_stop(), None);
        assert_eq!(run.warp_rate(), 16.);
        assert!(!run.tick());
        assert_eq!(run.sim.collision_count, 1);
        assert_eq!(run.sim.target().unwrap().time, run.sim.time);
        assert!(run.sim.relative_motion().unwrap().closing < 0.);
    }

    #[test]
    fn rendezvous_contacts_advance_both_frames() {
        let pilot = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        let target = Craft::decode("KSP7 0 AaBaDa").unwrap();
        for mode in [Approach::Closing, Approach::Impact] {
            let mut f = Flight::try_new(&pilot).unwrap();
            f.rendezvous_test(&target, mode).unwrap();
            let relative = (f.vel - f.target().unwrap().vel).len();
            let motion = f.relative_motion().unwrap();
            assert!((motion.closing - relative).abs() < 1e-12);
            assert!(motion.drift < 1e-12);
            assert!(
                motion
                    .bearing
                    .dot(f.hold_direction(Hold::Prograde).unwrap())
                    > 0.9999
            );
            let mut direct = f.clone();
            direct.time_warp_to(60., 10.);
            eprintln!("seek {:?} at {} {:?}", mode, direct.time, direct.encounters);
            assert!(!direct.encounters.limited);
            assert!(direct.encounters.trials < 16);
            assert!(direct.last_collision.is_some());
            for tick in 1..=360 {
                let end = tick as f64 / 6.;
                f.time_warp_to(end, 10.);
                if f.last_collision.is_some() {
                    break;
                }
                assert_eq!(f.time, end, "{:?}", f.encounters);
            }
            eprintln!(
                "{mode:?} t={} {:?} {:?}",
                f.time, f.last_collision, f.encounters
            );
            let hit = f.last_collision.unwrap();
            let folds = [
                f.ground.crush.axial_work(f.collider(0).hull),
                f.target().unwrap().axial_work(),
            ];
            let available = [
                f.pending_work() + folds[0],
                f.target().unwrap().pending_work() + folds[1],
            ];
            // A direct hit spends most work folding both noses. Shortening
            // also changes the tiny spin energy of this head-on fixture.
            let error = (available.iter().sum::<f64>() - hit.dissipated).abs();
            assert!(error <= 1e-10 * hit.dissipated, "{error} J");
            if mode == Approach::Impact {
                assert!(folds.iter().all(|&w| w > 0.));
                assert!(folds.iter().sum::<f64>() > 0.9 * hit.dissipated);
                assert!(available[0].min(available[1]) > 0.);
                assert!((available[0] - available[1]).abs() > 0.01 * hit.dissipated);
            } else {
                assert!(f.compression.is_some());
                assert_eq!(available, [0.; 2]);
                assert_eq!(hit.impulse, Vec3::ZERO);
                assert_eq!(f.time_warp_limit().0, 1.);
                assert_eq!(f.physics_warp_limit().0, 16.);
                assert!((f.relative_motion().unwrap().closing - hit.closing_speed).abs() < 1e-5);
            }
            assert!((direct.time - hit.time).abs() < 1e-6);
            assert!(
                (direct.last_collision.unwrap().closing_speed - hit.closing_speed).abs() < 1e-6
            );
            assert_eq!(hit.bodies, [0, 1]);
            assert_eq!(f.time, hit.time);
            assert_eq!(f.target().unwrap().time, f.time);
            assert!((hit.closing_speed - relative).abs() < 0.1);
            let at = f.target().unwrap().pos;
            for i in 0..120 {
                let start = f.time;
                f.step(CONTROL_DT);
                if mode == Approach::Closing && i < 2 {
                    let collision = f.last_collision.unwrap();
                    assert!(f.encounters.coupled_steps > 0);
                    assert!(collision.impulse.x > 0. && collision.dissipated > 0.);
                    assert_eq!(collision.time, hit.time);
                    if i == 0 {
                        assert!(f.compression.is_some());
                        assert!(f.stress.vibration_energy > 0.);
                        assert!(f.debris[0].stress().unwrap().vibration_energy > 0.);
                    } else {
                        assert!(f.compression.is_none());
                        assert!(f.relative_motion().unwrap().closing < 0.);
                    }
                }
                assert!(f.time > start, "{:?} at {start} {:?}", mode, f.encounters);
                assert!(f.debris().iter().all(|b| b.time == f.time));
            }
            eprintln!(
                "{mode:?} advanced to {} parts retained {} pieces {} impacts {}",
                f.time,
                f.target().unwrap().instances().len(),
                f.debris.len(),
                f.collision_count
            );
            let struck = f.target().unwrap();
            assert_eq!(f.collision_count, 1);
            assert_eq!(f.status, Status::Flying);
            for wear in [f.impact_damage()[0], struck.impact_damage()[0]] {
                if mode == Approach::Closing {
                    assert_eq!(wear, 0);
                } else {
                    assert!((1..100).contains(&wear));
                }
            }
            assert!((f.target().unwrap().pos - at).len() > 4000.);
        }

        // The same close approach can be avoided with a lateral pulse
        // issued after the intercept solver has cached the approach.
        let mut f = Flight::try_new(&pilot).unwrap();
        f.rendezvous_test(&target, Approach::Closing).unwrap();
        f.time_warp_to(1., 10.);
        f.time_warp_to(2., 10.);
        assert_eq!(f.encounters.cache_hits, 1);
        let wet = f.mass();
        f.translate(Vec3::Z);
        f.step_to(3.);
        assert!(f.relative_motion().unwrap().drift > 0.5);
        assert!(f.mass() < wet && f.under_thrust());
        assert_eq!(f.encounters.cache_hits, 0);
        f.translate(Vec3::ZERO);
        f.step_to(4.);
        assert!(!f.under_thrust());
        assert_eq!(f.coast_epoch(), Some(3.));
        f.time_warp_to(60., 10.);
        eprintln!("avoid {} z {} {:?}", f.time, f.pos.z, f.encounters);
        assert_eq!(f.time, 60.);
        assert!(f.pos.z.abs() > 20.);
        assert_eq!(f.collision_count, 0);
    }
}
