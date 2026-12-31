//! Fit the authored stride to the current support. Everything is measured
//! from the suit's anchor, so the result is independent of draw history.
use super::*;

#[derive(Clone, Copy)]
struct Plant {
    sole: Vec3,
    normal: Vec3,
    weight: f64,
}

fn blend(a: Vec3, b: Vec3, t: f64) -> Vec3 {
    a + (b - a) * t
}

// Pitch and roll together, without twisting the foot around its normal.
fn tilt(j: Joint, normal: Vec3) -> Joint {
    let axis = Vec3::Y.cross(normal);
    let sin = axis.len();
    if sin < 1e-8 {
        j
    } else {
        j.turn(axis * sin.recip(), sin.atan2(normal.y))
    }
}

fn foothold(surface: &Surface<'_>, point: Vec3, pair: Pair) -> Plant {
    // On a narrow tube the outer hands can miss completely. Seek inward
    // by at most one palm length, keeping the three pairs in separate lanes.
    let inward = point * (-0.16 / point.len().max(0.4));
    let at = |p: Vec3| {
        let (height, normal) = surface(p.x, p.z)?;
        Some(Plant {
            sole: P(p.x, height, p.z),
            normal,
            weight: 1.,
        })
    };
    // Across a rim, shorten the reach before the wrist is forced onto a
    // near-vertical face. Bracket the last part of the pad still on the lip.
    let folded = Plant {
        sole: point + inward * 0.82 + Vec3::Y * 0.058,
        normal: Vec3::Y,
        weight: 0.,
    };
    let (mut plant, edge) = if let Some(hit) = at(point) {
        (hit, 0.)
    } else {
        let Some(mut hit) = at(point + inward) else {
            return folded;
        };
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..4 {
            let mid = 0.5 * (lo + hi);
            if let Some(near) = at(point + inward * mid) {
                hit = near;
                hi = mid;
            } else {
                lo = mid;
            }
        }
        (hit, hi)
    };
    // Use the same retreat on both sides of the probe depth limit.
    // Otherwise the first missed cast can release a boot in a single tick.
    let steep = ((0.7 - plant.normal.y) / 0.45).clamp(0., 1.);
    let deep = ((-0.14 - plant.sole.y) / 0.16).clamp(0., 1.);
    let pull = edge + (1. - edge) * 0.55 * steep.max(deep);
    if pull > edge
        && let Some(inner) = at(point + inward * pull)
    {
        plant = inner;
    }
    plant.weight = ((1. - edge) / 0.4_f64).clamp(0., 1.);
    // Limit wrist roll at near-vertical edges. Check both the long digit
    // and opposing pad for a higher panel across a join. A curved hull is
    // normally below the tangent plane and needs no extra clearance.
    let n = plant.normal;
    let n = P(n.x, n.y.max(0.56), n.z).normalized();
    let side = point.x.signum();
    let pad = tilt(
        Joint::new("", None, plant.sole).turn(Vec3::Y, side * PAD_YAW),
        n,
    );
    let mut raise = 0_f64;
    for tip in [P(0., 0., 0.157), P(-side * 0.12, 0., 0.015)] {
        let p = pad.at(tip * pair.scale());
        if let Some((y, _)) = surface(p.x, p.z) {
            raise = raise.max(y - p.y);
        }
    }
    plant.sole.y += raise;
    // Release gradually as the last bit of lip turns away or drops beyond
    // comfortable extension, before the vertical probe loses it completely.
    let depth = ((plant.sole.y + 0.38) / 0.14).clamp(0., 1.);
    let slope = ((plant.normal.y - 0.1) / 0.28).clamp(0., 1.);
    plant.weight *= depth.min(slope);
    plant.normal = blend(folded.normal, n, plant.weight).normalized();
    plant.sole = blend(folded.sole, plant.sole, plant.weight);
    plant
}

