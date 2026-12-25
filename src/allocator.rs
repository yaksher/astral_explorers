//! Bounded-variable simplex with seven rows, independent of jet count.
//! Six signed discrepancies absorb impossible commands. The last row is
//! shared supply remaining. Costs are ordered lexicographically, first
//! the sum of absolute errors on the priority axes, then the other three,
//! then consumption. No penalty ratio or torque-to-force unit conversion.
//!
//! x_basic = rhs - A z. Each nonbasic z is a distance from its current
//! bound. At every pivot z = 0 gives a complete, feasible allocation.
use super::{Jet, Priority, Wrench};
use std::cmp::Ordering;

const ROWS: usize = 7;
const EPS: f64 = 1e-11;
// A projected unit of thrust can couple through microradians of
// deflection. Do not invert that noise into a million-fold basis change.
// Retain the full physical columns when reconstructing the residual.
const PIVOT_MIN: f64 = 1e-6;
const BOUND_EPS: f64 = 1e-10;

#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct Allocation {
    pub achieved: Wrench,
    /// Achieved minus requested, so a shortfall is negative on a positive axis.
    pub residual: Wrench,
    pub flow: f64,
    pub iterations: usize,
    pub exhausted: bool,
}

#[derive(Debug, Clone, Copy)]
struct Variable {
    id: usize,
    upper: f64,
    reversed: bool,
}

impl Variable {
    fn new(id: usize, upper: f64) -> Self {
        Self {
            id,
            upper,
            reversed: false,
        }
    }

    // Physical nozzles, six errors, supply slack, six opposite errors.
    fn error_tier(self, jets: usize) -> Option<usize> {
        let row = self.id.checked_sub(jets)? % ROWS;
        (row < 6).then_some(row / 3)
    }

