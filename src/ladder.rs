//! Shared T04 integration fixture. Slots 2*i and 2*i+1 are the pair
//! at row i. Use SI dimensions directly to keep this oracle independent
//! of catalog scales, cylinder approximations and f32 placement.
use super::*;

fn ladder() -> Stack {
    let members: Vec<_> = (0..20)
        .map(|id| {
            let row = id / 2;
            let z = row as f64 + if row >= 5 { 0.02 } else { 0. };
            let mut own = Tensor::default();
            own.diag = Vec3::new(1., 1., 1.) * (1. / 6.);
            Member {
                id,
                center: Vec3::new(0., (id % 2) as f64 - 0.5, z),
                dry: 2.,
                own,
                inv_force: 0.,
                inv_moment: 0.,
                pod: false,
            }
        })
        .collect();
    let mut joints = Vec::with_capacity(28);
    let mut connect = |child: usize, parent: usize, id| {
        let a = members[child].center;
        let b = members[parent].center;
        joints.push(Joint {
            id,
            reversed: false,
            continuous: false,
            stack_separator: false,
            reseated: false,
            child,
            parent,
            part: Part::Tank,
            release: (id == 10 || id == 11).then_some(0),
            socket: (a + b) * 0.5,
            normal: (a - b).normalized(),
            strut_length: 0.,
            inv_force: 0.,
            inv_moment: 0.,
            flexibility: Compliance::springs(200_000., 2_000.),
            shell: Compliance::default(),
            limits: Limits {
                lever: 0.5,
                jam: f64::INFINITY,
                fracture: f64::INFINITY,
            },
            wall_scale: 0.,
            mount_crush: 0.,
        });
    };
    for i in (2..20).rev() {
        connect(i, i - 2, i);
    }
    connect(1, 0, 1);
    for i in 1..10 {
        connect(2 * i + 1, 2 * i, 19 + i);
    }
    Stack::bake(members, joints)
}

#[test]
fn t04_redundant_cut_and_two_loaded_couplers() {
    let stack = ladder();
    let mut history = vec![Set::default(); 29];
    let mass = stack.dry.mass;
    let center = stack.dry.first * mass.recip();
    let mut inertia = stack.dry.tensor;
    inertia.accumulate(Tensor::shift(center), -mass);
    assert_eq!(stack.joints.len() + 1 - stack.members.len(), 9);
    assert!((mass - 40.).abs() < 1e-9);
    assert!((center - Vec3::Z * 4.51).len() < 1e-9);
    let expected = Vec3::new(348.6706666667, 338.6706666667, 16.6666666667);
    assert!((inertia.diag - expected).len() < 1e-8);
    for id in [1, 6, 20] {
        let redundant = Release::partition(&stack, &history, |j| j.id == id);
        assert_eq!(redundant.lost, 0);
        assert!(redundant.components().is_empty());
    }
    // Shift the upper half by 0.5 mm. Reconstruct spring work from
    // the displacement at the actual anchors, then open both links.
    let offset = |i| if i >= 10 { 0.0005 } else { 0. };
    for j in &stack.joints {
        let distance = offset(j.child) - offset(j.parent);
        let load = Loads {
            force: Vec3::X * (200_000. * distance),
            ..Loads::default()
        };
        history[j.id].elastic = 0.5 * j.flexibility.displacement(load).work(load);
    }
    let cuts = Release::partition(&stack, &history, |j| j.release == Some(0));
    assert_eq!(cuts.components(), &[0xffc00]);
    assert_eq!(cuts.lost, 0xffc00);
    assert!((cuts.energy - 0.05).abs() < 1e-12);
    for lost in [true, false] {
        let count = stack
            .joints
            .iter()
            .filter(|j| cuts.lost.contains(j.child) == lost && cuts.lost.contains(j.parent) == lost)
            .count();
        assert_eq!(count, 13);
    }
}

