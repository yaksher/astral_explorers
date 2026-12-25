//! T01 live propulsion and the manufactured P3b trajectory.
use super::*;
use crate::craft::Config;

// A T-22 at 1% fuel and 2% oxidizer feeds one Pico. The first 20 kg can
// burn. Another 11 kg of oxidizer stays aboard.
const WET: f64 = 250. + 500. + 20. + 11.;
const EXHAUST: f64 = 345. * 9.80665;
const FLOW: f64 = 60_000. / EXHAUST;

// Independent kick-drift-kick reference. Integrate gravity with short
// steps and add the rocket equation impulse for each half step. Relative
// to the tank center the dry engine sits 1.25 m aft. As propellant leaves,
// the center shifts aft without imparting any velocity to a nonspinning hull.
fn reference(mut s: State, duration: f64, flow: f64) -> State {
    let gravity = |r: Vec3| r * (-398600.435507e9 / r.len().powi(3));
    let h = duration / 2048.;
    let mass = |i: f64| WET - flow * h * i;
    let impulse = |a: f64, b: f64| Vec3::X * (EXHAUST * (a / b).ln());
    for i in 0..2048 {
        let i = f64::from(i);
        let (a, b, c) = (mass(i), mass(i + 0.5), mass(i + 1.));
        s.v = s.v + gravity(s.r) * (0.5 * h) + impulse(a, b);
        s.r = s.r + s.v * h + Vec3::X * (500. * 1.25 * (a.recip() - c.recip()));
        s.v = s.v + gravity(s.r) * (0.5 * h) + impulse(b, c);
    }
    s
}

fn check_state(time: f64, actual: State, expected: State) {
    let dr = (actual.r - expected.r).len();
    let dv = (actual.v - expected.v).len();
    eprintln!("t={time:.12} dr={dr:.3e} m dv={dv:.3e} m/s");
    assert!(dr <= 1e-3 && dv <= 1e-6);
}

#[test]
fn t01_live_cutoff_uses_actual_exhaustion_or_interruption() {
    let mut craft = Craft::empty();
    craft.insert(Part::Tank, 0).unwrap();
    craft.insert(Part::Engine, 1).unwrap();
    craft
        .set_config(
            0,
            Config {
                fuel: 1,
                oxidizer: 2,
                ..Config::default()
            },
        )
        .unwrap();
    for duration in [20. / FLOW, 0.373] {
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        f.step_to(2.);
        assert_eq!(f.coast_epoch(), Some(0.));
        let cutoff = f.time + duration;
        let expected = reference(f.arc().local, duration, FLOW);
        f.set_throttle(1.);
        if duration < 20. / FLOW {
            f.step_to(cutoff);
            assert!(f.under_thrust() && f.coast_epoch().is_none());
            f.set_throttle(0.);
        }
        // Let the live solver find exhaustion inside a tick, then keep
        // advancing well beyond the nominal burn in both cases.
        f.step_to(4.);
        let coast = f.coast.unwrap();
        assert_eq!(f.time, 4.);
        assert!(!f.under_thrust());
        assert!((coast.epoch - cutoff).abs() <= 1e-6);
        assert!((f.mass() - (WET - FLOW * duration)).abs() < 1e-9);
        let [fuel, oxidizer, _] = f.propellants(0).unwrap();
        assert!((fuel - (20. - FLOW * duration) * 0.45).abs() < 1e-9);
        assert!((oxidizer - (22. - FLOW * duration * 0.55)).abs() < 1e-9);
        check_state(coast.epoch, coast.initial, expected);
        check_state(
            f.time,
            f.arc().local,
            reference(expected, f.time - cutoff, 0.),
        );
    }
}

// P3b uses Earth and Moon as the parent and satellite identifiers. Both
// gravity fields, the moving origin and the air radius are synthetic.
fn axes(theta: f64) -> (Vec3, Vec3) {
    let (s, c) = theta.sin_cos();
    (Vec3::new(c, s, 0.), Vec3::new(-s, c, 0.))
}

fn satellite(t: f64) -> State {
    let (r, tangent) = axes(0.4);
    State {
        r: r * 1.06 + tangent * (0.08 + 0.2 * (t - 1.4)),
        v: tangent * 0.2,
    }
}

