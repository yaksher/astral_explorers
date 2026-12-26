//! Condense each free assembly to the normal velocities at the contact
//! points. Each side stays in its own axes and keeps its own slot indices.
//! Only the forces in newtons are shared. Recompute after a cut or a
//! change in the contact Jacobian, time interval or material tangent.
use super::{Deflection, Loads, Mass, Normal, Scratch, Step, Substep, Vec3};
use crate::airframe::Properties;

/// Load direction in this assembly's axes. At the same physical point
/// the other assembly uses the opposite direction in its own axes.
#[derive(Clone, Copy)]
pub(crate) struct Port {
    pub slot: usize,
    pub arm: Vec3,
    pub axis: Vec3,
    /// Additional free moment per newton of shear, in body axes (m).
    pub couple: Vec3,
}

impl Port {
    fn project(self, motion: Deflection) -> f64 {
        motion.at(self.arm).dot(self.axis) + motion.rotation.dot(self.couple)
    }

    fn read(self, field: &[Deflection]) -> f64 {
        self.project(field[self.slot])
    }

    // For a single loose part the lever is measured from its mass
    // center. Reuse the current fill and the already inverted inertia.
    fn rigid_acceleration(self, props: &Properties) -> Deflection {
        Mass {
            kg: props.mass,
            inv_kg: props.mass.recip(),
            inertia: props.inertia.body,
            inverse: props.inertia.inverse,
        }
        .acceleration::<false>(self.load(1.))
    }

    pub(crate) fn rigid_inverse_mass(self, props: &Properties) -> f64 {
        self.project(self.rigid_acceleration(props))
    }

    pub(crate) fn load(self, weight: f64) -> Loads {
        let force = self.axis * weight;
        Loads {
            force,
            torque: self.arm.cross(force) + self.couple * weight,
        }
    }
}

/// End-gap increments at zero load and their derivatives with respect
/// to the N mean forces. Each port contributes positively to opening.
#[derive(Clone, Copy)]
pub(crate) struct Mobility<const N: usize> {
    free: [f64; N],
    per_newton: [[f64; N]; N],
}

impl Step<'_> {
    /// Condense the linearized midpoint equation D a = f + Jᵀ F.
    /// Here D includes inertia, damping and all bonded members. Internal
    /// unilateral constraints require a fresh tangent if a wall changes
    /// state. Keep them on the general nonlinear path for now.
    pub(in super::super) fn mobility<const N: usize>(
        &self,
        Substep { h, tree }: Substep<'_>,
        ports: [Port; N],
        x: &[Deflection],
        v: &[Deflection],
        loads: &[Loads],
    ) -> Option<Mobility<N>> {
        if !self.patch.is_empty() {
            return None;
        }
        let n = self.masses.len();
        let mut a = Scratch::new(n, Deflection::default());
        // Free motion and every unit port load have the same operator.
        let half = h * 0.5;
        if !self.accelerate(Substep { h, tree }, x, v, loads, &mut a, &mut []) {
            return None;
        }
        let free = ports.map(|p| h * (p.read(v) + half * p.read(&a)));
        // For ports on the root, the pressure calculation only needs
        // the root's acceleration per unit load. Free motion and the
        // accepted loaded step still solve and check the whole frame.
        if let Some(blocks) = tree
            && ports.iter().all(|p| p.slot == 0)
        {
            let units = ports.map(|p| blocks[0].root_response(p.load(1.)));
            let per_newton = ports.map(|p| units.map(|u| half * h * p.project(u)));
            if per_newton
                .iter()
                .enumerate()
                .all(|(i, row)| row[i] > 0. && row.iter().all(|v| v.is_finite()))
            {
                return Some(Mobility { free, per_newton });
            }
        }
        let mut per_newton = [[0.; N]; N];
        let mut rhs = Scratch::new(n, Loads::default());
        for (j, p) in ports.iter().enumerate() {
            rhs.fill(Loads::default());
            rhs[p.slot] = p.load(1.);
            if !self.solve(half, tree, &[], &mut rhs, &mut a) {
                return None;
            }
            for (i, row) in per_newton.iter_mut().enumerate() {
                row[j] = half * h * ports[i].read(&a);
            }
        }
        Some(Mobility { free, per_newton })
    }
}

