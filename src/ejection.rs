//! Fire a stored charge only on its own activation. Both bodies already
//! exist. A projectile uses ordinary debris motion and contact.
use super::{
    Flight, Port, Release, Vec3,
    intercraft::{Strike, View},
};

// Slot numbers in each piece follow the ascending set bits of its mask.
// The host may itself have left the pilot on this same activation.
fn receiver(cuts: &Release, first: usize, host: usize) -> (usize, usize) {
    let mut retained = host;
    for (i, mask) in cuts.components().iter().enumerate() {
        let below = mask.iter().take_while(|&slot| slot < host).count();
        if mask.contains(host) {
            return (first + i, below);
        }
        retained -= below;
    }
    (0, retained)
}

fn inverse_mass(body: &View<'_>, arm: Vec3, axis: Vec3) -> f64 {
    Port {
        slot: 0,
        arm: body.basis.local(arm),
        axis: body.basis.local(axis),
        couple: Vec3::ZERO,
    }
    .rigid_inverse_mass(&body.props)
}

impl Flight {
    pub(in crate::flight) fn eject(&mut self, cuts: &Release) {
        self.eject_from(cuts, |f, slot| {
            f.structure.ejector_host(f.stages.len(), slot)
        });
    }

    pub(in crate::flight) fn eject_from(
        &mut self,
        cuts: &Release,
        host: impl Fn(&Self, usize) -> Option<usize>,
    ) {
        let first = self.body_count() - cuts.components().len();
        let mut shots = Vec::new();
        let mut kinetic = 0.;
        for (i, mask) in cuts.components().iter().enumerate() {
            let id = first + i;
            for (slot, old) in mask.iter().enumerate() {
                let piece = self.piece(id);
                let member = piece.instances[slot];
                if !member.part.separator() && !member.part.rail() {
                    continue;
                }
                let energy = member.hardware().ejection_energy;
                if energy == 0. || piece.loss[slot] >= 1. || piece.thermal.failed().contains(slot) {
                    continue;
                }
                let Some(host) = host(self, old) else {
                    continue;
                };
                let (base, mount) = receiver(cuts, first, host);
                if base == id {
                    continue; // still connected through another seam
                }
                let [x, y, z] = member.direction(if member.part.separator() {
                    [0., -1., 0.]
                } else {
                    [0., 0., 1.]
                });
                let a = piece.collider();
                let b = self.collider(base);
                let axis = a
                    .basis
                    .world(
                        a.hull
                            .pose(slot)
                            .direction(Vec3::new(x.into(), y.into(), z.into())),
                    )
                    .normalized();
                // Apply the pair at one world point. Subtract centers first
                // so an orbital coordinate can't erase a short lever arm.
                let ra = a.basis.world(a.hull.member(slot).1 - a.props.center);
                let rb = (a.pos - b.pos) + ra;
                // Each end reserves 0.25% for its structural pulse.
                // Dissipate unused credit, including on singletons.
                let pulse = energy * 0.0025;
                let work = energy - 2. * pulse;
                kinetic += work;
                let k = inverse_mass(&a, ra, axis) + inverse_mass(&b, rb, axis);
                let impulse = axis * (2. * work / k).sqrt();
                let strike = |slot, arm, impulse| Strike {
                    slot,
                    arm,
                    impulse,
                    joules: pulse,
                    work: 0.,
                };
                shots.push([
                    (id, strike(slot, ra, impulse)),
                    (base, strike(mount, rb, impulse * (-1.))),
                ]);
            }
        }
        if !shots.is_empty() {
            self.fire(first, shots, kinetic);
        }
    }

    /// Balance a whole activation at one instant. Independent releases
    /// set the relative weights. Sum impulses per body before computing
    /// work so opposite shots cancel at their shared mounting points.
    pub(super) fn fire(&mut self, first: usize, shots: Vec<[(usize, Strike); 2]>, kinetic: f64) {
        use crate::airframe::Loads;
        let mut loads = vec![Loads::default(); self.body_count() - first + 1];
        for (id, hit) in shots.iter().flatten() {
            let index = if *id == 0 { 0 } else { id - first + 1 };
            let load = &mut loads[index];
            load.force = load.force + hit.impulse;
            load.torque = load.torque + hit.arm.cross(hit.impulse);
        }
        let (mut linear, mut quadratic) = (0., 0.);
        for (load, id) in loads
            .iter()
            .zip(std::iter::once(0).chain(first..self.body_count()))
        {
            if load.force == Vec3::ZERO && load.torque == Vec3::ZERO {
                continue;
            }
            let b = self.collider(id);
            linear += load.force.dot(b.vel - self.vel) + load.torque.dot(b.spin);
            let angular = b.basis.local(load.torque);
            quadratic += load.force.dot(load.force) / b.props.mass
                + angular.dot(b.props.inertia.inverse.apply(angular));
        }
        if quadratic == 0. {
            return;
        }
        // Positive root of work(s) = s*linear + s²*quadratic/2. Avoid
        // cancellation for both opening and closing relative velocities.
        let end = (linear * linear + 2. * quadratic * kinetic).sqrt();
        let scale = if linear >= 0. {
            2. * kinetic / (end + linear)
        } else {
            (end - linear) / quadratic
        };
        for (id, mut hit) in shots.into_iter().flatten() {
            hit.impulse = hit.impulse * scale;
            self.deliver(id, hit);
        }
        self.recheck_supports();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::{Craft, Part},
        flight::{CONTROL_DT, Debris},
    };