#[test]
fn all_six_reactions_balance_on_every_cube_after_redundant_cuts() {
    let mut frame = Structure::from_stacks(vec![ladder()], 20, 29);
    let mut stages = [Stage::new(false, false)];
    stages[0].resize(20);
    let mut applied = [Loads::default(); 20];
    applied[19].force = Vec3::new(17., -12., 3.);
    applied[1].torque = Vec3::new(-2., 4., 6.);
    let spin = Vec3::new(0.1, 0.3, -0.2);
    // Include a misfit in a link whose direction can be reversed by
    // the next choice of spanning tree. A pure load-sharing heuristic
    // will fail both the preload and the local moment equations.
    frame.history[7].seam.translation = Vec3::X * 0.0004;
    frame.history[27].wall.rotation = Vec3::Z * 0.0003;
    for cut in [None, Some(1), Some(10), Some(24)] {
        if let Some(id) = cut {
            let stack = &mut std::sync::Arc::make_mut(&mut frame.stacks)[0];
            assert_eq!(
                Release::partition(stack, &frame.history, |j| j.id == id).lost,
                0
            );
            stack.joints.retain(|j| j.id != id);
            stack.reconnect();
        }
        let mut loads = applied;
        let stress = frame.update(&stages, spin, &mut loads, 0.1);
        let stack = &frame.stacks[0];
        let mut net = applied;
        stack.balance(&stages[0].loads, spin, &mut net);
        let mut energy = 0.;
        for (j, reported) in stack.joints.iter().zip(frame.reactions(0)) {
            let arm = |i: usize| j.socket - stack.members[i].center;
            let motion = |i: usize| frame.pose[i].shifted(arm(i));
            let stretch = motion(j.child) - motion(j.parent) - j.rest(&frame.history[j.id]);
            // Explicit primal spring assembly, independent of tree
            // reactions and the complementary-energy factorization.
            let force = stretch.translation * 200_000.;
            let torque = stretch.rotation * 2_000.;
            let sign = if j.reversed { -1. } else { 1. };
            assert!((reported.force - force * sign).len() < 1e-8);
            assert!((reported.torque - torque * sign).len() < 1e-8);
            energy += 0.5 * (stretch.translation.dot(force) + stretch.rotation.dot(torque));
            for (i, sign) in [(j.child, -1.), (j.parent, 1.)] {
                net[i].force = net[i].force + force * sign;
                net[i].torque = net[i].torque + (torque + arm(i).cross(force)) * sign;
            }
        }
        assert!(frame.history[28].elastic > 0.);
        assert!((stress.elastic_energy - energy).abs() < 1e-10);
        for n in net {
            assert!(
                n.force.len() < 1e-8 && n.torque.len() < 1e-8,
                "{cut:?}: {n:?}"
            );
        }
        // Rebuild from the opposite edge order. Socket signs, loads
        // and displacements must be independent of the traversal.
        let mut reversed = frame.clone();
        let other = &mut std::sync::Arc::make_mut(&mut reversed.stacks)[0];
        other.joints.reverse();
        other.reconnect();
        let mut loads = applied;
        reversed.update(&stages, spin, &mut loads, 0.1);
        for (a, b) in frame.pose.iter().zip(&reversed.pose) {
            assert!((a.translation - b.translation).len() < 1e-10);
            assert!((a.rotation - b.rotation).len() < 1e-10);
        }
        for a in frame.reactions(0) {
            let b = reversed.reactions(0).find(|b| a.slots == b.slots).unwrap();
            assert!((a.force - b.force).len() < 1e-8);
            assert!((a.torque - b.torque).len() < 1e-8);
        }
    }
}

use super::transient::{Ends, Mass, Normal, Step};

