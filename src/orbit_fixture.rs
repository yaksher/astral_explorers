//! T01. The reference vectors come from independent anomaly equations
//! evaluated offline. See benchmarks/orbit for the generator and inputs.
use super::*;

#[test]
fn t01_cartesian_coasts() {
    let mut failures = 0;
    let mut count = 0;
    for row in include_str!("../benchmarks/orbit/t01.csv").lines().skip(1) {
        let (name, data) = row.split_once(',').unwrap();
        let mut fields = data.split(',').map(|s| s.parse::<f64>().unwrap());
        let [mu, rp, vp, dt, x, y, vx, vy] = std::array::from_fn(|_| fields.next().unwrap());
        assert!(fields.next().is_none());
        let coast = Coast {
            epoch: 0.,
            initial: State {
                r: Vec3::X * rp,
                v: Vec3::Y * vp,
            },
            mu,
        };
        count += 1;
        let Some(actual) = coast.at(dt) else {
            eprintln!("{name} t={dt} unresolved");
            failures += 1;
            continue;
        };
        let r = Vec3::new(x, y, 0.);
        let v = Vec3::new(vx, vy, 0.);
        let dr = (actual.r - r).len();
        let dv = (actual.v - v).len();
        let phase = r.cross(actual.r).z.atan2(r.dot(actual.r));
        eprintln!("{name} t={dt} dr={dr:.4e} m dv={dv:.4e} m/s phase={phase:.4e} rad");
        if !(dr <= 1e-3 + 1e-12 * r.len() && dv <= 1e-6 + 1e-12 * v.len()) {
            failures += 1;
        }
    }
    assert_eq!(count, 53);
    assert_eq!(failures, 0);
}

#[test]
fn t01_coast_queries_preserve_the_epoch() {
    let mut craft = Craft::empty();
    craft.insert(Part::Tank, 0).unwrap();
    let mut start = Flight::try_new(&craft).unwrap();
    start.orbit_test();
    start.vel = start.vel + Vec3::new(100., 50., 30.);
    let mut direct = start.clone();
    direct.step_to(4.);
    assert_eq!(direct.coast_epoch(), Some(0.));
    assert!(direct.sample().coast_at(3.).is_none());
    for hz in [30, 60, 120, 144] {
        let mut f = start.clone();
        let mut map = Forecast::default();
        for frame in 1..=4 * hz {
            f.step_to(f64::from(frame) / f64::from(hz));
            if frame % hz == 1 {
                f.forecast_into(&mut map, &[]);
                for i in [3, 1, 4, 0, 2] {
                    let pair = &map.samples[i..=i + 1];
                    pair[0]
                        .coast_at((pair[0].time + pair[1].time) * 0.5)
                        .unwrap();
                }
            }
        }
        assert_eq!(f.coast, direct.coast);
        assert_eq!((f.pos, f.vel), (direct.pos, direct.vel));
    }
    // A reverse solve away from an apsis must reverse the radial term too.
    let reverse = Coast {
        epoch: direct.time,
        initial: direct.arc().local,
        mu: EARTH_MU,
    };
    let original = reverse.at(0.).unwrap();
    assert!((original.r - start.pos).len() < 1e-6);
    assert!((original.v - start.vel).len() < 1e-9);
}

#[test]
fn t01_phase_keeps_a_fractional_cutoff_epoch() {
    // The query epoch has coarser spacing than the difference in cutoff
    // times. Subtracting in one f64 before reducing turns erases it.
    let late = 58_285_166_496.857_55;
    let coast = Coast {
        epoch: 0.,
        initial: State {
            r: Vec3::X * 7_000_000.,
            v: Vec3::Y * 10_645.018_145_203_618,
        },
        mu: 3.986004418e14,
    };
    let delay = 1e-6;
    let first = coast.at(late).unwrap();
    let second = Coast {
        epoch: delay,
        ..coast
    }
    .at(late)
    .unwrap();
    assert_eq!(late - delay, late);
    assert!((first.r - second.r - first.v * delay).len() < 1e-6);
}

