//! Independent 25 ms work check. Assemble a mixed system from the baked
//! inertias and *compliances*. Neither a stiffness inversion nor the
//! production mass relief, spring scatter or velocity solve is used.
use super::*;

const BETA: f64 = 0.025 * (0.025 + 0.0015);

fn components(v: Vec3, w: Vec3) -> [f64; 6] {
    [v.x, v.y, v.z, w.x, w.y, w.z]
}

fn axis(i: usize) -> (Vec3, Vec3) {
    let e = [Vec3::X, Vec3::Y, Vec3::Z][i % 3];
    if i < 3 {
        (e, Vec3::ZERO)
    } else {
        (Vec3::ZERO, e)
    }
}

// Row pivoting works for this indefinite matrix, including the six
// zero diagonal entries for the momentum constraints.
fn solve(mut a: Vec<Vec<f64>>) -> Vec<f64> {
    let n = a.len();
    for col in 0..n {
        let pivot = (col..n)
            .max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))
            .unwrap();
        a.swap(pivot, col);
        let (top, rest) = a.split_at_mut(col + 1);
        let p = &top[col];
        assert!(p[col].abs() > 1e-20);
        for row in rest {
            let factor = row[col] / p[col];
            if factor != 0. {
                for j in col + 1..=n {
                    row[j] -= factor * p[j];
                }
            }
        }
    }
    let mut x = vec![0.; n];
    for i in (0..n).rev() {
        let mut b = a[i][n];
        for j in i + 1..n {
            b -= a[i][j] * x[j];
        }
        x[i] = b / a[i][i];
    }
    x
}

impl Structure {
    pub(crate) fn dense_pulse_work(&self, row: usize, fuel: &[f64], loads: &[Loads]) -> f64 {
        self.mixed_solution(row, fuel, loads).0
    }

    // Unknowns are member velocities v, socket impulses q and the rigid
    // twist u. The blocks obey Mv + B' q + MR u = J, Bv = Cq/beta,
    // R' Mv = 0. R maps a rigid twist about the origin to all members.
    fn mixed_solution(&self, row: usize, fuel: &[f64], loads: &[Loads]) -> (f64, f64) {
        let stack = &self.stacks[row];
        let count = stack.members.len();
        assert_eq!(loads.len(), count);
        assert_eq!(fuel.len(), count);
        // Only a closed gap changes the linear operator. Check each
        // endpoint directly before accepting a wall-free reference.
        for wall in &stack.walls.rows {
            let e = wall.ends;
            let point = |i: usize, arm| {
                let pose = self.pose[stack.members[i].id];
                pose.translation + pose.rotation.cross(arm)
            };
            let gap = wall.gap + wall.normal.dot(point(e.b, e.rb) - point(e.a, e.ra));
            assert!(gap >= 0., "unsupported active wall at {gap} m");
        }
        let rigid = 6 * (count + stack.joints.len());
        let n = rigid + 6;
        let mut a = vec![vec![0.; n + 1]; n];
        for (i, m) in stack.members.iter().enumerate() {
            let kg = m.dry + fuel[i];
            let j = components(loads[i].force, loads[i].torque);
            for d in 0..6 {
                let (v, w) = axis(d);
                let inertia = m.own.apply(w) * kg;
                let mass = components(v * kg, inertia);
                let mode = components((v + w.cross(m.center)) * kg, inertia);
                for k in 0..6 {
                    a[6 * i + k][6 * i + d] = mass[k];
                    a[6 * i + k][rigid + d] = mode[k];
                    a[rigid + d][6 * i + k] = mode[k];
                }
                a[6 * i + d][n] = j[d];
            }
        }
        for (i, j) in stack.joints.iter().enumerate() {
            let base = 6 * (count + i);
            for d in 0..6 {
                let (force, torque) = axis(d);
                let c = j.flexibility.displacement(Loads { force, torque });
                for (k, value) in components(c.translation, c.rotation)
                    .into_iter()
                    .enumerate()
                {
                    a[base + k][base + d] = -value / BETA;
                }
                for (slot, sign) in [(j.parent, -1.), (j.child, 1.)] {
                    let arm = j.socket - stack.members[slot].center;
                    let wrench = components(force, torque + arm.cross(force));
                    for (k, value) in wrench.into_iter().enumerate() {
                        a[6 * slot + k][base + d] = sign * value;
                        a[base + d][6 * slot + k] = sign * value;
                    }
                }
            }
        }
        let x = solve(a.clone());
        let mut supplied = 0.;
        let mut stored = 0.;
        // Linear work against an existing unforced vibration, from
        // the same transform at 1/T. This signed term excludes previous
        // pending impulses and is separate from the resting estimate.
        let position: Vec<_> = stack
            .members
            .iter()
            .flat_map(|m| {
                let d = self.pose[m.id];
                components(d.translation, d.rotation)
            })
            .collect();
        let mut cross = 0.;
        for (i, eq) in a.iter().enumerate() {
            let dot = |range: std::ops::Range<usize>| range.map(|k| eq[k] * x[k]).sum::<f64>();
            let scale = eq.iter().zip(&x).map(|(c, v)| (c * v).abs()).sum::<f64>();
            assert!((dot(0..n) - eq[n]).abs() < 2e-10 * (1. + scale));
            if i < 6 * count {
                supplied += eq[n] * x[i];
                let momentum = dot(0..6 * count);
                stored += x[i] * momentum;
                if let Some(v) = self.rates.get(stack.members[i / 6].id) {
                    cross += momentum * components(v.translation, v.rotation)[i % 6];
                }
            } else if i < rigid {
                stored -= x[i] * dot(6 * count..rigid);
                let j = &stack.joints[i / 6 - count];
                let rest = self.history[j.id].rest();
                let sign = if j.reversed { -1. } else { 1. };
                let displacement = eq.iter().zip(&position).map(|(b, y)| b * y).sum::<f64>();
                let strain =
                    displacement - sign * components(rest.translation, rest.rotation)[i % 6];
                cross -= 0.025 / BETA * x[i] * strain;
            }
        }
        assert!((supplied - stored).abs() < 1e-9 * (1. + stored.abs()));
        assert!(stored >= -1e-12);
        assert!(cross.is_finite());
        (0.5 * stored, cross)
    }
}