#[test]
fn t03_interior_load_and_rupture_at_actual_travel() {
    // Two ends of a rigid support, one movable junction between them.
    // In the support frame both ports stay fixed for every junction load.
    let mut rig = ladder();
    rig.members.truncate(2);
    for m in &mut rig.members {
        m.center = Vec3::ZERO;
    }
    let base = *rig.joints.iter().find(|j| j.id == 1).unwrap();
    let seams = [1, 2].map(|id| {
        let n = if id == 1 { Vec3::Y } else { Vec3::Y * -1. };
        Joint {
            id,
            normal: n,
            socket: n * -0.5,
            // The wall accounts for 40% of the compliance. Both it
            // and the 10 N seam yield in the transient below.
            flexibility: Compliance::springs(1_000., 2_000.),
            shell: Compliance::springs(2_500., 5_000.),
            wall_scale: 1. / (12. * 12.),
            inv_force: 0.1,
            limits: Limits {
                fracture: 0.020,
                ..base.limits
            },
            ..base
        }
    });
    let mut frame = Structure::from_stacks(vec![Stack::bake(rig.members, seams.to_vec())], 2, 3);
    let mut stages = [Stage::new(false, false)];
    stages[0].resize(2);
    let loads = |force: f64| {
        [-force, force].map(|q| Loads {
            force: Vec3::Y * q,
            ..Default::default()
        })
    };
    for q in [16., -16., 0.] {
        let s = frame.update(&stages, Vec3::ZERO, &mut loads(q), 0.01);
        let travel = frame.pose[1].translation - frame.pose[0].translation;
        assert!((travel - Vec3::Y * (q / 2000.)).len() < 1e-12);
        assert!((s.elastic_energy - q * q / 4000.).abs() < 1e-12);
        for (row, sign) in frame.reactions(0).zip([1., -1.]) {
            assert!((row.force.dot(row.normal) - sign * q / 2.).abs() < 1e-10);
        }
    }
    // Lose the redundant attachment. The survivor now carries q in full.
    frame.damage[2] = 1.;
    let single = frame.component(0, &Slots::all(2));
    let mut bent = single.clone();
    bent.history[1].seam.translation = Vec3::Y * 0.011;
    bent.history[1].dissipated = 0.11;
    // With 11 mm already set, travel crosses 20 mm below the 10 N yield.
    for q in [8.99, 9.01] {
        let s = bent.update(&stages, Vec3::ZERO, &mut loads(q), 0.01);
        assert!(s.utilization < 1.);
        assert_eq!(s.damage == 1., q > 9., "static {q} N {s:?}");
    }
    // In a dynamic solve the strain comes from the current poses. Flow
    // changes the rest length, not the total displacement of the socket.
    for length in [-0.01995, 0.01995, 0.02005] {
        let mut pulse = single.clone();
        pulse.pose[1].translation = Vec3::Y * length;
        let (s, _) = pulse.respond(
            &stages,
            Vec3::ZERO,
            &loads(1000. * length),
            &mut [Impact::default(); 2],
            (1. / 960.).into(),
            |_, _| {},
        );
        assert!(s.permanent > 0.0001);
        let accounted = s.elastic_energy + s.plastic_energy + s.vibration_energy + s.damping_loss;
        let initial = 500. * length * length;
        assert!(
            (accounted - initial).abs() < 1e-12,
            "{length} m: {accounted:.12} of {initial:.12} J, {s:?}"
        );
        assert_eq!(
            s.damage == 1.,
            length.abs() > 0.020,
            "pulse {length} m {s:?}"
        );
    }
}

#[test]
fn t03_pulse_work_matches_time_integration_and_rejects_rigid_motion() {
    let stack = ladder();
    let pair = Stack::bake(stack.members[..2].to_vec(), vec![stack.joints[18]]);
    let mut frame = Structure::from_stacks(vec![pair], 2, 2);
    let mut input = [Loads::default(); 2];
    input[0].force = Vec3::Y * 2.;
    input[1].force = Vec3::Y * 2.;
    let fuel = [0.; 2];
    assert_eq!(frame.pulse_work(0, &fuel, &mut input), Some(0.));
    input[0].force = Vec3::Y * 2.;
    let predicted = frame.pulse_work(0, &fuel, &mut input).unwrap();
    // Integrate the independent scalar relative equation for two free
    // 2 kg masses, using fine velocity-Verlet steps to accumulate work.
    let h = PULSE_TIME / 1024.;
    let (mut x, mut v, mut measured) = (0., 0., 0.);
    let (k, c) = (200_000., 300.);
    let force = |i: usize| (-((i as f64) * h) / PULSE_TIME).exp() / PULSE_TIME;
    for i in 0..16384 {
        let a = force(i) - k * x - c * v;
        let dx = h * (v + 0.5 * h * a);
        x += dx;
        v = (v + 0.5 * h * (a + force(i + 1) - k * x)) / (1. + 0.5 * h * c);
        measured += 0.5 * (force(i) + force(i + 1)) * dx;
    }
    eprintln!("projected {predicted:.10} J integrated {measured:.10} J");
    assert!((predicted - measured).abs() < 1e-5 * measured);
}

