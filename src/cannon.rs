//! Fixed forward test cannons share the staged ejector's simultaneous
//! recoil solve. A round is a real, inert member of the encounter roster.
use super::*;
use crate::flight::{intercraft::Strike, rotation::Basis};

const WORK: f64 = 200_000.;

impl Flight {
    /// Total rounds in surviving magazines and whether any mount can fire.
    pub fn ammunition(&self) -> Option<(usize, bool)> {
        let mut total = 0;
        let mut installed = false;
        let mut ready = false;
        for (slot, v) in self.display_group().instances.iter().enumerate() {
            if v.part != Part::Cannon {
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
        if !matches!(self.ammunition(), Some((_, true))) {
            return false;
        }
        let initial = self.collider(0);
        let momentum = self.attitude.momentum;
        let (pos, vel, spin) = (initial.pos, initial.vel, initial.spin);
        let first = self.body_count();
        let mut barrels = vec![];
        for (slot, v) in self.display_group().instances.iter().enumerate() {
            if v.part != Part::Cannon {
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
            let distance = 0.5 * f64::from(v.height() + Part::Ballast.spec().height) + 0.015;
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
        slug.insert(Part::Ballast, 0).expect("stock test mass");
        let mut seed = Flight::try_new(&slug).expect("stock test mass");
        seed.time = self.time;
        seed.body = self.body;
        let mut first_moment = Vec3::ZERO;
        let mut linear = Vec3::ZERO;
        let mut angular = Vec3::ZERO;
        let mut launches = Vec::new();
        for (slot, id, basis, arm) in barrels {
            let Some(dry) = self.layout.routing.cycle(id, self.time) else {
                continue;
            };
            self.update_dry_mass(id, dry);
            let mut shot = Debris::unfired(&seed, basis);
            let drift = spin.cross(arm);
            shot.pos = pos + arm;
            shot.vel = vel + drift;
            let p = drift * shot.mass();
            first_moment = first_moment + arm * shot.mass();
            linear = linear + p;
            angular = angular + arm.cross(p);
            launches.push((slot, arm, basis.nose, shot.mass()));
            self.debris.push(shot);
        }
        if launches.is_empty() {
            return false;
        }
        let shift = first_moment * (-1. / self.mass());
        self.displace(shift);
        self.vel = vel - linear * self.mass().recip();
        self.attitude.momentum = momentum - angular + shift.cross(linear);

        let mut shots = Vec::new();
        for (index, (slot, arm, axis, mass)) in launches.into_iter().enumerate() {
            let pulse = WORK * 0.0025;
            let impulse = axis * (2. * WORK * mass).sqrt();
            shots.push([
                (
                    first + index,
                    Strike {
                        slot: 0,
                        arm: Vec3::ZERO,
                        impulse,
                        work: 0.,
                        joules: 0.,
                    },
                ),
                (
                    0,
                    Strike {
                        slot,
                        arm: arm - shift,
                        impulse: impulse * -1.,
                        work: 0.,
                        joules: pulse,
                    },
                ),
            ]);
            self.feedback.share(
                &mut self.companions,
                &[0],
                Event {
                    id: 0,
                    time: self.time,
                    pos: pos + arm,
                    vel: vel + spin.cross(arm),
                    radius: 0.18,
                    cockpit: true,
                    cue: Cue::Shot { axis },
                },
            );
        }
        let work = (shots.len() as f64) * WORK * 0.9975;
        self.fire(first, shots, work);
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
                    assert!((shot.vel - vel).dot(f.direction()) > 290.);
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
    }
}