#[test]
fn t01_brief_lunar_patch_between_clear_endpoints() {
    let mut craft = Craft::empty();
    craft.insert(Part::Tank, 0).unwrap();
    for offset in [-0.001, 0., 0.001] {
        // At t=1 the craft passes over the moving moon's pole at 10.5 km/s.
        // The unpatched endpoints at 0 and 2 s are both outside the sphere.
        let flyby = Coast {
            epoch: 1.,
            initial: State {
                r: moon_pos(1.) + Vec3::Z * (MOON_SOI + offset),
                v: moon_vel(1.) + Vec3::X * 10_500.,
            },
            mu: EARTH_MU,
        };
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        let start = flyby.at(0.).unwrap();
        f.pos = start.r;
        f.vel = start.v;
        assert!(f.arc().gap(Shell::Sphere(Body::Moon)) > 0.5);
        assert!((flyby.at(2.).unwrap().r - moon_pos(2.)).len() > MOON_SOI + 0.5);
        let mut map = Forecast::default();
        f.forecast_into(&mut map, &[]);
        let visit: Vec<_> = map
            .samples
            .iter()
            .filter(|s| s.time <= 2. && s.body == Body::Moon)
            .collect();
        f.step_to(2.);
        assert_eq!(f.body, Body::Earth);
        let epoch = f.coast_epoch().unwrap();
        eprintln!("lunar offset {offset:+.3} m, final Earth epoch {epoch:.9} s");
        if offset < 0. {
            assert!((1.03..1.04).contains(&epoch));
            assert!((0.96..0.97).contains(&visit.first().unwrap().time));
            assert!((visit.last().unwrap().time - epoch).abs() < 1e-6);
        } else {
            assert!(visit.is_empty());
            assert_eq!(epoch, 0.);
            assert_eq!(f.coast.unwrap().initial, start);
        }
    }
}

#[test]
fn t01_coast_and_moving_primary_resolve_a_microsecond_after_a_trillion_seconds() {
    use crate::epoch::Epoch;
    let mut craft = Craft::empty();
    craft.insert(Part::Tank, 0).unwrap();
    let mut flight = Flight::try_new(&craft).unwrap();
    assert_eq!(flight.coast_at_epoch(Epoch::ZERO), None);
    flight.orbit_test();
    flight.step_to(1.);
    let original = flight.coast;
    assert_eq!(flight.coast_epoch(), Some(0.));
    let start = flight.coast_at_epoch(Epoch::ZERO).unwrap();
    let mut samples = Vec::new();
    for row in include_str!("../benchmarks/orbit/epochs.csv")
        .lines()
        .skip(1)
    {
        let mut fields = row.split(',');
        let epoch = Epoch::new(
            fields.next().unwrap().parse().unwrap(),
            fields.next().unwrap().parse().unwrap(),
        )
        .unwrap();
        let [x, y, vx, vy, mx, my, mvx, mvy] =
            std::array::from_fn(|_| fields.next().unwrap().parse::<f64>().unwrap());
        assert_eq!(fields.next(), None);
        let craft = flight.coast_at_epoch(epoch).unwrap();
        assert_eq!(craft, start.coast_at(epoch).unwrap());
        let moon = OrbitalState {
            primary: Body::Moon,
            epoch,
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
        }
        .in_frame(Body::Earth)
        .unwrap();
        for (state, pos, vel) in [
            (craft, Vec3::new(x, y, 0.), Vec3::new(vx, vy, 0.)),
            (moon, Vec3::new(mx, my, 0.), Vec3::new(mvx, mvy, 0.)),
        ] {
            let dr = (state.position - pos).len();
            let dv = (state.velocity - vel).len();
            let phase = pos.cross(state.position).z.atan2(pos.dot(state.position));
            eprintln!("{epoch:?} dr={dr:.4e} m dv={dv:.4e} m/s phase={phase:.4e} rad");
            assert!(dr < 1e-6 && dv < 1e-9);
        }
        let local = craft.in_frame(Body::Moon).unwrap();
        assert_eq!(local.position, craft.position - moon.position);
        assert_eq!(local.velocity, craft.velocity - moon.velocity);
        let back = local.in_frame(Body::Earth).unwrap();
        let position_ulp = f64::EPSILON * MOON_ORBIT;
        assert!((back.position - craft.position).len() < position_ulp);
        assert!((back.velocity - craft.velocity).len() < 1e-11);
        samples.push([craft, moon]);
    }
    assert_eq!(samples.len(), 2);
    assert_eq!(1e12_f64 + 1e-6, 1e12);
    for (first, second) in samples[0].into_iter().zip(samples[1]) {
        assert_eq!(second.epoch.nanos_since(first.epoch), 1000);
        let precision = (2. * f64::EPSILON * first.position.len()).max(1e-8);
        assert!((second.position - first.position - first.velocity * 1e-6).len() < precision);
        for (a, b) in [(first, second), (second, first)] {
            let nearby = a.coast_at(b.epoch).unwrap();
            assert!((nearby.position - b.position).len() < precision);
            assert!((nearby.velocity - b.velocity).len() < 1e-10);
        }
    }
    assert_eq!(flight.coast, original);
}