fn adjust(limb: &mut Limb, step: Step, surface: &Surface<'_>) -> Plant {
    let (advance, lift) = step.swing();
    let origin = limb.goal.origin;
    let point = P(origin.x, 0., origin.z);
    let mut plant = foothold(surface, point, limb.pair);
    if lift > 0. {
        // The departure and landing marks stay fixed in the moving frame
        // of the support throughout a straight stride. Blend between their
        // heights and normals, clearing intermediate obstacles as well.
        let from = point
            - P(
                point.x.signum() * lift * limb.pair.splay(),
                0.,
                advance * step.distance,
            );
        let to = from + Vec3::Z * step.distance;
        let a = foothold(surface, from, limb.pair);
        let b = foothold(surface, to, limb.pair);
        let offset = blend(a.sole - from, b.sole - to, advance);
        // Keep the extra lift below the high side of a drop. An empty
        // intermediate probe must not pull the foot up through the hip.
        let arc = (offset.y + lift * 0.4 * (a.sole.y - b.sole.y).abs()).min(a.sole.y.max(b.sole.y));
        let clearance = arc + (plant.sole.y - arc).max(0.) * plant.weight;
        plant.sole = P(
            point.x + offset.x,
            clearance - 0.058 * lift * (1. - plant.weight),
            point.z + offset.z,
        );
        plant.normal = blend(a.normal, b.normal, advance).normalized();
        plant.weight *= 1. - lift;
    }
    // Ignore sub-micron noise from orbital frame transforms on a level deck.
    if (plant.sole - point).len() < 1e-6 && (plant.normal - Vec3::Y).len() < 1e-6 {
        plant.sole = point;
        plant.normal = Vec3::Y;
    } else {
        limb.goal = tilt(limb.goal, plant.normal);
        let height = limb.pair.height();
        limb.goal.origin = plant.sole + plant.normal * height + Vec3::Y * (origin.y - height);
    }
    plant
}

// During a grip the anchor can switch faces while both boots remain on a
// single panel. Look for an inset in front of the lip. A convex ridge also
// drops away on both sides, but its two normals turn the other way.
fn lip_weight(surface: &Surface<'_>) -> f64 {
    match (surface(0., -0.035), surface(0., 0.035)) {
        (Some((a, back)), Some((b, front))) => {
            ((-a - b) / 0.020).clamp(0., 1.) * ((back.z - front.z) / 0.1).clamp(0., 1.)
        }
        _ => 0.,
    }
}

fn seat_boot(limb: &mut Limb, weight: f64, surface: &Surface<'_>) {
    let sole = limb.goal.origin - limb.goal.y * Hind.height();
    let Some((y, normal)) = surface(sole.x, sole.z) else {
        return;
    };
    // Anchor::advance in astronaut/grip.rs rolls the pilot about a point
    // 34 cm off the hull. Measure the stride from there along the panel
    // under this boot. Carry the swing on the same tangent to keep its lift.
    let contact = P(sole.x, y, sole.z);
    let tangent = P(0., -normal.z, normal.y).normalized();
    let distance = tangent.dot(contact - Vec3::Y * 0.34);
    let advance = (sole.z - distance).clamp(0., 0.12) * weight;
    let delta = tangent * advance;
    let [a, b] = Hind.lengths();
    let span = (limb.goal.origin + delta - limb.root.origin).len();
    if advance < 1e-6 || !((a - b).abs() + 1e-5..a + b - 1e-5).contains(&span) {
        return;
    }
    // Do not carry a mark across a gap, a new face or an obstruction.
    for p in [contact + delta * 0.5, contact + delta] {
        let Some((h, n)) = surface(p.x, p.z) else {
            return;
        };
        if (p.y - h).abs() > 1e-6 || n.dot(normal) < 0.999999 {
            return;
        }
    }
    let pad = Joint {
        origin: sole + delta,
        ..limb.goal
    };
    for p in [
        pad.at(P(0., 0., 0.157)),
        pad.at(P(-sole.x.signum() * 0.12, 0., 0.015)),
    ] {
        if surface(p.x, p.z).is_some_and(|(h, _)| h > p.y + 1e-6) {
            return;
        }
    }
    limb.goal.origin = limb.goal.origin + delta;
}