/// Pressure law in SI. Drift is the signed change of gap due to bulk
/// motion not included in the two elastic states. Set it to zero when
/// the free frame velocities already include translation and spin.
#[derive(Clone, Copy)]
pub(crate) struct Pad {
    pub gap: f64,
    pub drift: f64,
    pub stiffness: f64,
    /// Dashpot coefficient in N·s/m divided by this interval in seconds.
    pub damping_rate: f64,
    /// Compression in metres at which the full dashpot engages.
    pub rise: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct Pressure {
    pub force: f64,
    pub end: f64,
    pub loss: f64,
}

impl Pad {
    fn pressure(self, end: f64) -> (Pressure, f64) {
        let (elastic, tangent) = Normal::mean_pressure(self.stiffness, self.gap, end);
        // On a closing chord the dashpot acts for the compressed part
        // only. Integrate over the whole chord, including a crossing from
        // positive clearance. It can never pull on an opening face.
        // The coefficient rises linearly to its full value at the
        // specified depth. Use the difference of its primitives for
        // the mean, so a step crossing either kink spends only its
        // compressed fraction. A zero rise gives a constant dashpot.
        let rise = self.rise;
        let integrated = |gap: f64| {
            let depth = (-gap).max(0.);
            if depth < rise {
                0.5 * depth * depth / rise
            } else {
                depth - 0.5 * rise
            }
        };
        let compression = (integrated(end) - integrated(self.gap)).max(0.);
        let damping = self.damping_rate * compression;
        let slope = if compression == 0. {
            0.
        } else if -end < rise {
            self.damping_rate * (-end / rise)
        } else {
            self.damping_rate
        };
        let pressure = Pressure {
            force: elastic + damping,
            end,
            loss: damping * (self.gap - end),
        };
        // The elastic tangent is with respect to the midpoint. Both
        // derivatives here are with respect to the end gap instead.
        (pressure, 0.5 * tangent + slope)
    }
}

impl<const N: usize> Mobility<N> {
    /// A single free part has no seams or internal velocity. Keep the
    /// rotation and the normal/shear cross terms in the same midpoint
    /// law as a frame, without allocating a frame or solving a system.
    pub(crate) fn rigid(props: &Properties, ports: [Port; N], h: f64) -> Self {
        let a = ports.map(|p| p.rigid_acceleration(props));
        Self {
            free: [0.; N],
            per_newton: ports.map(|p| a.map(|x| 0.5 * h * h * p.project(x))),
        }
    }