    fn launcher(copies: u8) -> Craft {
        let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
        let part = Part::from_code(b'K'.into()).unwrap();
        craft.attach(part, 1, 90, 0, copies).unwrap();
        craft
    }

    #[test]
    fn stack_separator_charge_sets_axial_work_for_staged_and_manual_release() {
        for manual in [false, true] {
            for grams in [0, 20, 500] {
                let design = format!("KSP21 0 0 AaBa~0305a[1.25:{grams}:150]Ba");
                let mut f = Flight::try_new(&Craft::decode(&design).unwrap()).unwrap();
                f.orbit_test();
                let (mass, v) = (f.mass(), f.vel);
                if manual {
                    assert!(f.command_part(2, crate::flight::PartAction::Decouple));
                } else {
                    assert!(f.stage());
                }
                assert_eq!(f.debris.len(), 1);
                let d = &f.debris[0];
                assert_eq!(d.instances[0].part, Part::StackSeparator);
                assert!((f.mass() + d.mass() - mass).abs() < 1e-8);
                let momentum = (f.vel - v) * f.mass() + (d.vel - v) * d.mass();
                assert!(momentum.len() < 1e-7);
                let speed = (f.vel - d.vel).dot(f.direction());
                let work = 0.5 * f.mass() * d.mass() / mass * speed * speed;
                assert!((work - f64::from(grams) * 100. * 0.995).abs() < 1e-6);
                assert_eq!(speed > 1e-9, grams > 0);
                assert!(!f.command_part(2, crate::flight::PartAction::Decouple));
                assert!(!f.stage());
                assert_eq!(f.debris.len(), 1);
            }
        }
    }

    #[test]
    fn axial_release_moves_apart_without_adding_linear_momentum() {
        let mut craft = Craft::empty();
        for part in [Part::Tank, Part::LunarCollar, Part::Tank] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        let v = f.vel;
        assert!(f.stage());
        let d = &f.debris[0];
        assert!((f.vel - d.vel).dot(f.direction()) > 1.);
        assert!(((f.vel - v) * f.mass() + (d.vel - v) * d.mass()).len() < 1e-7);
        // Resolve initial touching faces at control cadence, then coast.
        f.step_to(0.5);
        f.time_warp_to(1., 50.);
        assert_eq!(f.time, 1., "{:?}", f.encounters);
        assert!(!f.encounters.limited && f.last_collision.is_none());
    }

    #[test]
    fn lightband_fits_both_sockets_and_releases_a_small_probe() {
        // ASCENT tank, fitted adapter, mated Lightband and fitted service tank.
        let design =
            "KSP15 0 ~02EEa~02B0a~02B7a[0.22:0.432308:0.5:M]~02B8a~02B1a[0.432308:0.55:0.75:M]";
        let craft = Craft::decode(design).unwrap();
        assert_eq!(craft.encode(), design);
        let report = craft.check();
        let p = report.instances();
        assert_eq!(p[1].height(), 0.3);
        assert_eq!(p[3].height(), 0.0563372);
        assert!((report.size.axial - 1.9723372).abs() < 1e-6);
        assert_eq!(p[3].touching_diameter(p[2], true), Some(0.432308));
        assert_eq!(p[3].touching_diameter(p[4], false), Some(0.432308));

        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        let mass = f.mass();
        let before = f.vel;
        assert!(f.stage());
        let d = &f.debris[0];
        assert!((mass - f.mass() - d.mass()).abs() < 1e-9);
        assert!(((f.vel - before) * f.mass() + (d.vel - before) * d.mass()).len() < 1e-8);
        let speed = (f.vel - d.vel).dot(f.direction());
        let work = 0.5 * f.mass() * d.mass() / mass * speed * speed;
        assert!((work - 6.1 * 0.995).abs() < 1e-7);
        assert!(speed > 0.);
        f.step_to(0.5);
        assert!(f.last_collision.is_none());
    }