#[test]
fn t03_equal_impulse_distinguishes_short_pulse_from_full_period() {
    // Two free 2 kg sliders, reduced mass 1 kg. The force pair excites
    // just one axial coordinate and no rigid modes.
    let stack = ladder();
    let mut spring = stack.springs[18];
    spring.k = Compliance::springs(100., 1.).stiffness();
    let masses = [Mass::new(&stack.members[0], 0.); 2];
    let history = [Set::default(); 2];
    let step = Step {
        masses: &masses,
        springs: &[spring],
        history: &history,
        damping: 0.,
        patch: &[],
    };
    for duration in [0.01, std::f64::consts::TAU / 10.] {
        let mut x = [Deflection::default(); 2];
        let mut v = x;
        let mut a = x;
        let mut peak = 0_f64;
        let f = [-1., 1.].map(|sign| Loads {
            force: Vec3::Y * (sign / duration),
            ..Loads::default()
        });
        let h = duration / 512.;
        for _ in 0..512 {
            assert!(step.acceleration(h, &x, &v, &f, &mut a, &mut []));
            assert_eq!(step.commit(h, &mut x, &mut v, &a), 0.);
            peak = peak.max((x[1].translation.y - x[0].translation.y).abs());
        }
        let amplitude = (x[1].translation.y - x[0].translation.y)
            .hypot((v[1].translation.y - v[0].translation.y) / 10.);
        let angle = 5. * duration;
        assert!((amplitude - 0.1 * (angle.sin() / angle).abs()).abs() < 2e-6);
        assert_eq!(amplitude > 0.05, duration < 0.1);
        if duration > 0.1 {
            assert!((peak - 0.1 / std::f64::consts::PI).abs() < 1e-6);
        }
    }
}