    fn write(self, distance: f64, outputs: &mut [f64]) {
        // Slack and error variables have IDs outside the output slice.
        if let Some(out) = outputs.get_mut(self.id) {
            *out = if self.reversed {
                self.upper - distance
            } else {
                distance
            }
            .clamp(0., self.upper);
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Column {
    factors: [f64; ROWS],
    cost: [f64; 3],
    variable: Variable,
}

impl Column {
    // Price a direction in units of the largest variable movement.
    // Reversing the same edge through a different entering variable
    // then sees the same cost tolerance, even for a nearly flat edge.
    fn improves(&self, matched: bool) -> bool {
        // If there is no remaining discrepancy, do not spend fuel
        // reducing a sub-pivot gradient. Bounds can discard that tiny
        // row while still opening two opposing valves to full power.
        if matched && self.cost[2] >= 0. && self.cost[0] > -PIVOT_MIN && self.cost[1] > -PIVOT_MIN {
            return false;
        }
        let scale = self.factors.iter().fold(1.0_f64, |a, x| a.max(x.abs()));
        self.cost
            .into_iter()
            .find(|v| v.abs() > EPS * scale)
            .is_some_and(|v| v < 0.)
    }

    fn reverse(&mut self) {
        self.variable.reversed = !self.variable.reversed;
        for x in &mut self.factors {
            *x = -*x;
        }
        for x in &mut self.cost {
            *x = -*x;
        }
    }

    // Eliminate the outgoing basic variable. The short fixed loops let
    // LLVM group adjacent coefficients into vector instructions.
    fn eliminate(&mut self, pivot: &Self, r: usize, inverse: f64) {
        let scale = self.factors[r] * inverse;
        if scale == 0. {
            return;
        }
        for (x, p) in self.factors.iter_mut().zip(pivot.factors) {
            *x -= scale * p;
        }
        self.factors[r] = scale;
        for (x, p) in self.cost.iter_mut().zip(pivot.cost) {
            *x -= scale * p;
        }
    }
}

fn compare(a: [f64; 3], b: [f64; 3]) -> Ordering {
    for (x, y) in a.into_iter().zip(b) {
        if (x - y).abs() > EPS {
            return x.total_cmp(&y);
        }
    }
    Ordering::Equal
}

#[derive(Debug, Default)]
pub struct Mixer {
    pending: Vec<Column>,
}

impl Mixer {
    /// Reuse one workspace across control ticks. The input order is
    /// the stable hardware order, including zero-capacity disabled jets.
    pub fn allocate(
        &mut self,
        jets: &[Jet],
        demand: Wrench,
        priority: Priority,
        supply: f64,
        outputs: &mut [f64],
    ) -> Allocation {
        assert_eq!(jets.len(), outputs.len());
        assert!(supply >= 0.);
        let target = demand.components(priority);
        assert!(target.iter().all(|d| d.is_finite()));
        if jets.is_empty() || demand == Wrench::default() || supply == 0. {
            outputs.fill(0.);
            return Allocation {
                residual: Wrench::default().difference(demand),
                ..Allocation::default()
            };
        }
        let directions = target.map(|x| if x < 0. { -1. } else { 1. });
        let mut rhs = [if supply.is_finite() { supply } else { 0. }; ROWS];
        rhs[..6].copy_from_slice(&target.map(f64::abs));
        let mut basic: [Variable; ROWS] =
            std::array::from_fn(|r| Variable::new(jets.len() + r, f64::INFINITY));
        let columns = &mut self.pending;
        columns.clear();
        columns.reserve(jets.len() + 6);
        for (id, jet) in jets.iter().enumerate() {
            if jet.limit == 0. {
                outputs[id] = 0.;
                continue;
            }
            let mut factors = [if supply.is_finite() { jet.cost } else { 0. }; ROWS];
            let mut cost = [0., 0., jet.cost];
            for (r, gain) in jet.column.components(priority).into_iter().enumerate() {
                let k = gain * directions[r];
                factors[r] = k;
                cost[r / 3] -= k;
            }
            columns.push(Column {
                factors,
                cost,
                variable: Variable::new(id, jet.limit),
            });
        }
        // Start with all positive discrepancies basic (after the sign
        // flip above). The negative partner allows crossing through zero.
        for r in 0..6 {
            let mut factors = [0.; ROWS];
            factors[r] = -1.;
            let mut cost = [0.; 3];
            cost[r / 3] = 2.;
            columns.push(Column {
                factors,
                cost,
                variable: Variable::new(jets.len() + ROWS + r, f64::INFINITY),
            });
        }

        let budget = (4 * columns.len() + 24).min(1024);
        let mut iterations = 0;
        let mut degenerate = 0;
        let mut exhausted = true;
        while iterations < budget {
            // Switch to Bland's order on a run of zero-length pivots.
            let matched = rhs
                .iter()
                .zip(&basic)
                .all(|(&x, v)| x < BOUND_EPS || v.error_tier(jets.len()).is_none());
            let mut entering = None;
            let mut best = [f64::INFINITY; 3];
            let mut smallest = usize::MAX;
            for (i, c) in columns.iter().enumerate() {
                if !c.improves(matched) {
                    continue;
                }
                let order = if degenerate >= ROWS {
                    Ordering::Equal
                } else {
                    compare(c.cost, best)
                };
                if order == Ordering::Less || order == Ordering::Equal && c.variable.id < smallest {
                    entering = Some(i);
                    best = c.cost;
                    smallest = c.variable.id;
                }
            }
            let Some(j) = entering else {
                exhausted = false;
                break;
            };
            let pivot = columns[j];
            // Two-pass ratio test. Among rows whose bounds are reached
            // within the primal tolerance, prefer the largest pivot.
            // A near-zero cross-axis deflection and a unit coefficient
            // often both constrain the first step to exactly zero.
            let mut relaxed = pivot.variable.upper;
            let mut travel = [f64::INFINITY; ROWS];
            for (i, &k) in pivot.factors.iter().enumerate() {
                let room = if k > PIVOT_MIN {
                    rhs[i]
                } else if k < -PIVOT_MIN {
                    basic[i].upper - rhs[i]
                } else {
                    continue;
                }
                .max(0.);
                let scale = k.abs().recip();
                travel[i] = room * scale;
                relaxed = relaxed.min((room + BOUND_EPS) * scale);
            }
            let mut limit = pivot.variable.upper;
            let mut leave = None;
            let mut strength = 0.;
            let mut id = pivot.variable.id;
            for (i, &steps) in travel.iter().enumerate() {
                if steps > relaxed || !steps.is_finite() {
                    continue;
                }
                let gain = pivot.factors[i].abs();
                if gain > strength || gain == strength && basic[i].id < id {
                    limit = steps;
                    id = basic[i].id;
                    strength = gain;
                    leave = Some(i);
                }
            }
            // An improving ray must be bounded by either a nozzle or
            // an error variable. Preserve the last feasible answer if
            // numerical rank loss prevents a reliable step.
            if !limit.is_finite() {
                break;
            }
            degenerate = if limit <= EPS { degenerate + 1 } else { 0 };
            iterations += 1;
            for (i, d) in rhs.iter_mut().enumerate() {
                *d = (*d - pivot.factors[i] * limit).clamp(0., basic[i].upper);
            }
            let Some(r) = leave else {
                columns[j].reverse();
                continue;
            };
            let divisor = pivot.factors[r];
            let mut outgoing = basic[r];
            let mut unit = [0.; ROWS];
            unit[r] = divisor.signum();
            if divisor < 0. {
                outgoing.reversed = !outgoing.reversed;
            }
            rhs[r] = limit;
            basic[r] = pivot.variable;
            // With every discrepancy of a tier nonbasic, its value
            // is exactly zero. Its reduced costs are exactly its raw
            // costs. Clear accumulated cancellation before optimizing
            // the next tier so roundoff cannot spend extra propellant.
            let locked = outgoing
                .error_tier(jets.len())
                .filter(|&t| basic.iter().all(|v| v.error_tier(jets.len()) != Some(t)));
            columns[j] = Column {
                variable: outgoing,
                factors: unit,
                cost: [0.; 3],
            };
            let inverse = divisor.recip();
            for col in &mut *columns {
                col.eliminate(&pivot, r, inverse);
                if let Some(t) = locked {
                    col.cost[t] = f64::from(col.variable.error_tier(jets.len()) == Some(t));
                }
            }
        }
        for c in columns.iter() {
            c.variable.write(0., outputs);
        }
        for (v, x) in basic.into_iter().zip(rhs) {
            v.write(x, outputs);
        }
        // Reconstruct from the physical columns, never the tableau.
        let mut achieved = Wrench::default();
        let mut flow = 0.;
        for (jet, &x) in jets.iter().zip(outputs.iter()) {
            achieved.add(jet.column, x);
            flow += jet.cost * x;
        }
        if flow > supply {
            let scale = supply / flow;
            for x in outputs {
                *x *= scale;
            }
            achieved.force = achieved.force * scale;
            achieved.torque = achieved.torque * scale;
            flow = supply;
        }
        Allocation {
            achieved,
            residual: achieved.difference(demand),
            flow,
            iterations,
            exhausted,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::Vec3;

    // Independent planar oracle. On each side of the target force and
    // torque lines the objective is linear, so try every feasible vertex.
    fn oracle(
        arm: [f64; 2],
        cap: [f64; 2],
        flow: [f64; 2],
        supply: f64,
        target: [f64; 2],
        priority: Priority,
    ) -> [f64; 2] {
        let [a, b] = arm;
        let [q, p] = flow;
        let lines = [
            [1., 0., 0.],
            [1., 0., cap[0]],
            [0., 1., 0.],
            [0., 1., cap[1]],
            [q, p, supply],
            [1., 1., target[0]],
            [a, b, target[1]],
        ];
        let mut answer = [0.; 2];
        let mut best = [f64::INFINITY; 3];
        for (i, &[u, v, s]) in lines.iter().enumerate() {
            for &[w, z, t] in &lines[..i] {
                let d = u * z - v * w;
                if d.abs() < 1e-13 || !t.is_finite() || !s.is_finite() {
                    continue;
                }
                let (x, y) = ((s * z - v * t) / d, (u * t - w * s) / d);
                let rate = x * q + y * p;
                if x < -1e-9
                    || y < -1e-9
                    || x > cap[0] + 1e-9
                    || y > cap[1] + 1e-9
                    || rate > supply + 1e-9
                {
                    continue;
                }
                let f = (x + y - target[0]).abs();
                let m = (a * x + b * y - target[1]).abs();
                let cost = if priority == Priority::Attitude {
                    [m, f, rate]
                } else {
                    [f, m, rate]
                };
                if (0..3)
                    .find(|&k| (cost[k] - best[k]).abs() > 1e-10)
                    .is_some_and(|k| cost[k] < best[k])
                {
                    best = cost;
                    answer = [x, y];
                }
            }
        }
        answer
    }

    #[test]
    fn t06_two_jet_priority_and_shared_feed() {
        use Priority::{Attitude, Translation};
        let mut mixer = Mixer::default();
        let mut count = 0;
        let mut run = |center: f64,
                       cap: [f64; 2],
                       flow: [f64; 2],
                       supply: f64,
                       demand: [f64; 2],
                       priority: Priority| {
            let arms = [center - 1., center + 1.];
            let jets: [_; 2] =
                std::array::from_fn(|i| Jet::new(Vec3::Y * -arms[i], Vec3::X, cap[i], flow[i]));
            let want = Wrench {
                force: Vec3::X * demand[0],
                torque: Vec3::Z * demand[1],
            };
            let mut x = [f64::NAN; 2];
            let alloc = mixer.allocate(&jets, want, priority, supply, &mut x);
            let [p, q] = x;
            let (f, m) = (p + q, arms[0] * p + arms[1] * q);
            let val = oracle(arms, cap, flow, supply, demand, priority);
            let close = |a: f64, b: f64| (a - b).abs() < 1e-8;
            assert!(
                close(p, val[0]) && close(q, val[1]),
                "center {center} cap {cap:?} demand {demand:?} {priority:?} supply {supply} {x:?} vs {val:?} {alloc:?}"
            );
            assert!(close(alloc.flow, p * flow[0] + q * flow[1]) && alloc.flow <= supply);
            assert!(
                close(alloc.residual.force.x, f - demand[0])
                    && close(alloc.residual.torque.z, m - demand[1])
                    && !alloc.exhausted
            );
            count += 1;
            x
        };
        let full = [10.; 2];
        let unit = [1.; 2];
        let inf = f64::INFINITY;
        for (f, mode, expected) in [
            (12., Attitude, [7.5, 4.5]),
            (20., Attitude, [10., 6.]),
            (20., Translation, [10., 10.]),
        ] {
            let x = run(0.25, full, unit, inf, [f, 0.], mode);
            eprintln!("{mode:?} {f} N -> {x:?}");
            assert!((x[0] - expected[0]).abs() < 1e-8 && (x[1] - expected[1]).abs() < 1e-8);
        }
        for mode in [Attitude, Translation] {
            for center in [0., 0.25, -0.8, 1.8] {
                for cap in [full, [0., 10.], [10., 0.], [0.; 2]] {
                    for supply in [inf, 8., 12., 0.] {
                        for demand in [
                            [20., 0.],
                            [12., 0.],
                            [0., -4.],
                            [8., 7.],
                            [-1., -3.],
                            [0., 0.],
                        ] {
                            run(center, cap, [1., 0.5], supply, demand, mode);
                        }
                    }
                }
            }
        }
        eprintln!("matched {count} constrained two-jet solutions");
    }

    #[test]
    fn t06_deflected_ring_keeps_a_balanced_pair() {
        let mut mixer = Mixer::default();
        // Two opposite pairs at two stations. A few microradians of
        // elastic tilt should not call for two more opposing burns.
        for tilt in [1e-10, 1e-9, 1e-8, 1e-7, 1e-6, 2e-6, 1e-5, 1e-4] {
            let mut jets = Vec::new();
            for y in [1.11, -1.59] {
                for d in [Vec3::Z, Vec3::X, Vec3::Z * (-1.), Vec3::X * (-1.)] {
                    let arm = Vec3::Y * y + d * 1.595;
                    let axis = (d * (-1.) + Vec3::Y * (tilt * d.x * y) + Vec3::Z * (tilt * tilt))
                        .normalized();
                    jets.push(Jet::new(arm, axis, 4000., 0.0004));
                }
            }
            let request = Wrench {
                force: Vec3::X * 4106.,
                torque: Vec3::ZERO,
            };
            let mut out = [0.; 8];
            let r = mixer.allocate(&jets, request, Priority::Attitude, f64::INFINITY, &mut out);
            eprintln!("tilt {tilt} flow {:.9} iterations {}", r.flow, r.iterations);
            assert!(!r.exhausted && (r.flow - 1.6424).abs() < 1e-5);
            assert!(r.residual.force.len() < 0.05 && r.residual.torque.len() < 0.05);
        }
    }
}
