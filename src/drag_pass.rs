//! A T-22 leads a wider reference tank at 5 km altitude. The pursuer
//! closes the initial gap, then slows more quickly under axial drag.
use super::*;

// Use the dimensions as baked (f32), then compare the two disks in f64.
// Treat the wide cap as an infinite plane only while the entire narrow
// cap projects inside it. No contact queries or motion bounds enter here.
const NARROW: f64 = 0.85_f32 as f64;
const WIDE: f64 = 1.725_f32 as f64;

fn gap(f: &Flight) -> f64 {
    let nose = f.collider(0).basis.nose;
    let normal = f.collider(1).basis.nose * -1.;
    let d = f.pos - f.debris[0].pos;
    let sin = normal.cross(nose).len();
    let cos = normal.dot(nose);
    assert!(cos > 0.999 && d.cross(normal).len() + NARROW * sin + 0.625 < f64::from(1.325_f32));
    d.dot(normal) - WIDE - (NARROW * cos + 0.625 * sin)
}

// Pilot speed in air (m/s), closing speed (m/s), initial gap for a
// near tangent (µm, rounded from small steps without contact). Pass
// near one quarter, one half and three quarters of a 60 Hz tick.
const PASSES: &[(f64, f64, i32)] = &[
    (100., 0.016, 32),
    (100., 0.032, 129),
    (100., 0.048, 290),
    (300., 0.19, 392),
    (300., 0.38, 1564),
    (300., 0.57, 3514),
    (500., 0.5, 1016),
    (500., 1., 4060),
    (500., 1.5, 9125),
    (1000., 1.8, 3672),
    (1000., 3.6, 14648),
    (1000., 5.4, 32870),
    (1800., 5.45, 11051),
    (1800., 10.9, 43990),
    (1800., 16.35, 98501),
];

fn pass((speed, closing, clearance): (f64, f64, i32), depth: i32) -> Flight {
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Ba").unwrap()).unwrap();
    f.rendezvous_test(
        &Craft::decode("KSP7 0 ~FF03a").unwrap(),
        Approach::Formation,
    )
    .unwrap();
    f.set_sas(false);
    f.displace(Vec3::Y * (EARTH_RADIUS + 5000.) - f.pos);
    let initial = f64::from(clearance - depth) * 1e-6;
    let p = f.pos - Vec3::X * (NARROW + WIDE + initial);
    let shift = p - f.debris[0].pos;
    f.debris[0].displace(shift);
    f.vel = Body::Earth.surface_velocity(f.pos) + Vec3::X * speed;
    f.debris[0].vel = f.vel + Vec3::X * closing;
    assert!(gap(&f) > 0. && (gap(&f) - initial).abs() < 1e-9);
    f
}

fn reference(start: &Flight, count: u32) -> (f64, Option<f64>, f64) {
    let mut f = start.clone();
    let mut previous = gap(&f);
    let mut older = previous;
    let mut low = previous;
    let mut first = None;
    for i in 1..=count {
        let before = f.time;
        let t = start.time + CONTROL_DT * f64::from(i) / f64::from(count);
        assert_eq!(f.unopposed(t, None), None);
        let next = gap(&f);
        if next <= 0. && previous > 0. && first.is_none() {
            first = Some(before + (t - before) * previous / (previous - next));
        }
        // The nearest sample can sit on either side of the true low
        // point. Fit the local minimum from three equally spaced gaps.
        if i > 1 && older > previous && next >= previous {
            let curvature = older + next - 2. * previous;
            low = low.min(previous - (next - older).powi(2) / (8. * curvature));
        }
        low = low.min(next);
        older = previous;
        previous = next;
    }
    assert!(previous > 0.);
    (low, first, f.debris[0].vel.x)
}

fn companion(start: &Flight) -> (Option<f64>, f64) {
    let mut guest = start.clone_vehicle();
    guest.target = None;
    let mut pilot = Flight::formation(&Craft::decode("KSP7 0 Ba").unwrap(), Site::Orbit).unwrap();
    pilot.set_sas(false);
    pilot.step_to(start.time);
    pilot.displace(Vec3::Z * 1000.);
    pilot.companions.push(guest.into());
    pilot.debris = start.debris.clone();
    let end = start.time + CONTROL_DT;
    pilot.step_to(end);
    assert!(pilot.ships().all(|ship| ship.time == end));
    assert!(pilot.debris.iter().all(|piece| piece.time == end));
    assert!(!pilot.encounters.limited);
    (pilot.contacts.first_push, pilot.debris[0].vel.x)
}

