//! Allocate commanded moments across the tangent planes of the firing
//! nozzles. The solve only chooses deflections. Flight uses the actual
//! force at each mount, including the loss of thrust along its neutral axis.
use super::{Airframe, Properties, Tensor, Vec3};

#[derive(Default, Clone, Copy)]
pub(crate) struct Gimbals {
    pub capacity: Vec3,
    gram: Tensor,
}

fn lateral(v: Vec3, axis: Vec3) -> Vec3 {
    v - axis * axis.dot(v)
}

// Use the shortest arc on the unit sphere. Pitch and yaw share a single
// angular budget. At opposite cone edges a 90° mount turns via neutral.
fn approach(from: Vec3, target: Vec3, neutral: Vec3, travel: f64) -> Vec3 {
    let cross = from.cross(target);
    let length = cross.len();
    if length.atan2(from.dot(target)) <= travel + 1e-13 {
        target
    } else {
        let axis = if length < 1e-12 && from.dot(target) < 0. {
            from.cross(neutral).normalized()
        } else {
            cross.normalized()
        };
        from.rotated(axis, travel).normalized()
    }
}

impl Airframe {
    /// Sparse lists are in physical slot order. Unpowered mounts and
    /// released controls travel back to neutral at the same speed.
    pub fn slew_gimbals(
        &self,
        props: Properties,
        previous: &[(usize, Vec3)],
        targets: &[(usize, Vec3)],
        dt: f64,
        out: &mut Vec<(usize, Vec3)>,
    ) {
        out.clear();
        if previous.is_empty() && targets.is_empty() {
            return;
        }
        let stack = &self.stacks[props.stack];
        let mut previous = previous.iter().peekable();
        let mut targets = targets.iter().peekable();
        let travel = 120_f64.to_radians() * dt;
        for &(slot, _) in &stack.gimbals {
            let neutral = stack.sites[slot].axis;
            let from = previous.next_if(|a| a.0 == slot).map_or(neutral, |a| a.1);
            let target = targets.next_if(|a| a.0 == slot).map_or(neutral, |a| a.1);
            if from == neutral && target == neutral {
                continue;
            }
            let axis = approach(from, target, neutral, travel);
            if axis != neutral {
                out.push((slot, axis));
            }
        }
    }

    /// Per-axis torque bounds and the 3x3 normal matrix for minimum
    /// squared fractional throw. Each engine supplies a disk of lateral
    /// force of radius F sin(limit), with its own live axis and lever arm.
    pub fn gimbals(&self, props: Properties, output: impl Fn(usize) -> f64) -> Gimbals {
        let stack = &self.stacks[props.stack];
        let mut mix = Gimbals::default();
        for &(i, sine) in &stack.gimbals {
            let max = output(i) * sine * stack.sites[i].part.spec().nozzles().movable_fraction();
            if max > 0. {
                let site = &stack.sites[i];
                let r = (site.center - props.center) * max;
                // A maps a lateral command to torque. Its transpose maps
                // a torque back into the plane perpendicular to the motor.
                let gram = Tensor::symmetric(|e| r.cross(lateral(e.cross(r), site.axis)));
                let Vec3 { x, y, z } = gram.diag;
                mix.capacity =
                    mix.capacity + Vec3::new(x.max(0.).sqrt(), y.max(0.).sqrt(), z.max(0.).sqrt());
                mix.gram.accumulate(gram, 1.);
            }
        }
        mix
    }