fn localized() -> Vec<Loads> {
    let mut loads = vec![Loads::default(); 20];
    loads[19] = Loads {
        force: Vec3::new(60., -35., 19.),
        torque: Vec3::new(3., 8., -4.),
    };
    loads[6] = Loads {
        force: Vec3::new(-7., 20., 1.),
        torque: Vec3::new(-2., -3., 5.),
    };
    loads
}

fn branch(extra_edge: bool) -> Stack {
    let mut frame = ladder();
    frame.joints.truncate(19 + usize::from(extra_edge));
    Stack::bake(frame.members, frame.joints)
}

#[test]
fn pulse_reference_analytic_and_free_modes() {
    assert_eq!(env!("PULSE_CHECK"), std::env::var("PULSE_CHECK").unwrap());
    assert_eq!(
        env!("CARGO_MANIFEST_DIR"),
        std::env::current_dir().unwrap().to_str().unwrap()
    );
    assert!(
        std::process::Command::new("/usr/bin/shasum")
            .args(["-a", "256"])
            .arg(std::env::current_exe().unwrap())
            .status()
            .unwrap()
            .success()
    );
    let template = ladder();
    let check = |count: usize| {
        let members = template.members[..count].to_vec();
        let joints = template
            .joints
            .iter()
            .copied()
            .filter(|j| j.child < count)
            .collect();
        let mut f = Structure::from_stacks(vec![Stack::bake(members, joints)], count, count);
        let mut loads = vec![Loads::default(); count];
        loads[0].force = Vec3::Y * 16.;
        let fuel = &vec![0.; count];
        let expected = if count == 1 {
            0.
        } else {
            64. / (2. + 2. * BETA * 200_000.)
        };
        let dense = f.dense_pulse_work(0, fuel, &loads);
        assert!((dense - expected).abs() < 1e-12);
        if count == 2 {
            // The two rates are ±8/(2+2βk). Choose initial rates ±0.5 m/s
            // and 1 mm strain. Reversing both can make total work negative.
            f.rates = vec![Deflection::default(); 2];
            for sign in [-1., 1.] {
                f.rates[0].translation = Vec3::Y * (0.5 * sign);
                f.rates[1].translation = Vec3::Y * (-0.5 * sign);
                f.pose[1].translation = Vec3::Y * (0.001 * sign);
                let (resting, cross) = f.mixed_solution(0, fuel, &loads);
                assert!((cross - sign * 1.5 * expected).abs() < 1e-12);
                assert_eq!(resting + cross < 0., sign < 0.);
            }
        }
        assert!((f.checked_estimate(0, fuel, &mut loads, true).unwrap() - expected).abs() < 1e-12);
    };
    check(1);
    check(2);
    let mut f = Structure::from_stacks(vec![branch(false)], 20, 29);
    let fuel = [0.; 20];
    let mut uniform = [Loads {
        force: Vec3::Y * 8.,
        ..Default::default()
    }; 20];
    assert!(f.dense_pulse_work(0, &fuel, &uniform) < 1e-20);
    assert_eq!(f.checked_estimate(0, &fuel, &mut uniform, true), Some(0.));
}