    /// Solve F = pressure(g0, g_free + W F), W = ½h² Σ J D⁻¹ Jᵀ.
    /// Each row uses its exact diagonal derivative and the latest other
    /// forces. Check every residual with the same complete force vector
    /// before accepting. A failed solve leaves both frames untouched.
    pub(crate) fn couple(self, other: Self, pads: [Pad; N]) -> Option<[Pressure; N]> {
        let mut force = [0.; N];
        let delta = |i: usize, j: usize| self.per_newton[i][j] + other.per_newton[i][j];
        let law = |i: usize, force: &[f64; N]| {
            let mut end = pads[i].gap + pads[i].drift + self.free[i] + other.free[i];
            for (j, f) in force.iter().enumerate() {
                end += delta(i, j) * f;
            }
            pads[i].pressure(end)
        };
        for _ in 0..12 {
            for i in 0..N {
                let (load, tangent) = law(i, &force);
                let slope = 1. + tangent * delta(i, i);
                let next = force[i] + (load.force - force[i]) / slope;
                if !(slope >= 1. && next.is_finite()) {
                    return None;
                }
                force[i] = next.max(0.);
            }
            let result = std::array::from_fn(|i| law(i, &force).0);
            if (0..N).all(|i| (result[i].force - force[i]).abs() <= 1e-13 * pads[i].stiffness) {
                return Some(result);
            }
        }
        None
    }
}

impl Mobility<2> {
    /// Normal pressure and a dissipative tangent along the slip. For
    /// each candidate N, eliminate the viscous response S = -c Δt / h,
    /// where Δt includes the acceleration from BOTH forces. Truncate it
    /// to the Coulomb interval. Feed its derivative into the normal
    /// solve, including the change of limit at sliding contact.
    pub(crate) fn friction(
        self,
        other: Self,
        pad: Pad,
        lateral: f64,
        grip: f64,
    ) -> Option<(Pressure, f64)> {
        let d = |i: usize, j: usize| self.per_newton[i][j] + other.per_newton[i][j];
        let x = pad.gap + pad.drift + self.free[0] + other.free[0];
        let y = lateral + self.free[1] + other.free[1];
        // Twice the normal relaxation time limits tangential reversal
        // under the longest of the pressure steps.
        let inv = (d(1, 1) + 2. / pad.damping_rate).recip();
        let mut n = 0.;
        for _ in 0..12 {
            let slip = y + d(1, 0) * n;
            let unconstrained = -slip * inv;
            let bound = grip * n;
            let (s, ds) = if unconstrained.abs() > bound {
                let slope = grip.copysign(unconstrained);
                (slope * n, slope)
            } else {
                (unconstrained, -d(1, 0) * inv)
            };
            let end = x + d(0, 0) * n + d(0, 1) * s;
            let (mut pressure, tangent) = pad.pressure(end);
            let residual = pressure.force - n;
            if residual.abs() <= 1e-13 * pad.stiffness {
                let work = -s * (slip + d(1, 1) * s);
                if work < 0. || !work.is_finite() {
                    return None;
                }
                pressure.loss += work;
                pressure.force = n;
                return Some((pressure, s));
            }
            let slope = 1. + tangent * (d(0, 0) + d(0, 1) * ds);
            if !slope.is_finite() || slope < 1. {
                return None;
            }
            n = (n + residual / slope).max(0.);
        }
        None
    }
}

#[cfg(test)]
#[test]
fn t04_reuse_pressure_factor_only_for_an_unchanged_operator() {
    use super::{PressureFactor, Structure};
    use crate::craft::{Craft, Part};
    use std::sync::Arc;

    let mut craft = Craft::decode("KSP7 0 Ba").unwrap();
    craft.attach(Part::GR1, 0, 0, 10, 8).unwrap();
    let mut frame = Structure::new(&craft, &craft.check());
    let mut fuel = vec![0.; frame.stacks[0].members.len()];
    let h = 0.0001;
    let port = Port {
        slot: 0,
        arm: Vec3::Z,
        axis: Vec3::X,
        couple: Vec3::ZERO,
    };
    let mut factor = PressureFactor::default();
    let first = frame
        .surface_response(0, &fuel, [port], h, Vec3::ZERO, &mut factor)
        .unwrap();
    let original = factor.0.clone().unwrap();
    let solve = |frame: &Structure, fuel: &[f64], h, cache: &mut PressureFactor| {
        let shifted = Port {
            arm: Vec3::Z * 2.,
            ..port
        };
        let response = frame
            .surface_response(0, fuel, [shifted], h, Vec3::Y, cache)
            .unwrap();
        (response.free, response.per_newton)
    };
    let next = solve(&frame.clone(), &fuel, h, &mut factor);
    assert!(Arc::ptr_eq(&original, factor.0.as_ref().unwrap()));
    assert_ne!(first.free, next.0);
    assert_ne!(first.per_newton, next.1);
    assert_eq!(
        next,
        solve(&frame, &fuel, h, &mut PressureFactor::default())
    );

    assert!(factor.get(&frame.stacks, 1, &fuel, h).is_none());
    assert!(factor.get(&frame.stacks, 0, &fuel, h.next_up()).is_none());
    fuel[0] = 0.5;
    assert!(factor.get(&frame.stacks, 0, &fuel, h).is_none());
    let refilled = solve(&frame, &fuel, h, &mut factor);
    assert_ne!(refilled, next);
    assert_eq!(
        refilled,
        solve(&frame, &fuel, h, &mut PressureFactor::default())
    );
    assert!(!Arc::ptr_eq(&original, factor.0.as_ref().unwrap()));

    // Even an edit with no other strong reference must invalidate the tree.
    assert_eq!(Arc::strong_count(&frame.stacks), 1);
    frame.set_dry_mass(0, frame.stacks[0].members[0].dry + 5.);
    assert!(factor.get(&frame.stacks, 0, &fuel, h).is_none());
    let modified = solve(&frame, &fuel, h, &mut factor);
    assert_ne!(modified, refilled);
    assert_eq!(
        modified,
        solve(&frame, &fuel, h, &mut PressureFactor::default())
    );
}

#[cfg(test)]
#[test]
fn t04_root_ports_match_full_tree_mobility() {
    use super::{DAMPING, PressureFactor, Structure};
    use crate::craft::{Craft, Part};

    let mut craft = Craft::decode("KSP7 0 Ba").unwrap();
    for row in [-30, -10, 10, 30] {
        craft.attach(Part::GR1, 0, 0, row, 8).unwrap();
    }
    let frame = Structure::new(&craft, &craft.check());
    let stack = &frame.stacks[0];
    let n = stack.members.len();
    assert_eq!(n, 33);

    let fuel = vec![0.; n];
    let masses: Vec<_> = stack.members.iter().map(|m| Mass::new(m, 0.)).collect();
    let h = 0.001;
    let half = 0.5 * h;
    let mut factor = PressureFactor::default();
    let step = Step {
        masses: &masses,
        springs: &stack.springs,
        history: &frame.history,
        damping: DAMPING,
        patch: &[],
    };
    // Both forces act at the same off-center point. The shear load
    // also applies a free couple about the contact normal.
    let normal = Port {
        slot: 0,
        arm: Vec3::new(0.31, -0.18, 0.27),
        axis: Vec3::X,
        couple: Vec3::ZERO,
    };
    let shear = Port {
        axis: Vec3::Y,
        couple: Vec3::X * 0.22,
        ..normal
    };
    let ports = [normal, shear];
    let mobility = frame
        .surface_response(0, &fuel, ports, h, Vec3::ZERO, &mut factor)
        .unwrap();
    assert!(mobility.per_newton[0][1].abs() > 1e-14);

    let blocks = factor.get(&frame.stacks, 0, &fuel, h).unwrap();
    let mut load = vec![Loads::default(); n];
    let mut acceleration = vec![Deflection::default(); n];
    for (j, port) in ports.into_iter().enumerate() {
        load[0] = port.load(1.);
        assert!(step.tree(blocks, half, &load, &mut acceleration));
        for (i, read) in ports.into_iter().enumerate() {
            let full = half * h * read.read(&acceleration);
            assert_eq!(
                mobility.per_newton[i][j], full,
                "mobility row {i}, unit load {j}"
            );
        }
    }
}

#[cfg(test)]
// With two 2 kg bodies the reduced mass is 1 kg. During compression
// x(t) = t exp(−ωt). At 1/ω the velocity vanishes, then the spring
// releases with a quarter of a free oscillation. Check the entire work
// account, including a first touch between samples.
#[test]
fn t04_damped_pad_returns_only_the_stored_energy() {
    let omega = 80.;
    let h = 0.00001;
    let body = Mobility {
        free: [0.],
        per_newton: [[0.25 * h * h]],
    };
    let clearance = 3.25 * h;
    let (mut gap, mut speed) = (clearance, -1.);
    let (mut peak, mut lost) = (0_f64, 0.);
    let mut time = 0.;
    while speed < 0. || gap < 0. {
        assert!(time < 0.05);
        let pad = Pad {
            gap,
            drift: speed * h,
            stiffness: omega * omega,
            damping_rate: 2. * omega / h,
            rise: 0.,
        };
        let [press] = body.couple(body, [pad]).unwrap();
        let next = speed + h * press.force;
        gap += 0.5 * h * (speed + next);
        assert!((gap - press.end).abs() < 1e-14);
        assert!(press.loss >= 0. && press.force >= 0.);
        speed = next;
        peak = peak.max(-gap);
        lost += press.loss;
        time += h;
        let energy = 0.5 * (speed * speed + (gap.min(0.) * omega).powi(2));
        assert!((energy + lost - 0.5).abs() < 1e-12);
    }
    let release = clearance + (1. + std::f64::consts::FRAC_PI_2) / omega;
    eprintln!("T04 damped return {speed:.9} m/s at {time:.8} s, {lost:.9} J lost");
    assert!((time - release).abs() < h);
    assert!((speed - (-1_f64).exp()).abs() < 1e-6);
    assert!((peak * omega - speed).abs() < 1e-6);
}