    pub fn vector_thrust(
        &self,
        props: Properties,
        force: f64,
        mix: Gimbals,
        demand: Vec3,
        axes: &mut Vec<(usize, Vec3)>,
    ) {
        axes.clear();
        if demand == Vec3::ZERO || mix.capacity == Vec3::ZERO || force == 0. {
            return;
        }
        // Regularize missing directions (e.g. roll on one axial engine).
        // One residual correction recovers full travel on controllable axes.
        let mut matrix = mix.gram;
        matrix.diag = matrix.diag + Vec3::new(1., 1., 1.) * (matrix.trace() * 1e-6);
        let inverse = matrix.inverse();
        let first = inverse.apply(demand);
        let command = first + inverse.apply(demand - mix.gram.apply(first));
        let stack = &self.stacks[props.stack];
        for &(i, sine) in &stack.gimbals {
            let site = &stack.sites[i];
            // The jet mixer has already used these mounts at their
            // actual lever arms. Do not steer the same valve twice.
            if site.thrust_share == 0. || stack.reaction_mask.contains(i) {
                continue;
            }
            let arm = site.center - props.center;
            let movable = site.part.spec().nozzles().movable_fraction();
            let u = lateral(command.cross(arm), site.axis)
                * (force * site.thrust_share * sine * movable);
            if u != Vec3::ZERO {
                // Clamp a combined pitch/yaw command to one circular cone.
                let side = u * (sine / u.len().max(1.));
                let axial = (1. - side.dot(side)).max(0.).sqrt();
                axes.push((i, site.axis * axial + side));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        airframe::Loads,
        craft::{Craft, Part, Slots},
    };

    #[test]
    fn saturn_outer_ring_turns_without_deflecting_the_middle_engine() {
        let report = Craft::lunar().check();
        let mut frame = Airframe::new(&report);
        let stages = report.stages().unwrap();
        for (row, engine) in [(3, Part::FiveF1), (2, Part::FiveJ2)] {
            let parts = &report.groups[row].instances;
            let i = parts.iter().position(|p| p.part == engine).unwrap();
            let p = frame.properties(&stages[..=row]);
            let mut outputs = vec![0.; parts.len()];
            outputs[i] = 5_000.;
            frame.set_outputs(row, &outputs);
            let mix = frame.gimbals(p, |slot| outputs[slot]);
            let arm = frame.nozzle(row, i).0 - p.center;
            let (sin, cos) = parts[i].gimbal_degrees().to_radians().sin_cos();
            let expected = (4_000. * sin * arm.y).abs();
            assert!((mix.capacity.x - expected).abs() < 1e-6);
            let mut axes = Vec::new();
            frame.vector_thrust(p, outputs[i], mix, Vec3::X * expected * 2., &mut axes);
            let mut members = vec![Loads::default(); parts.len()];
            let fired = frame.drive(p, &mut members, outputs[i], &axes);
            assert!((fired.force.y - 1_000. - 4_000. * cos).abs() < 1e-6);
            assert!((fired.force.z.abs() - 4_000. * sin).abs() < 1e-6);
            assert!((fired.torque.x - expected).abs() < 1e-6);
            assert_eq!(members[i].force, fired.force);
        }
    }

    #[test]
    fn paired_gimbals_roll_with_opposite_lateral_forces() {
        let craft = Craft::default().check();
        let atlas = *craft
            .instances()
            .iter()
            .find(|p| p.part == Part::Main)
            .unwrap();
        let mut frame = Airframe::fragment(&[atlas; 2]);
        // Two mounts three metres apart, both aimed along the nose.
        for (i, x) in [-1.5, 1.5].into_iter().enumerate() {
            frame.reposition(0, i, Vec3::X * x, Vec3::Y, Vec3::X);
        }
        let p = frame.moments(0, [0., 0.].into_iter());
        frame.set_outputs(0, &[1000., 1000.]);
        let mix = frame.gimbals(p, |_| 1000.);
        let mut axes = Vec::new();
        frame.vector_thrust(p, 2000., mix, Vec3::Y * mix.capacity.y, &mut axes);
        let mut parts = [Loads::default(); 2];
        let drive = frame.drive(p, &mut parts, 2000., &axes);
        let (s, c) = 5_f64.to_radians().sin_cos();
        assert!((drive.force - Vec3::Y * (2000. * c)).len() < 1e-8);
        assert!((drive.torque - Vec3::Y * (3000. * s)).len() < 1e-8);
        assert!((parts[0].force.z - 1000. * s).abs() < 1e-8);
        assert!((parts[1].force.z + 1000. * s).abs() < 1e-8);
    }

    #[test]
    fn gimbal_mixed_burn_preserves_fixed_boosters_and_member_loads() {
        let report = Craft::default().check();
        let mut frame = Airframe::new(&report);
        let stages = report.stages().unwrap();
        let p = frame.properties(&stages);
        let motors = &report.groups[p.stack].instances;
        let main = motors.iter().position(|m| m.part == Part::Main).unwrap();
        let mut solid_count = 0;
        for m in motors {
            if m.part == Part::Booster {
                assert_eq!(m.gimbal_degrees(), 0.);
                solid_count += 1;
            }
        }
        assert_eq!(solid_count, 2);
        for (throttle, shared) in [(0., false), (0.5, false), (1., true)] {
            let pulse = report.routing.pulse(p.stack, throttle);
            let mask = if shared {
                Slots::one(main)
            } else {
                Slots::new()
            };
            frame.set_mixed_outputs(p.stack, &pulse.outputs, &mask);
            let mix = frame.gimbals(p, |i| {
                if mask.contains(i) {
                    0.
                } else {
                    pulse.outputs[i]
                }
            });
            let mut axes = Vec::new();
            frame.vector_thrust(p, pulse.thrust, mix, mix.capacity, &mut axes);
            let mut parts = vec![Loads::default(); motors.len()];
            let total = frame.drive(p, &mut parts, pulse.thrust, &axes);
            let mut check = Loads::default();
            for (i, part) in parts.iter().enumerate() {
                let (mount, neutral) = frame.nozzle(p.stack, i);
                assert_eq!(part.torque, Vec3::ZERO);
                assert!((part.force.len() - pulse.outputs[i]).abs() < 1e-8);
                if i != main || shared {
                    assert!((part.force - neutral * pulse.outputs[i]).len() < 1e-8);
                }
                check.apply(mount - p.center, part.force);
            }
            assert!((check.force - total.force).len() < 1e-8);
            assert!((check.torque - total.torque).len() < 1e-8);
            if throttle == 0. || shared {
                assert!(axes.is_empty() && mix.capacity == Vec3::ZERO);
            } else {
                assert_eq!(axes.len(), 1);
                let angle = axes[0].1.y.acos().to_degrees();
                assert!((angle - 5.).abs() < 1e-8);
                assert!(total.force.len() < pulse.thrust);
            }
        }
    }
}