#[test]
fn t02_drag_turns_a_closing_pair_apart_within_a_tick() {
    check_passes(PASSES.iter().copied(), pass, 2048, 0.002, 25e-6);
}

#[test]
fn t02_drag_reversal_needs_relative_braking() {
    for (closing, cross, split) in [
        (10.9, 0., true),
        (10.9, 30., true),
        (0., 30., false),
        (-10.9, 30., false),
        (50., 30., false),
    ] {
        let mut start = pass(PASSES[13], 4);
        start.debris[0].vel = start.vel + Vec3::new(closing, 0., cross);
        let mut free = start.clone();
        assert_eq!(free.unopposed(CONTROL_DT, None), None);
        for [i, j] in [[0, 1], [1, 0]] {
            let from = start.collider(i);
            let to = start.collider(j);
            let d = to.pos - from.pos;
            let dv = to.vel - from.vel;
            let finish = free.collider(j).vel - free.collider(i).vel;
            assert_eq!(split, d.dot(dv) < 0. && d.dot(finish) > 0.);
            if cross > 0. {
                assert!(finish.dot(dv) > 0.);
            }
            let mut w = Workspace::default();
            w.pairs.push([i, j]);
            let result = w.first(&start, &free, CONTROL_DT, false);
            assert_eq!(result.is_err(), split, "{closing} {cross} {result:?}");
            if let Err(span) = result {
                assert!((SHORT_IMPACT..CONTROL_DT).contains(&span));
            }
        }
    }
}

#[test]
fn t02_drag_sliding_across_the_cap() {
    let cases = (0..PASSES.len()).flat_map(|i| [-1., 1.].map(|sign| (i, sign)));
    check_passes(
        cases,
        |(i, sign), depth| slide(i, sign, depth),
        2048,
        0.002,
        75e-6,
    );
}

#[test]
fn t02_drag_sliding_with_different_stack_axes() {
    let cases = (1..PASSES.len())
        .step_by(3)
        .flat_map(|i| [-0.035, -0.012, 0.012, 0.035].map(|angle| (i, angle)));
    // Recompute the grazing clearance for each tilt. Use 10 cm
    // of initial clearance while finding the free minimum.
    let tilted = |(i, angle), depth| {
        let mut start = slide(i, 1., 0);
        start.attitude.basis = start.attitude.basis.turn(Vec3::Y * angle);
        let initial = gap(&start);
        start.debris[0].displace(Vec3::X * (initial - 0.1));
        let (offset, _, _) = reference(&start, 1024);
        start.debris[0].displace(Vec3::X * (offset + f64::from(depth) * 1e-6));
        start
    };
    // A tilted face can touch only at its rim, with a weaker axial response.
    check_passes(cases, tilted, 2048, 0.001, 50e-6);
}

#[test]
fn t02_drag_slide_needs_a_gap_that_can_close() {
    // Reversing the same component next to the other tank's side,
    // or too far from its cap, must leave the trial intact.
    for (along, across, refine) in [
        (NARROW + WIDE + 0.05, 0., true),
        (NARROW + WIDE + 0.25, 0., false),
        (NARROW + WIDE - 0.25, 2., false),
    ] {
        let mut start = slide(13, 1., 4);
        let target = start.pos + Vec3::new(-along, 0., across);
        let shift = target - start.debris[0].pos;
        start.debris[0].displace(shift);
        let mut free = start.clone();
        assert_eq!(free.unopposed(CONTROL_DT, None), None);
        for ids in [[0, 1], [1, 0]] {
            let mut w = Workspace::default();
            w.pairs.push(ids);
            let result = w.first(&start, &free, CONTROL_DT, false);
            assert_eq!(result.is_err(), refine, "{along} {across} {result:?}");
        }
    }
}

#[test]
fn t02_drag_both_centres_can_separate_before_the_caps_touch() {
    let mut start = slide(13, 1., 4);
    let time = CONTROL_DT * 0.45;
    assert_eq!(start.unopposed(time, None), None);
    let d = start.debris[0].pos - start.pos;
    let dv = start.debris[0].vel - start.vel;
    assert!(d.dot(dv) > 0. && d.x * dv.x < 0. && gap(&start) > 0.);
    start.step_to(CONTROL_DT);
    let hit = start.contacts.first_push.unwrap();
    assert!(hit > time && hit < CONTROL_DT && !start.encounters.limited);
}

const FAST: [(f64, f64, i32); 4] = [
    (3000., 20., 53265),
    (4000., 18., 24353),
    (4000., 34., 86336),
    (4000., 88., 566138),
];

