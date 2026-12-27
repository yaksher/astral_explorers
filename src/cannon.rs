//! Fixed and articulated test cannons. Each shot transfers a physical
//! round to the encounter roster and applies recoil at the same point.
use super::*;
use crate::flight::{intercraft::Strike, rotation::Basis};

const MUZZLE_MACH: f64 = 3.;
const MOUNT_PULSE_J: f64 = 500.;

fn muzzle_speed(body: Body, altitude: f64) -> f64 {
    // Mach is undefined outside air. Keep the Earth sea-level rating
    // there so a vacuum launch is independent of the chosen primary.
    let layer = atmosphere::Layer::at(body, altitude)
        .unwrap_or_else(|| atmosphere::Layer::at(Body::Earth, 0.).unwrap());
    MUZZLE_MACH / layer.inverse_sound()
}

impl Flight {
    /// Total rounds in surviving magazines and whether any mount can fire.
    pub fn ammunition(&self) -> Option<(usize, bool)> {
        let mut total = 0;
        let mut installed = false;
        let mut ready = false;
        for (slot, v) in self.display_group().instances.iter().enumerate() {
            if !v.part.cannon() {
                continue;
            }
            installed = true;
            if let Some((rounds, at)) = self.layout.routing.magazine(self.hardware_id(slot)) {
                total += usize::from(rounds);
                ready |= rounds > 0 && self.time >= at;
            }
        }
        installed.then(|| {
            (
                total,
                ready
                    && matches!(self.status, Status::Flying | Status::Landed)
                    && !self.docked()
                    && self.has_control()
                    && !self.blacked_out()
                    && self.eva().is_none(),
            )
        })
    }

    pub(crate) fn fire_cannons(&mut self) -> bool {
        self.fire_selected(None)
    }