pub(super) fn place(gait: Gait, body: &mut [Joint], limbs: &mut [Limb], surface: &Surface<'_>) {
    let mut up = Vec3::Y;
    let mut level = 0.;
    let mut weight = 1.;
    let mut loaded = [0.; 6];
    let mut authored = [Vec3::ZERO; 6];
    let mut flat = true;
    for (i, limb) in limbs.iter_mut().enumerate() {
        if let Some(step) = limb.step {
            let old = limb.goal.origin;
            authored[i] = old - limb.root.origin;
            let plant = adjust(limb, step, surface);
            flat &= old == limb.goal.origin;
            loaded[i] = plant.weight;
            up = up + plant.normal * plant.weight;
            level += plant.sole.y * plant.weight;
            weight += plant.weight;
        }
    }

    if flat {
        return;
    }

    // Keep some weight at the central anchor to limit trunk roll and
    // leave the authored movement of the head and shoulders intact.
    let normal = (up.normalized() + Vec3::Y * 1.5).normalized();
    let hip = body[PELVIS].origin;
    let mut shift = (level / weight).clamp(-0.055, 0.11);
    let frame = tilt(Joint::new("", None, Vec3::ZERO), normal);
    let lean = |p: Vec3| hip + frame.at(p - hip);
    for (limb, load) in limbs.iter().zip(loaded) {
        if load > 0. {
            let delta = lean(limb.root.origin) - limb.goal.origin;
            let [a, b] = limb.pair.lengths();
            let reach = (a + b - 1e-5).powi(2) - delta.x * delta.x - delta.z * delta.z;
            let limit = reach.max(0.).sqrt() - delta.y;
            shift -= (shift - limit).max(0.) * load;
        }
    }
    // Keep the abdomen off the central ridge and space for the hind
    // ankle to fold below its hip, even if both outer palms are far down.
    shift = shift.max(-0.065).max(0.155 - hip.y);
    let carry = |j: &mut Joint| {
        j.origin = lean(j.origin) + Vec3::Y * shift;
        *j = tilt(*j, normal);
    };
    for joint in body {
        carry(joint);
    }
    let lip = if gait == Climb {
        lip_weight(surface)
    } else {
        0.
    };
    for (limb, reference) in limbs.iter_mut().zip(authored) {
        carry(&mut limb.root);
        let Some(step) = limb.step else {
            carry(&mut limb.goal);
            continue;
        };
        // A heel climbing back from empty space can approach its own hip.
        // Trim excess swing there so the knee keeps bending outwards.
        if limb.pair == Hind {
            let (_, lift) = step.swing();
            let excess = limb.goal.origin.y - limb.root.origin.y + 0.055_f64.min(-reference.y);
            limb.goal.origin.y -= excess.max(0.).min(lift * step.clearance * 0.8);
            if lip > 0. {
                seat_boot(limb, lip, surface);
            }
        }
        // Transport the authored flexion plane with the corrected span.
        // A fixed pole can pass through the wrist during a high swing and
        // flip the elbow to the opposite side in a single frame.
        let span = limb.goal.origin - limb.root.origin;
        let axis = reference.cross(span);
        let sin = axis.len();
        if sin > 1e-10 {
            limb.pole = limb
                .pole
                .rotated(axis.normalized(), sin.atan2(reference.dot(span)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grounded(gait: Gait, phase: f64, surface: &Surface<'_>) -> Pose {
        sample(gait, phase, true, Support::Plane, Some(surface))
    }

    fn sole(pose: &Pose, n: usize) -> Vec3 {
        let end = pose.joints[LIMBS + 3 * n + 2];
        end.origin - end.y * PAIRS[n % 3].height()
    }

    fn check_lengths(pose: &Pose) {
        for n in 0..6 {
            let i = LIMBS + 3 * n;
            for (j, length) in PAIRS[n % 3].lengths().into_iter().enumerate() {
                let span = pose.joints[i + j + 1].origin - pose.joints[i + j].origin;
                assert!((span.len() - length).abs() < 1e-9);
            }
        }
        for j in &pose.joints {
            assert!((j.x.cross(j.y) - j.z).len() < 1e-8 && (j.z.len() - 1.).abs() < 1e-8);
        }
    }

    #[test]
    fn level_ground_reproduces_every_joint_and_other_supports_skip_the_probe() {
        for (gait, _, _) in CLIPS {
            for tick in 0..240 {
                let t = tick as f64 / 240.;
                let reference = pose(gait, t);
                let current = grounded(gait, t, &|_, _| Some((0., Vec3::Y)));
                for (a, b) in current.joints.iter().zip(reference.joints) {
                    assert!(
                        (a.origin - b.origin).len() < 1e-9,
                        "{gait:?} {} {tick}: {:?}",
                        a.name,
                        a.origin - b.origin
                    );
                    assert!((a.x - b.x).len() < 1e-9 && (a.y - b.y).len() < 1e-9);
                }
            }
        }
        for support in [
            Support::Rail,
            Support::Harness(Canopy::default()),
            Support::Free(0.7),
        ] {
            sample(Idle, 0., true, support, Some(&|_, _| panic!("unsupported")));
        }
    }

    #[test]
    fn all_six_pads_hold_a_curved_hull_during_stance_and_lift_in_turn() {
        let tube = |x: f64, _: f64| {
            let r = 0.78;
            let y = (r * r - x * x).sqrt();
            Some((y - r, P(x, y, 0.).normalized()))
        };
        let mut previous = [None::<Vec3>; 6];
        let mut lifted = [false; 6];
        let mut gap = 0_f64;
        let mut drift = 0_f64;
        for frame in 0..=240 {
            let t = frame as f64 / 240.;
            let pose = grounded(Climb, t, &tube);
            check_lengths(&pose);
            for n in 0..6 {
                let s = step(Climb, PAIRS[n % 3], n >= 3, t).unwrap();
                let p = sole(&pose, n);
                let (height, normal) = tube(p.x, p.z).unwrap();
                if s.phase < s.stance {
                    let pad = pose.joints[LIMBS + 3 * n + 2];
                    assert!(pad.y.dot(normal) > 0.99999);
                    gap = gap.max((p.y - height).abs());
                    let world = p + Vec3::Z * (t * s.distance);
                    if let Some(prev) = previous[n] {
                        drift = drift.max((world - prev).len());
                    }
                    previous[n] = Some(world);
                } else {
                    previous[n] = None;
                    lifted[n] |= p.y - height > 0.05;
                }
            }
        }
        assert!(lifted.into_iter().all(|v| v));
        assert!(gap < 1e-7 && drift < 1e-7, "gap={gap} drift={drift}");
    }

    #[test]
    fn undulating_ground_supports_the_loaded_pairs_in_each_running_gait() {
        let terrain = |x: f64, z: f64| {
            let (s, c) = (8. * x + 6. * z).sin_cos();
            Some((0.013 * s, P(-0.104 * c, 1., -0.078 * c).normalized()))
        };
        for gait in [Idle, Walk, Trot, Gallop] {
            let mut lo = 0_f64;
            let mut hi = 0_f64;
            for tick in 0..120 {
                let t = tick as f64 / 120.;
                let pose = grounded(gait, t, &terrain);
                check_lengths(&pose);
                for n in 0..6 {
                    let Some(s) = step(gait, PAIRS[n % 3], n >= 3, t) else {
                        continue;
                    };
                    let p = sole(&pose, n);
                    let (h, normal) = terrain(p.x, p.z).unwrap();
                    lo = lo.min(p.y - h);
                    if s.phase < s.stance {
                        hi = hi.max(p.y - h);
                        assert!(pose.joints[LIMBS + 3 * n + 2].y.dot(normal) > 0.99999);
                    }
                }
            }
            eprintln!("{gait:?} worst clearance {lo} m, highest loaded sole {hi} m");
            assert!(lo > -0.001 && hi < 0.012);
        }
    }

    #[test]
    fn a_missing_panel_leaves_the_outer_hand_free_and_the_torso_balanced() {
        let seam = |x: f64, z: f64| {
            if x > 0.22 {
                None
            } else {
                Some((if z > 0. { 0.035 } else { 0. }, Vec3::Y))
            }
        };
        let flat = pose(Climb, 0.);
        let current = grounded(Climb, 0., &seam);
        check_lengths(&current);
        assert!(sole(&current, 4).y > 0.05);
        assert!(sole(&current, 4).x < sole(&flat, 4).x);
        assert!((sole(&current, 2).y - 0.035).abs() < 1e-7);
        assert!(current.joints[PELVIS].origin.y > flat.joints[PELVIS].origin.y);
    }

    #[test]
    fn rear_boot_releases_over_a_gap_while_the_forward_hand_takes_the_next_face() {
        let tilted = P(0., 1., -0.18).normalized();
        let seam = |_: f64, z: f64| {
            if z < -0.235 {
                None
            } else if z < 0.05 {
                Some((0., Vec3::Y))
            } else {
                Some(((z - 0.05) * 0.18, tilted))
            }
        };
        let mut last = None::<Vec3>;
        let mut jump = 0_f64;
        for tick in 0..=180 {
            let phase = tick as f64 / 240.;
            let actual = grounded(Climb, phase, &seam);
            check_lengths(&actual);
            let boot = sole(&actual, 0);
            if let Some(prev) = last {
                jump = jump.max((boot - prev).len());
            }
            last = Some(boot);
            if tick == 0 {
                assert!(boot.y.abs() < 1e-6);
            }
            if tick == 180 {
                assert!(boot.y > 0.045);
            }
            let hand = actual.joints[LIMBS + 8];
            let (_, lift) = step(Climb, Reach, false, phase).unwrap().swing();
            if lift == 0. {
                assert!(hand.y.dot(tilted) > 0.99999);
            } else if lift > 0.9 {
                assert!((sole(&actual, 2) - Vec3::Z * 0.05).dot(tilted) > 0.05);
            }
        }
        assert!(jump < 0.03, "rear boot moved {jump} m between samples");
    }

    #[test]
    fn a_recess_cannot_pull_a_boot_across_a_gap_or_into_a_raised_toe_stop() {
        let normal = P(0., 1., -0.25).normalized();
        let face = |_: f64, z: f64| Some((z * 0.25, normal));
        let start = P(0.17, -0.075, -0.30);
        let boot = Limb {
            root: Joint::new("", None, P(0.09, 0.16, -0.2)),
            goal: tilt(Joint::new("", None, start + normal * Hind.height()), normal),
            pole: Vec3::X,
            pair: Hind,
            mid: "",
            step: None,
        };
        let seat = |surface: &Surface<'_>| {
            let mut limb = boot;
            seat_boot(&mut limb, 1., surface);
            limb.goal.origin - boot.goal.origin
        };
        let moved = seat(&face);
        assert!(moved.z > 0.08 && moved.dot(normal).abs() < 1e-9);
        assert_eq!(
            seat(&|x, z| if (-0.27..-0.23).contains(&z) {
                None
            } else {
                face(x, z)
            }),
            Vec3::ZERO
        );
        assert_eq!(
            seat(&|x, z| if z > -0.10 {
                Some((0.04, Vec3::Y))
            } else {
                face(x, z)
            }),
            Vec3::ZERO
        );
    }

    #[test]
    fn live_capsule_contacts_follow_the_taper_across_the_rim_without_camera_history() {
        use astral_explorers::{craft::Craft, flight::Body, pilot::Command, recording::Start};
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        for dir in [Vec3::Z, Vec3::X, Vec3::Z * -1.] {
            let mut run = Start::Orbit(Body::Earth).run(&craft).unwrap();
            run.command(Command::Eva);
            run.command(Command::Grip);
            run.command(Command::SuitSticks(dir));
            let mut count = [0; 6];
            let mut max = [0_f64; 6];
            let mut hits = [0; 6];
            let mut missing = [0; 6];
            let mut before = [0_f64; 6];
            let mut after = [0_f64; 6];
            let mut last: Option<Pose> = None;
            let mut largest = (0_f64, 0, "");
            let mut swing = 0_f64;
            let mut rear_step = 0_f64;
            let mut base_step = 0_f64;
            let mut planted = [None::<Vec3>; 6];
            for tick in 1..=215 {
                run.tick();
                let f = &run.sim;
                let surface = f.eva_support().unwrap();
                let phase = f.eva().unwrap().stride / TAU;
                let probe = |x, z| surface.sample(x, z);
                let flat = pose(Climb, phase);
                let actual = grounded(Climb, phase, &probe);
                check_lengths(&actual);
                if let Some(prev) = last {
                    for (a, b) in actual.joints.iter().zip(&prev.joints).take(DIGITS) {
                        let delta = (a.origin - b.origin).len();
                        if delta > largest.0 {
                            largest = (delta, tick, a.name);
                        }
                    }
                }
                for n in 0..6 {
                    let s = step(Climb, PAIRS[n % 3], n >= 3, phase).unwrap();
                    let p = sole(&actual, n);
                    let q = sole(&flat, n);
                    if n % 3 == 0 {
                        // Measure release in the hull frame. On a seam the
                        // pilot frame itself can rotate sharply in one tick.
                        let eva = f.eva().unwrap();
                        let suit = f.suit().unwrap();
                        let world = (eva.feet - f.pos)
                            + suit.right() * p.x
                            + suit.direction() * p.y
                            + eva.facing * p.z;
                        let hull = P(
                            world.dot(f.right()),
                            world.dot(f.direction()),
                            world.dot(f.right().cross(f.direction())),
                        );
                        let stance = (s.phase < s.stance).then_some(hull);
                        if let (Some(prev), Some(p)) = (planted[n], stance) {
                            rear_step = rear_step.max((p - prev).len());
                            if dir.z < 0. && tick <= 20 {
                                base_step = base_step.max((p - prev).len());
                            }
                        }
                        planted[n] = stance;
                        if dir.z < 0. && (11..=18).contains(&tick) {
                            let (y, normal) = probe(p.x, p.z).unwrap();
                            assert!(p.y >= y - 1e-6);
                            if stance.is_some() {
                                assert!((p.y - y).abs() < 1e-6);
                                assert!(actual.joints[LIMBS + 3 * n + 2].y.dot(normal) > 0.99999);
                            }
                        }
                    }
                    if let Some((h, _)) = probe(p.x, p.z) {
                        let gap = (h - p.y).abs();
                        if s.phase >= s.stance {
                            swing = swing.max(h - p.y);
                            continue;
                        }
                        let Some((flat_h, _)) = probe(q.x, q.z) else {
                            continue;
                        };
                        count[n] += 1;
                        max[n] = max[n].max(gap);
                        before[n] += (flat_h - q.y).abs();
                        after[n] += gap;
                        hits[n] += usize::from(gap < 0.003);
                    } else {
                        missing[n] += 1;
                    }
                }
                last = Some(actual);
            }
            // Only compare stance marks where both probes reached the hull.
            // The capsule tip is narrower than the stretched six-limb pose.
            let pairs = count.iter().sum::<usize>();
            let near = hits.iter().sum::<usize>();
            let baseline = before.iter().sum::<f64>() / pairs as f64;
            let adjusted = after.iter().sum::<f64>() / pairs as f64;
            eprintln!(
                "{dir:?} within 3mm {near}/{pairs}, mean gap {baseline:.6} m to {adjusted:.6} m, max gaps {max:.4?} m, off hull {missing:?}, max joint step {largest:?}, rear step {rear_step:.5} m, swing penetration {swing:.5} m"
            );
            assert!(count.iter().all(|&n| n >= 30));
            assert!(near * 100 >= pairs * 85);
            assert!(adjusted < baseline * 0.1 && adjusted < 0.005);
            assert!(swing < 0.005);
            // A frame switch at the base and the narrow cap are the
            // hardest releases. Do not allow a knee flip or a snapping boot.
            if dir.z < 0. {
                assert!(
                    base_step < 0.06 && rear_step < 0.10,
                    "{base_step} m, {rear_step} m"
                );
            }
            assert!(rear_step < 0.15 && largest.0 < 0.21);
        }
    }
}