#[test]
fn t02_drag_refine_again_after_an_unrelated_impact() {
    // First a direct hit, then a sliding pair 1 km away. Recheck the
    // second pair even if the first impact ends a restricted trial.
    for depth in [4, -4] {
        let early = pass(FAST[0], 4);
        let (_, arrival, _) = reference(&early, 4096);
        let mut late = slide(14, -1., 0);
        let offset = Vec3::Z * 1000.;
        late.displace(offset);
        late.debris[0].displace(offset);
        let (low, _, _) = reference(&late, 1024);
        late.debris[0].displace(Vec3::X * (low + f64::from(depth) * 1e-6));
        let (gap, next, free) = reference(&late, 4096);
        assert!((gap + f64::from(depth) * 1e-6).abs() < 1e-8);
        assert_eq!(next.is_some(), depth > 0);
        let first = arrival.unwrap();
        assert!(first < CONTROL_DT * 0.5 && next.is_none_or(|t| t > CONTROL_DT * 0.6));
        let mut single = late.clone();
        single.step_to(CONTROL_DT);
        assert_eq!(single.contacts.first_push.is_some(), depth > 0);
        for reverse in [false, true] {
            let (mut f, mut guest) = if reverse {
                (late.clone(), early.clone())
            } else {
                (early.clone(), late.clone())
            };
            f.debris.append(&mut guest.debris);
            guest.target = None;
            f.companions.push(guest.into());
            f.step_to(CONTROL_DT);
            assert!(!f.encounters.limited);
            assert!(f.ships().all(|s| s.time == CONTROL_DT));
            assert!(f.debris.iter().all(|d| d.time == CONTROL_DT));
            let hit = f.contacts.first_push.unwrap();
            let v = f.debris[usize::from(!reverse)].vel.x;
            let delta = v - single.debris[0].vel.x;
            eprintln!(
                "late {depth} {reverse} trials={} err={} ns kick={} diff={delta}",
                f.encounters.trials,
                (hit - first) * 1e9,
                free - v
            );
            assert!((hit - first).abs() < 1e-6);
            assert!(delta.abs() < 2e-6);
            if depth > 0 {
                assert!(free - v > 0.002);
            } else {
                assert!((free - v).abs() < 1e-6);
            }
        }
    }
}

#[test]
fn t02_drag_resume_after_impact() {
    for (case, limit) in [(PASSES[10], 3), (PASSES[13], 4), (FAST[0], 4)] {
        let mut f = pass(case, 4);
        f.step_to(CONTROL_DT);
        assert_eq!(f.time, CONTROL_DT);
        assert!(f.contacts.first_push.is_some() && !f.encounters.limited);
        assert!(f.encounters.trials <= limit, "{case:?} {:?}", f.encounters);
    }
    // In a sliding hit, the residual closing speed still needs the
    // shorter span. Retrying the full remainder wastes another trial.
    for (i, limit) in [(10, 4), (13, 5)] {
        let mut f = slide(i, 1., 4);
        f.step_to(CONTROL_DT);
        assert_eq!(f.time, CONTROL_DT);
        assert!(f.contacts.first_push.is_some() && !f.encounters.limited);
        assert!(f.encounters.trials <= limit, "slide {i} {:?}", f.encounters);
    }
}

#[test]
fn t02_drag_short_prefixes_reach_the_same_epoch() {
    // Repeated splits at the minimum span can round to either side
    // of that span. The last pass also starts with a clear half tick.
    check_passes(FAST, pass, 4096, 0.002, 0.00025);
}