    #[test]
    fn t06_impactor_crosses_the_whole_target_between_ticks() {
        for miss in [false, true] {
            let mut f = Flight::try_new(&launcher(1)).unwrap();
            f.orbit_test();
            let mut target = Debris::unfired(
                &Flight::try_new(&Craft::decode("KSP7 0 Ba").unwrap()).unwrap(),
                f.attitude.basis,
            );
            target.vel = f.vel;
            assert!(f.stage());
            let d = &f.debris[0];
            let v = d.vel - target.vel;
            let offset = if miss { Vec3::Z * 2. } else { Vec3::ZERO };
            target.pos = d.pos + v * (CONTROL_DT * 0.5) + offset;
            // Central crossing of a broadside cylinder. Neither the
            // start nor the free end of the step overlaps it.
            let half_width = (d.instances[0].part.spec().mount_depth as f64
                + target.instances[0].part.spec().width as f64)
                * 0.5;
            let expected = CONTROL_DT * 0.5 - half_width / v.len();
            assert!(expected > 0.);
            f.debris.push(target);
            f.time_warp_to(CONTROL_DT, 1.);
            if miss {
                assert!(f.last_collision.is_none() && f.time == CONTROL_DT);
                assert!(f.debris.iter().all(|p| p.impact_damage() == [0]));
            } else {
                let hit = f.last_collision.unwrap();
                assert_eq!(hit.bodies, [1, 2]);
                assert!((hit.time - expected).abs() < 1e-7 && f.time == hit.time);
                assert!(hit.dissipated > 1e6 && hit.dissipated < 2e6);
                f.step_to(CONTROL_DT);
                assert!(f.debris.iter().all(|p| p.impact_damage() == [100]));
                assert_eq!(f.time, CONTROL_DT);
            }
            assert!(f.has_control() && !f.stage() && f.debris.len() == 2);
        }
    }

    #[test]
    fn t06_impactor_momentum_energy_and_release_order() {
        for copies in [1, 2] {
            let mut f = Flight::try_new(&launcher(copies)).unwrap();
            f.orbit_test();
            let (pos, vel, mass) = (f.pos, f.vel, f.mass());
            assert!(f.stage());
            assert_eq!(f.debris.len(), usize::from(copies));
            let mut linear = Vec3::ZERO;
            let mut angular = Vec3::ZERO;
            let mut kinetic = 0.;
            let mut kg = 0.;
            for id in 0..f.body_count() {
                let b = f.collider(id);
                let v = b.vel - vel;
                let p = v * b.props.mass;
                let spin = b
                    .basis
                    .world(b.props.inertia.body.apply(b.basis.local(b.spin)));
                linear = linear + p;
                angular = angular + (b.pos - pos).cross(p) + spin;
                kinetic += 0.5 * (p.dot(v) + spin.dot(b.spin));
                kg += b.props.mass;
            }
            assert_eq!(kg, mass);
            assert!(
                linear.len() < 1e-7 && angular.len() < 1e-5,
                "{linear:?} {angular:?}"
            );
            assert!((kinetic - 1_990_000. * f64::from(copies)).abs() < 1e-6);
            assert!((f.pending_work() - 5_000. * f64::from(copies)).abs() < 1e-6);
            if copies == 2 {
                assert!((f.vel - vel).len() < 1e-6 && f.angular_velocity().len() < 1e-6);
            } else {
                assert!((f.vel - vel).len() > 1. && f.angular_velocity().len() > 0.1);
            }
        }
        let mut craft = Craft::decode("KSP7 0 AaEaBa").unwrap();
        let index = craft
            .attach(Part::from_code(b'K'.into()).unwrap(), 2, 90, 0, 1)
            .unwrap();
        // Activate the separator in row 1. The launcher can leave with
        // its host inert or fire on that same cut, recoiling against it.
        for same in [false, true] {
            let c = craft
                .assign_stage(1, 1)
                .unwrap()
                .assign_stage(index, usize::from(same))
                .unwrap();
            let mut f = Flight::try_new(&c).unwrap();
            f.orbit_test();
            let vel = f.vel;
            assert!(f.stage());
            assert_eq!(f.vel, vel);
            if same {
                assert_eq!(f.debris.len(), 2);
                assert!((f.debris[0].vel - vel).len() > 1.);
                assert!((f.debris[1].vel - vel).len() > 400.);
            } else {
                assert_eq!(f.debris.len(), 1);
                assert_eq!(f.debris[0].vel, vel);
            }
        }
    }
}
