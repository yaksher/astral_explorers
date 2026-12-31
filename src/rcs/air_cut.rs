//! Separate at the top of the Dart envelope before any valve allocation.
use super::*;
use crate::{
    craft::{Craft, EngineRole, Part, routing::InletAir},
    flight::{CONTROL_DT, EARTH_RADIUS, atmosphere::Layer},
};

fn staged(hot: bool) -> Flight {
    // The same paired Dart and charged separator as debris_air::staged_dart.
    let c = Craft::decode(
        "KSP21 0 0 Aafa~032Aa~0305a[1.25:500:100]fa~032Aa 1,0,0,2,0,0,~032Ea 4,0,0,2,0,0,~032Ea",
    )
    .unwrap();
    let mut f = Flight::try_new(&c).unwrap();
    f.launch();
    f.ground.release();
    f.set_sas(false);
    f.pos = Vec3::Y * (EARTH_RADIUS + 5000.);
    let speed = |f: &Flight, mach| {
        let layer = Layer::at(f.body, f.center_altitude()).unwrap();
        f.body.surface_velocity(f.pos) + f.direction() * (mach / layer.inverse_sound())
    };
    if hot {
        f.vel = speed(&f, 1.1);
        f.step(CONTROL_DT);
    }
    f.attitude.momentum = Vec3::ZERO;
    f.vel = speed(&f, 4.405);
    f.refresh_pressure();
    assert!(f.set_engine_role(5, EngineRole::Shared));
    f.set_throttle(1.);
    assert_eq!(f.engine_response(5).unwrap() > 0., hot);
    assert_eq!(f.engine_output(5), 0.);
    assert!(f.air_data().unwrap().mach > 4.4);
    f
}

fn cross_envelope(hot: bool) {
    let seed = staged(hot);
    for (armed, supply, open) in [
        (false, Some(0.), true),
        (true, None, true),
        (true, Some(0.), false),
    ] {
        let mut f = seed.clone();
        f.set_rcs(armed);
        f.set_rcs_supply(supply).unwrap();
        assert!(f.rcs_allocation().is_none());
        let before = bincode::serialize(&f).unwrap();
        let initial = f.propellants(4).unwrap();
        let velocity = f.vel;
        let mass = f.mass();
        for _ in 0..2 {
            f = bincode::deserialize(&before).unwrap();
            assert!(f.stage());
            let d = &f.debris()[0];
            let data = d.air_data().unwrap();
            let mach = data.mach;
            assert!((4.3..4.4).contains(&mach));
            // Verify inlet eligibility from post-kick motion even when
            // all air valves are shut and the feed skips its own lookup.
            let r = d.pos - d.body.position(d.time);
            let atm = d.body.pressure_at_altitude(r.len() - d.body.radius());
            let v = d.vel - d.body.velocity(d.time) - d.body.surface_velocity(r);
            let [x, y, z] = d.basis();
            let air = Some(InletAir {
                mach,
                density: data.density,
                velocity: Vec3::new(v.dot(x), v.dot(y), v.dot(z)),
            });
            let dart = Part::DartRamjet.spec();
            let (flow, efficiency) = dart.installed_performance(atm, air, Vec3::Y);
            assert!(flow > 0. && efficiency > 0.);
            assert!(Part::ConeInlet.spec().air_capture(atm, air, Vec3::Y) > 0.);
            assert_eq!(d.instances()[2].index, 5);
            assert!(f.air_data().unwrap().mach > 4.405);
            assert!(((f.vel - velocity) * f.mass() + (d.vel - velocity) * d.mass()).len() < 1e-7);
            let work = 0.5 * f.mass() * d.mass() / mass * (f.vel - d.vel).len().powi(2);
            assert!((work - 50_000. * 0.995).abs() < 1e-5);
            assert_eq!(d.propellants(1), Some(initial));
            let immediate = d.engine_output(2);
            let after = bincode::serialize(&f).unwrap();
            for _ in 0..2 {
                let mut restored: Flight = bincode::deserialize(&after).unwrap();
                restored.step(0.001);
                let loose = &restored.debris()[0];
                let spent = initial[0] - loose.propellants(1).unwrap()[0];
                println!(
                    "hot={hot} armed={armed} cap={supply:?} Mach 4.405 -> {mach:.9} N at cut={immediate:.10} N after 1 ms={:.10} LF={spent:.12}",
                    loose.engine_output(2)
                );
                assert_eq!(immediate > 0., hot && open);
                assert_eq!(loose.engine_output(2) > 0., open);
                assert_eq!(loose.thrust_force().len() > 0., open);
                assert_eq!(spent > 0., open);
                assert_eq!(loose.time, d.time + 0.001);
            }
        }
    }
}

#[test]
fn mixed_intake_immediate_cold_cut() {
    cross_envelope(false);
}

#[test]
fn mixed_intake_immediate_hot_cut() {
    cross_envelope(true);
}
