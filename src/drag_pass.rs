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
    check_passes(PASSES, 2048, 25e-6);
}

#[test]
fn t02_drag_reversal_needs_relative_braking() {
    let mut start = pass(PASSES[13], 4);
    for sliding in [false, true] {
        if sliding {
            // Rapid transverse motion remains, even when the radial
            // component of velocity reverses on this interval.
            start.debris[0].vel.z += 30.;
        }
        let mut free = start.clone();
        assert_eq!(free.unopposed(CONTROL_DT, None), None);
        for [i, j] in [[0, 1], [1, 0]] {
            let from = start.collider(i);
            let to = start.collider(j);
            let d = to.pos - from.pos;
            let dv = to.vel - from.vel;
            assert!(d.dot(dv) < 0.);
            assert!(d.dot(free.collider(j).vel - free.collider(i).vel) > 0.);
            let mut w = Workspace::default();
            w.pairs.push([i, j]);
            let result = w.first(&start, &free, CONTROL_DT, false);
            assert_eq!(result.is_ok(), sliding);
            if let Err(span) = result {
                assert!((SHORT_IMPACT..CONTROL_DT).contains(&span));
            }
        }
    }
}

#[test]
fn t02_drag_short_prefixes_reach_the_same_epoch() {
    // Repeated splits at the minimum span can round to either side
    // of that span. The last pass also starts with a clear half tick.
    let fast = [
        (3000., 20., 53265),
        (4000., 18., 24353),
        (4000., 34., 86336),
        (4000., 88., 566138),
    ];
    check_passes(&fast, 4096, 0.00025);
}

fn check_passes(cases: &[(f64, f64, i32)], count: u32, speed_tolerance: f64) {
    let mut timing = 0_f64;
    let mut response = 0_f64;
    let mut reference_error = 0_f64;
    let mut wrong = 0;
    let mut weak = 0;
    let mut worst_miss = 0_f64;
    for &case in cases {
        for depth in [4, -4] {
            let start = pass(case, depth);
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
                    if kick <= 0.002 {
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

#[cfg(target_os = "macos")]
#[test]
#[ignore = "release CPU timing for one atmospheric encounter"]
fn drag_pass_timing() {
    use crate::thread_clock::thread_ns;
    for &case in PASSES.iter().skip(1).step_by(3) {
        for depth in [4, -4] {
            let start = pass(case, depth);
            let (_, _, free) = reference(&start, 4096);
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
            eprintln!(
                "drag,{},{depth},{trials},{casts},{first},{kick},{times}",
                case.0
            );
        }
    }
}