const CUT: f64 = 0.00025;
const END: f64 = 0.010;
const K: f64 = 200_000.;
const STRIKER: usize = 20;
const HIT: usize = 10;
const CLEARANCE: f64 = 0.0008;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tool {
    Sphere,
    Bar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Record {
    peak: [f64; 2],
    impulse: [f64; 2],
    cut_force: [f64; 2],
    sink: f64,
}
impl Record {
    fn sample(&mut self, tip: usize, load: f64, dt: f64) {
        self.peak[tip] = self.peak[tip].max(load);
        self.impulse[tip] += load * dt;
    }

    fn error(self, other: Self) -> f64 {
        let delta = |a: f64, b: f64| (a - b).abs() / b.abs().max(1e-12);
        (0..2)
            .map(|i| {
                delta(self.peak[i], other.peak[i]).max(delta(self.impulse[i], other.impulse[i]))
            })
            .fold(0., f64::max)
    }
}

fn impact(tool: Tool) -> ([Deflection; 21], [Deflection; 21]) {
    let mut x = [Deflection::default(); 21];
    for row in &mut x[10..] {
        row.translation.x = 0.0005;
    }
    let mut v = [Deflection::default(); 21];
    if tool == Tool::Bar {
        // Small-angle rigid spin of the entire assembly and a striker
        // with its own rotation. No initial strain rate at a bonded seam.
        let omega = Vec3::Y * 0.035;
        for (slot, rate) in v.iter_mut().enumerate() {
            let row = slot / 2;
            let (x, z) = if slot == STRIKER {
                (-0.55, 5.02)
            } else {
                (0., row as f64 + if row >= 5 { 0.02 } else { 0. })
            };
            rate.translation = omega.cross(Vec3::new(x, 0., z));
            rate.rotation = omega;
        }
        v[STRIKER].rotation.z += 0.25;
    }
    v[STRIKER].translation.x += 2.;
    (x, v)
}

// Independent velocity-Verlet reference. Build the row forces directly
// from the cube dimensions. No runtime endpoint scatter, compliance,
// matrix product or iterative solve participates in the reference.
fn reference(h: f64, tool: Tool) -> Record {
    let (mut x, mut v) = impact(tool);
    let mut report = Record::default();
    let cut = (CUT / h).round() as usize;
    let end = (END / h).round() as usize;
    for tick in 0..=end {
        let mut forces = [Loads::default(); 21];
        let mut bond = |a: usize, b: usize, half: Vec3| {
            let shear =
                x[b].translation - x[a].translation - (x[b].rotation + x[a].rotation).cross(half);
            let angle = x[b].rotation - x[a].rotation;
            let mut f = shear * K;
            let mut t = angle * 2000.;
            if a < 10 && b >= 10 && tick >= cut {
                if tick > cut {
                    return;
                }
                report.sink += 0.5 * (f.dot(shear) + t.dot(angle));
                f = f * 0.5;
                t = t * 0.5;
            }
            forces[a].force = forces[a].force + f;
            forces[b].force = forces[b].force - f;
            forces[a].torque = forces[a].torque + t + half.cross(f);
            forces[b].torque = forces[b].torque - t + half.cross(f);
        };
        for i in 0..10 {
            bond(2 * i, 2 * i + 1, Vec3::Y * 0.5);
            if i != 9 {
                let arm = Vec3::Z * if i == 4 { 0.51 } else { 0.5 };
                bond(2 * i, 2 * i + 2, arm);
                bond(2 * i + 1, 2 * i + 3, arm);
            }
        }
        let dt = if tick == 0 || tick == end { h * 0.5 } else { h };
        let arms: &[f64] = if tool == Tool::Bar {
            &[-0.5, 0.5]
        } else {
            &[0.]
        };
        for (i, &y) in arms.iter().enumerate() {
            let extra_gap = if i == 0 { 0. } else { CLEARANCE };
            let tip = x[STRIKER].translation.x - y * x[STRIKER].rotation.z;
            let load = (tip - extra_gap - x[HIT + i].translation.x).max(0.) * K;
            forces[HIT + i].force.x += load;
            forces[STRIKER].force.x -= load;
            forces[STRIKER].torque.z += y * load;
            report.sample(i, load, dt);
            if tick == cut {
                report.cut_force[i] = load;
            }
        }
        for i in 0..21 {
            // Half the step on either side of the cut sees the
            // corresponding left/right limit of the coupler force.
            v[i].translation =
                v[i].translation + forces[i].force * (dt * if i == STRIKER { 1. } else { 0.5 });
            v[i].rotation =
                v[i].rotation + forces[i].torque * (dt * if i == STRIKER { 6. } else { 3. });
            if tick < end {
                x[i] = x[i] + v[i] * h;
            }
        }
    }
    report
}

// Solve on separate striker and ladder slot spaces. The trial shares
// only the load at each pad, even when both pads act on the same bar.
fn partitioned<const N: usize>(
    h: f64,
    step: &Step<'_>,
    x: &[Deflection],
    v: &[Deflection],
    a: &mut [Deflection],
) {
    use super::transient::bridge::{Pad, Port};
    let patch: &[Normal; N] = step.patch.try_into().unwrap();
    let striker = Step {
        masses: &step.masses[STRIKER..],
        springs: &[],
        history: &[],
        damping: step.damping,
        patch: &[],
    };
    let ladder = Step {
        masses: &step.masses[..STRIKER],
        patch: &[],
        ..*step
    };
    let left = patch.map(|c| Port {
        slot: 0,
        arm: c.ends.ra,
        axis: c.normal * -1.,
        couple: Vec3::ZERO,
    });
    let right = patch.map(|c| Port {
        slot: c.ends.b,
        arm: c.ends.rb,
        axis: c.normal,
        couple: Vec3::ZERO,
    });
    let mut loads = [Loads::default(); 21];
    let l = striker
        .mobility(h.into(), left, &x[STRIKER..], &v[STRIKER..], &loads)
        .unwrap();
    let r = ladder.mobility(h.into(), right, x, v, &loads).unwrap();
    let forces = l
        .couple(
            r,
            patch.map(|c| Pad {
                gap: c.gap + c.distance(x),
                drift: 0.,
                stiffness: K,
                damping_rate: 0.,
                rise: 0.,
            }),
        )
        .unwrap();
    for (c, pressure) in patch.iter().zip(forces) {
        c.ends.scatter(
            &mut loads,
            Loads {
                force: c.normal * pressure.force,
                ..Loads::default()
            },
            1.,
        );
    }
    assert!(striker.acceleration(
        h,
        &x[STRIKER..],
        &v[STRIKER..],
        &loads[STRIKER..],
        &mut a[STRIKER..],
        &mut []
    ));
    assert!(ladder.acceleration(h, x, v, &loads, &mut a[..STRIKER], &mut []));
}

fn coupled(tool: Tool, reverse: bool, split: bool) -> Record {
    let mut stack = ladder();
    let mut striker = stack.members[HIT];
    striker.center.x = -0.55;
    if tool == Tool::Bar {
        striker.center.y = 0.;
    }
    striker.dry = 1.;
    striker.id = STRIKER;
    let members = stack.members.iter().chain([&striker]);
    let masses: Vec<_> = members.clone().map(|m| Mass::new(m, 0.)).collect();
    let mut history = [Set::default(); 29];
    let point = |b, y, gap| Normal {
        ends: Ends {
            a: STRIKER,
            b,
            ra: Vec3::new(0.05 - gap, y, 0.),
            rb: Vec3::X * (-0.5),
        },
        normal: Vec3::X,
        gap,
        stiffness: K,
    };
    let mut points = [point(HIT, 0., 0.), point(HIT + 1, 0.5, CLEARANCE)];
    let patch = match tool {
        Tool::Sphere => &mut points[..1],
        Tool::Bar => {
            points[0].ends.ra.y = -0.5;
            &mut points[..]
        }
    };
    if reverse {
        patch.reverse();
    }
    let (mut x, mut v) = impact(tool);
    let mut a = [Deflection::default(); 21];
    let external = [Loads::default(); 21];
    // Total energy and both momenta about the common rest origin.
    let totals = |vel: &[Deflection; 21]| {
        let mut p = Vec3::ZERO;
        let mut spin = Vec3::ZERO;
        let mut energy = 0.;
        for (i, m) in members.clone().enumerate() {
            let dp = vel[i].translation * m.dry;
            p = p + dp;
            spin = spin + m.center.cross(dp) + m.own.apply(vel[i].rotation) * m.dry;
            energy += masses[i].energy(vel[i]);
        }
        (p, spin, energy)
    };
    let (p0, l0, e0) = totals(&v);
    let compression = |c: &Normal, x: &[Deflection]| {
        (-c.gap - c.normal.dot(c.ends.relative(x).translation)).max(0.)
    };
    let mut actual = Record::default();
    let h = CUT * 0.25;
    for t in 0..160 {
        if t == 4 {
            for link in &stack.springs {
                let strain = link.elastic(&x, &history);
                history[link.id].elastic = 0.5 * strain.work(link.k.load(strain));
            }
            let released = Release::partition(&stack, &history, |j| j.release.is_some());
            assert_eq!(released.components(), &[0xffc00]);
            actual.sink = released.energy;
            stack.springs.retain(|s| s.id != 10 && s.id != 11);
            for c in &*patch {
                actual.cut_force[c.ends.b - HIT] = K * compression(c, &x);
            }
        }
        let step = Step {
            masses: &masses,
            springs: &stack.springs,
            history: &history,
            damping: 0.,
            patch,
        };
        if split {
            match tool {
                Tool::Sphere => partitioned::<1>(h, &step, &x, &v, &mut a),
                Tool::Bar => partitioned::<2>(h, &step, &x, &v, &mut a),
            }
        } else {
            assert!(step.acceleration(h, &x, &v, &external, &mut a, &mut [0.; 4]));
        }
        for c in &*patch {
            let start = c.gap + c.distance(&x);
            let end = start + h * (c.distance(&v) + 0.5 * h * c.distance(&a));
            actual.sample(c.ends.b - HIT, c.mean(start, end).0, h);
        }
        step.commit(h, &mut x, &mut v, &a);
    }
    let (p, spin, mut energy) = totals(&v);
    energy += actual.sink;
    for c in &*patch {
        energy += 0.5 * K * compression(c, &x).powi(2);
        assert_eq!(
            compression(c, &x),
            0.,
            "contact still active after separation"
        );
    }
    for link in &stack.springs {
        let strain = link.elastic(&x, &history);
        energy += 0.5 * strain.work(link.k.load(strain));
    }
    if tool == Tool::Sphere {
        assert_eq!(p0, Vec3::X * 2.);
        assert_eq!(l0, striker.center.cross(p0));
        assert_eq!(e0, 2.);
    }
    assert!((p - p0).len() < 1e-6 && (spin - l0).len() < 1e-6);
    assert!(
        (energy - e0 - 0.05).abs() < 1e-8 * (e0 + 0.05),
        "{tool:?} final {energy} J"
    );
    actual
}

#[test]
fn t04_coupled_impact_before_and_after_the_loaded_cut() {
    for tool in [Tool::Sphere, Tool::Bar] {
        let actual = coupled(tool, false, true);
        let full = coupled(tool, false, false);
        eprintln!("T04 {tool:?} partition error {:.4e}", actual.error(full));
        assert!(actual.error(full) < 1e-8);
        assert!((actual.sink - full.sink).abs() < 1e-10);
        let mut old = reference(10e-6, tool);
        let mut expected = reference(5e-6, tool);
        if old.error(expected) >= 0.001 {
            old = expected;
            expected = reference(2.5e-6, tool);
        }
        eprintln!("T04 {tool:?} {actual:?}, reference {expected:?}");
        assert!(old.error(expected) < 0.001);
        assert!(actual.error(expected) < 0.02);
        assert!(
            actual.cut_force[0] > 0. && (actual.cut_force[0] - expected.cut_force[0]).abs() < 0.2
        );
        assert!((actual.sink - expected.sink).abs() < 1e-4);
        if tool == Tool::Bar {
            // The second pad starts clear and closes after the cut.
            assert_eq!(actual.cut_force[1], 0.);
            assert!(actual.impulse[1] > 0.);
            assert_eq!(actual, coupled(tool, false, true));
            assert!(actual.error(coupled(tool, true, true)) < 1e-10);
        }
    }
}