fn powered(t: f64) -> (State, Vec3) {
    let (r, tangent) = axes(0.5 * t + 0.25 * t * t - 0.75);
    let rate = 0.5 + 0.5 * t;
    // Supply only the acceleration in excess of unit central gravity.
    let thrust = r * (1. - rate * rate) + tangent * 0.5;
    (
        State {
            r,
            v: tangent * rate,
        },
        thrust,
    )
}

fn trial(start: Arc, target: f64, burning: bool) -> (Arc, Option<Shell>) {
    let field = Gravity {
        edge: 1e-7,
        mu: if start.body == Body::Earth { 1. } else { 0.064 },
        air_radius: (start.body == Body::Moon).then_some(0.08),
        sphere: |b| if b == Body::Moon { 0.1 } else { f64::INFINITY },
        children: if start.body == Body::Earth {
            &[Body::Moon]
        } else {
            &[]
        },
        satellite: |_, t| satellite(t),
    };
    let air = field.in_air(start.local);
    let sample = field.sampler(start, burning || air, |_, dt| {
        if burning {
            powered(start.time + dt).1
        } else {
            Vec3::ZERO
        }
    });
    // There is no solid terrain or warp floor in this scene.
    field
        .radial_step(start, sample(target).unwrap(), sample, air, None, |_| true)
        .unwrap()
}

fn cutoff(stop: f64) -> Arc {
    let mut arc = Arc {
        body: Body::Earth,
        local: powered(0.).0,
        time: 0.,
        coast: None,
    };
    for tick in 1..=120 {
        let end = (f64::from(tick) / 120.).min(stop);
        let (next, event) = trial(arc, end, true);
        assert_eq!(event, None);
        assert!(next.coast.is_none());
        arc = next;
        if end == stop {
            break;
        }
    }
    assert_eq!(arc.time, stop);
    check_state(stop, arc.local, powered(stop).0);
    arc
}

#[test]
fn t01_manufactured_cutoff_moving_patch_and_entry() {
    let coast = cutoff(1.);
    let (patch, event) = trial(coast, 1.45, false);
    assert_eq!(event, Some(Shell::Sphere(Body::Moon)));
    assert_eq!(patch.body, Body::Moon);
    assert!(patch.coast.is_none());
    assert!((patch.time - 1.4).abs() <= 1e-6);
    // With a later deadline the unpatched trial has already left the
    // sphere again. It must still stop at the same first entry.
    let (wide, event) = trial(coast, 1.75, false);
    assert_eq!(event, Some(Shell::Sphere(Body::Moon)));
    assert!((wide.time - patch.time).abs() < 1e-9);
    let (r, tangent) = axes(0.4);
    check_state(
        patch.time,
        patch.local,
        State {
            r: r * -0.06 - tangent * 0.08,
            v: tangent * 0.8,
        },
    );

    // Evaluate the outgoing track independently of the frame change.
    let old = Coast {
        epoch: coast.time,
        initial: coast.local,
        mu: 1.,
    };
    let before = old.at(patch.time).unwrap();
    let center = satellite(patch.time);
    assert!((before.r - (patch.local.r + center.r)).len() < 1e-14);
    assert!((before.v - (patch.local.v + center.v)).len() < 1e-14);

    // Re-query the remaining interval in the new gravity field. The first
    // inward crossing has eccentric anomaly -acos(1/4) on the e=0.8 ellipse.
    let (entry, event) = trial(patch, 1.45, false);
    assert_eq!(event, Some(Shell::Air));
    assert_eq!(entry.coast.unwrap().epoch, patch.time);
    assert!((entry.time - 1.428_409_615_548).abs() <= 1e-6);
    assert!((entry.local.r.len() - 0.08).abs() < 1e-10);
    assert!(entry.local.r.dot(entry.local.v) < 0.);
    let (inside, event) = trial(entry, entry.time + 0.001, false);
    assert_eq!(event, None);
    assert!(inside.coast.is_none() && inside.local.r.len() < 0.08);
    eprintln!(
        "cutoff={:.12} patch={:.12} entry={:.12}",
        coast.time, patch.time, entry.time
    );

    // Cutting power within a tick misses the moon. No nominal event survives.
    let cut = cutoff(0.731);
    let (miss, event) = trial(cut, 1.45, false);
    assert_eq!(event, None);
    let actual = miss.coast.unwrap();
    assert_eq!((actual.epoch, actual.initial), (cut.time, cut.local));
    assert!((miss.local.r - satellite(miss.time).r).len() > 0.1);
}