fn check_passes<C: Copy + std::fmt::Debug>(
    cases: impl IntoIterator<Item = C>,
    make: impl Fn(C, i32) -> Flight,
    count: u32,
    min_kick: f64,
    speed_tolerance: f64,
) {
    let mut timing = 0_f64;
    let mut response = 0_f64;
    let mut reference_error = 0_f64;
    let mut wrong = 0;
    let mut weak = 0;
    let mut worst_miss = 0_f64;
    for case in cases {
        for depth in [4, -4] {
            let start = make(case, depth);
            let (coarse, early, _) = reference(&start, count);
            let (low, first, free) = reference(&start, count * 2);
            assert!((low + f64::from(depth) * 1e-6).abs() < 0.6e-6);
            assert!((coarse - low).abs() < 1e-8, "{case:?} {coarse} {low}");
            assert_eq!(first.is_some(), depth > 0);
            assert_eq!(early.is_some(), first.is_some());
            if let Some((a, b)) = early.zip(first) {
                reference_error = reference_error.max((a - b).abs());
            }
            let mut impulse = None;
            for n in [1, 2, 4, 7, 16, 32, 64] {
                let mut test = start.clone();
                let mut hit = None;
                for i in 1..=n {
                    let end = start.time + CONTROL_DT * f64::from(i) / f64::from(n);
                    test.step_to(end);
                    assert!(test.time == end && !test.encounters.limited);
                    hit = hit.or(test.contacts.first_push);
                }
                let kick = free - test.debris[0].vel.x;
                if n == 1 {
                    let (other, velocity) = companion(&start);
                    assert_eq!(other, hit, "companion arrival at {case:?}, depth {depth}");
                    assert_eq!(velocity, test.debris[0].vel.x);
                }
                if first.is_none() {
                    worst_miss = worst_miss.max(kick.abs());
                }
                if first.is_some() != hit.is_some() {
                    eprintln!(
                        "Wrong contact at {case:?}, depth {depth} µm, {n} calls, kick {kick}"
                    );
                    wrong += 1;
                } else if let Some((a, b)) = first.zip(hit) {
                    if kick <= min_kick {
                        weak += 1;
                    }
                    timing = timing.max((a - b).abs());
                    response = response.max((kick - *impulse.get_or_insert(kick)).abs());
                }
            }
        }
    }
    eprintln!(
        "air passes, {wrong} wrong, {weak} weak, reference {reference_error:.10} s, first load {timing:.10} s, kick spread {response:.9} m/s, miss {worst_miss:.9} m/s"
    );
    assert!(reference_error < 0.25e-6);
    assert_eq!((wrong, weak), (0, 0));
    assert!(timing < 1e-6);
    assert!(response < speed_tolerance && worst_miss < 1e-6);
}

// Lateral speed in m/s and the three rounded grazing clearances
// measured independently for each speed group in PASSES.
const SLIDES: [(f64, [i32; 3]); 5] = [
    (1., [32, 129, 290]),
    (4., [391, 1564, 3513]),
    (8., [1016, 4061, 9125]),
    (16., [3672, 14649, 32871]),
    (30., [11051, 43991, 98501]),
];

fn slide(index: usize, sign: f64, depth: i32) -> Flight {
    let (speed, closing, _) = PASSES[index];
    let (cross, gaps) = SLIDES[index / 3];
    let mut f = pass((speed, closing, gaps[index % 3]), depth);
    f.debris[0].vel.z += sign * cross;
    f
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "release CPU timing for one atmospheric encounter"]
fn drag_pass_timing() {
    for &case in PASSES.iter().skip(1).step_by(3) {
        for depth in [4, -4] {
            let start = pass(case, depth);
            time_pass(&start, &format!("drag,{},{}", case.0, depth));
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "release CPU timing for one oblique encounter"]
fn oblique_pass_timing() {
    for i in (1..PASSES.len()).step_by(3) {
        let speed = PASSES[i].0;
        let cross = SLIDES[i / 3].0;
        for depth in [4, -4] {
            time_pass(
                &slide(i, 1., depth),
                &format!("oblique,{speed},{cross},{depth}"),
            );
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "release CPU timing through 4 km/s"]
fn fast_pass_timing() {
    for case @ (speed, closing, _) in FAST {
        for depth in [4, -4] {
            time_pass(
                &pass(case, depth),
                &format!("fast,{speed},{closing},{depth}"),
            );
        }
    }
}

#[cfg(target_os = "macos")]
fn time_pass(start: &Flight, prefix: &str) {
    use crate::thread_clock::thread_ns;
    let (_, _, free) = reference(start, 4096);
    let run = || {
        let mut f = start.clone();
        let before = thread_ns();
        f.step_to(CONTROL_DT);
        let ns = thread_ns() - before;
        assert!(f.time == CONTROL_DT && !f.encounters.limited);
        let arrival = f
            .contacts
            .first_push
            .map_or(-1, |t| (t * 1e9).round() as i64);
        (
            (
                f.encounters.trials,
                f.encounters.casts,
                arrival,
                free - f.debris[0].vel.x,
            ),
            ns,
        )
    };
    let (expected, _) = run();
    let times: [u64; 101] = std::array::from_fn(|_| {
        let (metrics, ns) = run();
        assert_eq!(metrics, expected);
        ns
    });
    let (trials, casts, first, kick) = expected;
    let times = times.map(|t| t.to_string()).join(" ");
    eprintln!("{prefix},{trials},{casts},{first},{kick},{times}");
}