#[test]
fn pulse_reference_unequal_branches() {
    let fuel: Vec<_> = (0..20).map(|i| (i % 5) as f64 * 0.75).collect();
    let mut f = Structure::from_stacks(vec![branch(false)], 20, 29);
    let expected = f.dense_pulse_work(0, &fuel, &localized());
    assert!(expected > 0.);
    for scale in [1., -1., 2.] {
        let mut loads = localized();
        for j in &mut loads {
            j.force = j.force * scale;
            j.torque = j.torque * scale;
        }
        let work = f.dense_pulse_work(0, &fuel, &loads);
        assert_eq!(
            f.checked_estimate(0, &fuel, &mut loads.clone(), false),
            None
        );
        let estimate = f.checked_estimate(0, &fuel, &mut loads, true);
        if env!("PULSE_CHECK") == "candidate" {
            assert!((estimate.unwrap() - work).abs() < 1e-8 * work);
        } else {
            assert_eq!(estimate, None);
        }
        eprintln!("branch scale={scale} dense={work} estimate={estimate:?}");
        assert!((work - expected * scale * scale).abs() < 1e-9);
        // Check the in-place relieved source as well as the scalar work.
        let mut force = Vec3::ZERO;
        let mut torque = Vec3::ZERO;
        for (m, j) in f.stacks[0].members.iter().zip(loads) {
            force = force + j.force;
            torque = torque + j.torque + m.center.cross(j.force);
        }
        assert!(force.len() < 1e-10 && torque.len() < 1e-10);
    }
    // The two leaves on each rung are independent until the final edge.
    let mut stack = branch(false);
    for children in stack.joints[..18].chunks_exact_mut(2) {
        children.swap(0, 1);
    }
    let mut reordered =
        Structure::from_stacks(vec![Stack::bake(stack.members, stack.joints)], 20, 29);
    assert!((reordered.dense_pulse_work(0, &fuel, &localized()) - expected).abs() < 1e-9);
    if env!("PULSE_CHECK") == "candidate" {
        let work = reordered
            .checked_estimate(0, &fuel, &mut localized(), true)
            .unwrap();
        assert!((work - expected).abs() < 1e-8 * expected);
    }
}

#[test]
fn pulse_reference_unsupported_graphs() {
    let fuel: Vec<_> = (0..20).map(|i| (i % 5) as f64 * 0.75).collect();
    for cycle in [true, false] {
        let mut stack = branch(cycle);
        if !cycle {
            stack.walls.rows.push(transient::Normal {
                ends: stack.springs[0].ends,
                normal: Vec3::X,
                gap: -0.001,
                stiffness: 1e8,
            });
        }
        let mut f = Structure::from_stacks(vec![stack], 20, 29);
        assert_eq!(f.checked_estimate(0, &fuel, &mut localized(), true), None);
    }
    let mut f = Structure::from_stacks(vec![branch(false)], 20, 29);
    for invalid in [f64::NAN, f64::INFINITY] {
        let mut loads = localized();
        loads[1].force.x = invalid;
        assert_eq!(f.checked_estimate(0, &fuel, &mut loads, true), None);
    }
}

// The optional replay reads original inputs only. A snapshot contains
// no estimated work, balanced load vector or candidate solution.
#[test]
#[ignore = "needs both pre-balance snapshots of a changed contact"]
fn pulse_reference_exports() {
    let files = std::env::var_os("PULSE_INPUTS").unwrap();
    let paths: Vec<_> = std::env::split_paths(&files).collect();
    assert!(!paths.is_empty() && paths.len().is_multiple_of(2));
    for pair in paths.chunks_exact(2) {
        let mut dense = [0.; 2];
        let mut failed = false;
        for (side, path) in pair.iter().enumerate() {
            let data = std::fs::read(path).unwrap();
            let (mut model, row, fuel, loads): (Structure, usize, Vec<f64>, Vec<Loads>) =
                bincode::deserialize(&data).unwrap();
            let stack = &model.stacks[row];
            let count = stack.members.len();
            let loads = &loads[..count];
            let fuel = &fuel[..count];
            assert!(count > 1 && stack.joints.len() + 1 == count);
            let (work, cross) = model.mixed_solution(row, fuel, loads);
            dense[side] = work;
            let original = model.checked_estimate(row, fuel, &mut loads.to_vec(), false);
            failed |= original.is_none();
            let recovered = model.checked_estimate(row, fuel, &mut loads.to_vec(), true);
            eprintln!(
                "input {path:?} members={count} baseline={original:?} estimate={recovered:?} dense={work} free_cross={cross} with_free_motion={}",
                work + cross
            );
            if env!("PULSE_CHECK") == "candidate" {
                let value = recovered.unwrap();
                assert!((value - dense[side]).abs() < 1e-7 * (1. + dense[side]));
                if let Some(prev) = original {
                    assert_eq!(prev, value);
                }
            } else {
                assert_eq!(original, recovered);
            }
        }
        assert!(failed && dense[0] + dense[1] > 1e-15);
        eprintln!("input split first={}", dense[0] / (dense[0] + dense[1]));
    }
}