    pub(in crate::flight) fn fire_selected(&mut self, selected: Option<usize>) -> bool {
        if !matches!(self.ammunition(), Some((_, true))) {
            return false;
        }
        let initial = self.collider(0);
        let momentum = self.attitude.momentum;
        let (pos, vel, spin) = (initial.pos, initial.vel, initial.spin);
        let first = self.body_count();
        let mut barrels = vec![];
        for (slot, v) in self.display_group().instances.iter().enumerate() {
            if !v.part.cannon() || selected.is_some_and(|i| i != slot) {
                continue;
            }
            let id = initial.hull.id(slot);
            let axis = initial
                .basis
                .world(initial.hull.member_axis(slot))
                .normalized();
            let right = initial
                .basis
                .world(initial.hull.member_right(slot))
                .normalized();
            let offset = initial
                .basis
                .world(initial.hull.member(slot).1 - initial.props.center);
            let distance = 0.5 * f64::from(v.height());
            barrels.push((
                slot,
                id,
                Basis { nose: axis, right },
                offset + axis * distance,
            ));
        }

        // The design mass includes the cartridges. Transfer each mass
        // from the magazine to just beyond the muzzle. The small shift
        // of the remaining body also preserves the system barycenter.
        let mut slug = Craft::empty();
        slug.insert(Part::Spike, 0).expect("stock cannon round");
        let mut seed = Flight::try_new(&slug).expect("stock cannon round");
        seed.time = self.time;
        seed.body = self.body;
        let mut first_moment = Vec3::ZERO;
        let mut linear = Vec3::ZERO;
        let mut angular = Vec3::ZERO;
        let mut launches = Vec::new();
        for (slot, id, basis, muzzle) in barrels {
            let Some(dry) = self.layout.routing.cycle(id, self.time) else {
                continue;
            };
            self.update_dry_mass(id, dry);
            let mut shot = Debris::unfired(&seed, basis);
            // The spike's local origin is the tip, with the mass center
            // aft of mid-length. Clear the muzzle by 15 mm at the tail.
            let tail = f64::from(Part::Spike.spec().height) + shot.center_of_mass().y;
            let arm = muzzle + basis.nose * (tail + 0.015);
            let drift = spin.cross(muzzle);
            shot.pos = pos + arm;
            shot.vel = vel + drift;
            let p = drift * shot.mass();
            first_moment = first_moment + arm * shot.mass();
            linear = linear + p;
            angular = angular + arm.cross(p);
            launches.push((slot, muzzle, basis.nose, shot.mass()));
            self.debris.push(shot);
        }
        if launches.is_empty() {
            return false;
        }
        let shift = first_moment * (-1. / self.mass());
        self.displace(shift);
        self.vel = vel - linear * self.mass().recip();
        self.attitude.momentum = momentum - angular + shift.cross(linear);

        // All velocities use the pre-shot muzzle frame, including spin.
        // A prescribed launch speed fixes each impulse independently, so
        // the recoil of a sibling barrel cannot change a round's speed.
        let local = pos - self.body.position(self.time);
        for (index, (slot, muzzle, axis, mass)) in launches.into_iter().enumerate() {
            let speed = muzzle_speed(self.body, (local + muzzle).len() - self.body.radius());
            let impulse = axis * (mass * speed);
            self.deliver(
                first + index,
                Strike {
                    slot: 0,
                    arm: Vec3::ZERO,
                    impulse,
                    work: 0.,
                    joules: 0.,
                },
            );
            self.deliver(
                0,
                Strike {
                    slot,
                    arm: muzzle - shift,
                    impulse: impulse * -1.,
                    work: 0.,
                    joules: MOUNT_PULSE_J,
                },
            );
            self.feedback.share(
                &mut self.companions,
                &[0],
                Event {
                    id: 0,
                    time: self.time,
                    pos: pos + muzzle,
                    vel: vel + spin.cross(muzzle),
                    radius: 0.18,
                    cockpit: true,
                    cue: Cue::Shot { axis },
                },
            );
        }
        self.recheck_supports();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig(copies: u8, separate: bool) -> Flight {
        let mut c = Craft::decode(if separate {
            "KSP7 0 AaEaBa"
        } else {
            "KSP7 0 AaBa"
        })
        .unwrap();
        c.attach(Part::Cannon, if separate { 2 } else { 1 }, 90, 0, copies)
            .unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        assert_eq!(f.ammunition(), Some((usize::from(copies) * 6, false)));
        assert!(!f.fire_cannons());
        f.orbit_test();
        f
    }

    #[test]
    fn cannon_tracks_momentum_and_finite_cartridges() {
        for copies in [1, 2] {
            let mut f = rig(copies, false);
            let count = usize::from(copies);
            f.attitude.momentum = Vec3::new(22., -12., 50.);
            for n in 0..6 {
                let (pos, vel, mass, spin) = (f.pos, f.vel, f.mass(), f.angular_momentum());
                let omega = f.collider(0).spin;
                let first = f.body_count();
                assert_eq!(f.ammunition(), Some((count * (6 - n), true)));
                assert!(f.fire_cannons());
                assert!(!f.fire_cannons());
                assert_eq!(f.body_count(), first + count);
                let mut center = (f.pos - pos) * f.mass();
                let mut p = (f.vel - vel) * f.mass();
                let mut l = f.angular_momentum() + (f.pos - pos).cross(p);
                let mut total = f.mass();
                for id in first..f.body_count() {
                    let shot = f.piece(id);
                    assert_eq!(shot.time, f.time);
                    assert_eq!(shot.born_at(), f.time);
                    assert_eq!(shot.mass(), 4.);
                    assert_eq!(shot.instances()[0].part, Part::Spike);
                    let tip = shot.pos - f.direction() * shot.center_of_mass().y;
                    let muzzle =
                        tip - f.direction() * (f64::from(Part::Spike.spec().height) + 0.015);
                    let launch = shot.vel - vel - omega.cross(muzzle - pos);
                    assert!((launch.len() - 1020.882).abs() < 0.001, "{launch:?}");
                    assert!(launch.dot(f.direction()) > 1020.);
                    let q = (shot.vel - vel) * shot.mass();
                    p = p + q;
                    l = l + (shot.pos - pos).cross(q) + shot.attitude.momentum;
                    center = center + (shot.pos - pos) * shot.mass();
                    total += shot.mass();
                }
                assert!((mass - total).abs() < 1e-8);
                assert!(p.len() < 1e-7, "{p:?}");
                assert!((l - spin).len() < 1e-4, "{l:?} {spin:?}");
                assert!(center.len() < 1e-4, "{center:?}");
                f.step_to(f.time + 0.41);
            }
            assert_eq!(f.ammunition(), Some((0, false)));
            assert!(!f.fire_cannons());
        }
    }

    #[test]
    fn turret_bore_follows_both_drives_and_launches_at_local_mach_three() {
        let mut c = Craft::decode("KSP7 0 AaBa").unwrap();
        c.attach(Part::Turret, 1, 90, 0, 1).unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        let initial = f.collider(0);
        let x = initial.hull.member_right(2);
        let y = initial.hull.member_axis(2);
        let z = x.cross(y);
        let pivot = initial.hull.member(2).1;
        let charge = f.electricity().charge;
        let axes: Vec<_> = f.joints().collect();
        assert_eq!([axes[0].label(), axes[1].label()], ["Swivel", "Pitch"]);
        // Elevate first so the swivel has to recover the pedestal normal.
        assert!(f.command_joint(axes[1].id, Some(50)));
        f.step_to(1.);
        assert!(f.command_joint(axes[0].id, Some(75)));
        f.step_to(2.5);
        assert!(f.electricity().charge < charge);
        assert!(f.joints().all(|d| d.status == DriveStatus::Locked));
        let expected = (z - x).normalized();
        let view = f.collider(0);
        assert!((view.hull.member(2).1 - pivot).len() < 1e-6);
        assert!((view.hull.member_axis(2) - expected).len() < 1e-6);
        let axis = view.basis.world(expected);
        let muzzle = view.basis.world(pivot - view.props.center)
            + axis * (0.5 * f64::from(Part::Turret.spec().height));
        let omega = view.spin;
        // The air at 10 km is colder than at the reference launch site.
        f.pos = Vec3::Y * (EARTH_RADIUS + 10_000.);
        let (pos, vel) = (f.pos, f.vel);
        assert!(f.fire_cannons());
        let shot = &f.debris[0];
        assert_eq!(shot.instances()[0].part, Part::Spike);
        assert!((shot.basis()[1] - axis).len() < 1e-6);
        let tip = shot.pos - axis * shot.center_of_mass().y;
        let tail = tip - axis * f64::from(Part::Spike.spec().height);
        assert!((tail - pos - muzzle - axis * 0.015).len() < 1e-6);
        let launch = shot.vel - vel - omega.cross(muzzle);
        let air = atmosphere::Layer::at(Body::Earth, (pos + muzzle).len() - EARTH_RADIUS).unwrap();
        assert!((launch * air.inverse_sound() - axis * 3.).len() < 1e-6);
        assert!(launch.len() < 910.);
        assert!(
            f.events()
                .iter()
                .any(|e| matches!(e.cue, Cue::Shot { axis: aim } if (aim - axis).len() < 1e-6))
        );
        assert_eq!(f.ammunition(), Some((5, false)));
    }

    #[test]
    fn cannon_separation_keeps_the_spent_mass_and_disables_the_mount() {
        let mut f = rig(1, true);
        let total = f.mass();
        assert!(f.fire_cannons());
        assert!(f.stage());
        assert!(f.ammunition().is_none());
        let mass: f64 = f.debris().iter().map(Debris::mass).sum();
        assert!((mass + f.mass() - total).abs() < 1e-7);
    }

    #[test]
    fn retained_magazine_does_not_refill_when_another_mount_breaks() {
        let mut f = rig(2, false);
        assert!(f.fire_cannons());
        let total = f.mass();
        let mut loads = [crate::airframe::Loads::default(); 4];
        loads[3].force = Vec3::Z * 4_000_000.;
        loads[1].force = loads[3].force * -1.;
        f.stress = f.structure.update(&f.stages, Vec3::ZERO, &mut loads, 1.);
        assert_eq!(f.stress.damage, 1.);
        f.break_attachments();
        assert_eq!(f.ammunition(), Some((5, false)));
        assert!((total - f.mass() - f.debris[2].mass()).abs() < 1e-7);
        assert!((f.collider(0).props.mass - f.mass()).abs() < 1e-7);
    }

    #[test]
    fn cannon_sweeps_into_a_moving_target_between_ticks() {
        let mut f = rig(1, false);
        assert!(f.fire_cannons());
        let mut target = Debris::unfired(
            &Flight::try_new(&Craft::decode("KSP7 0 Ba").unwrap()).unwrap(),
            f.attitude.basis,
        );
        target.vel = f.vel + f.right() * 4.;
        let slug = &f.debris[0];
        target.pos = slug.pos + (slug.vel - target.vel) * (0.5 * CONTROL_DT);
        f.debris.push(target);
        f.time_warp_to(CONTROL_DT, 1.);
        let impact = f.last_collision.unwrap();
        assert_eq!(impact.bodies, [1, 2]);
        assert!(impact.time > 0. && impact.time < CONTROL_DT);
        assert!(impact.dissipated > 50_000.);
        assert!(
            f.events().iter().any(|e| e.cue.impact_flash_kg().is_some()),
            "{:?}",
            f.events()
        );
    }
}