#[test]
fn t01a_relative_views_cancel_the_parent_before_narrowing() {
    use crate::epoch::Epoch;
    let spacing = f64::from(0.002_f32.next_up() - 0.002_f32);
    let epoch = Epoch::new(1_000_000_000_000, 1000).unwrap();
    let origin = OrbitalState {
        primary: Body::Earth,
        epoch,
        position: Vec3::ZERO,
        velocity: Vec3::ZERO,
    };
    for (i, axis) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
        for distance in [0., 600_000., 7_000_000., 150_000_000_000.] {
            for sign in [-1., 1.] {
                let parent = OrbitalState {
                    position: axis * (distance * sign),
                    velocity: axis * 7500.,
                    ..origin
                };
                let other = OrbitalState {
                    velocity: axis * 7500.01,
                    ..parent
                };
                let a = parent
                    .relative_site(parent, Vec3::ZERO, Vec3::ZERO)
                    .unwrap()
                    .packed(0., 0.)
                    .unwrap();
                let b = other
                    .relative_site(parent, axis * 0.002, Vec3::ZERO)
                    .unwrap();
                let view = b.packed(spacing, 1e-6).unwrap();
                let gap = f64::from(view.offset[i] - a.offset[i]);
                let speed = f64::from(view.velocity[i] - a.velocity[i]);
                // Exact rational controls, independent of the translation.
                assert!((500. * gap - 1.).abs() <= 500. * spacing);
                assert!((100. * speed - 1.).abs() <= 100. * 1e-6);
                assert!(b.packed(0., 1e-6).is_none());
                assert!(b.packed(spacing, 0.).is_none());
            }
        }
    }
    let flat = (150_000_000_000_f64 + 0.002) - 150_000_000_000.;
    let slow = f64::from(7500.01_f32 - 7500_f32);
    assert_eq!(flat, 0.00201416015625);
    assert_eq!(slow, 0.009765625);
    assert!((flat - 0.002).abs() > spacing && (slow - 0.01).abs() > 1e-6);

    let next = OrbitalState {
        epoch: epoch.checked_add_nanos(1).unwrap(),
        ..origin
    };
    assert!(next.relative_site(origin, Vec3::ZERO, Vec3::ZERO).is_none());
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let v = Vec3::new(0., bad, 0.);
        let invalid = OrbitalState {
            position: v,
            ..origin
        };
        assert!(
            invalid
                .relative_site(origin, Vec3::ZERO, Vec3::ZERO)
                .is_none()
        );
        assert!(origin.relative_site(origin, Vec3::ZERO, v).is_none());
        assert!(
            LocalState {
                offset: v,
                velocity: Vec3::ZERO
            }
            .packed(1., 1.)
            .is_none()
        );
    }
    let huge = LocalState {
        offset: Vec3::ZERO,
        velocity: Vec3::X * f64::MAX,
    };
    assert!(huge.packed(0., f64::MAX).is_none());
}

#[test]
fn t01a_recentered_views_preserve_live_coast_and_events() {
    use crate::epoch::Epoch;
    let mut craft = Craft::empty();
    craft.insert(Part::Tank, 0).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.orbit_test();
    f.step_to(1.);
    let mut direct = f.clone();
    let epoch = Epoch::new(1, 0).unwrap();
    let sample = f.coast_at_epoch(epoch).unwrap();
    let moon = sample.in_frame(Body::Moon).unwrap();
    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
        for sign in [-1., 1.] {
            let shift = axis * sign;
            let origin = OrbitalState {
                position: moon.position + shift * 32.,
                velocity: moon.velocity - shift * 24.,
                ..moon
            };
            let site = sample
                .relative_site(origin, shift * 0.002, Vec3::ZERO)
                .unwrap();
            assert!((site.offset - shift * (-31.998)).len() < 1e-8);
            assert!((site.velocity - shift * 24.).len() < 1e-10);
            assert!(site.packed(1e-6, 1e-6).is_some());
        }
    }
    f.step_to(3.);
    direct.step_to(3.);
    assert_eq!(f.coast_epoch(), Some(0.));
    assert_eq!(f.coast, direct.coast);
    assert_eq!(
        (f.pos, f.vel, f.body, f.time, f.collision_count),
        (
            direct.pos,
            direct.vel,
            direct.body,
            direct.time,
            direct.collision_count
        )
    );
}
