//! Flight motor work at the control rate. Exclude propagation and
//! aerodynamic loads. Include current gear, geometry, power and reaction.
use super::*;
use crate::{series, thread_clock::thread_ns};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
};

fn motor(name: &str, craft: Craft, goals: &[(usize, u8)]) {
    let mut start = Flight::try_new(&craft).unwrap();
    start.orbit_test();
    start.set_sas(false);
    for &(id, target) in goals {
        assert!(start.command_joint(id, Some(target)), "{name} {id}");
    }
    let mut flight = start.clone();
    for _ in 0..24 {
        flight.advance_drives(CONTROL_DT);
    }
    let mut times = [0; 401];
    let mut trace = DefaultHasher::new();
    let mut completed = 0;
    for ns in &mut times {
        if !flight.driving() {
            flight.clone_from(&start);
            completed += 1;
        }
        let before = thread_ns();
        black_box(&mut flight).advance_drives(CONTROL_DT);
        *ns = thread_ns() - before;

        bincode::serialize(&flight.drives).unwrap().hash(&mut trace);
        if !flight.driving() {
            if name == "obstruction" {
                let drive = flight.drives[0];
                assert_eq!(drive.status, DriveStatus::Blocked);
                assert!((drive.position - 0.23417).abs() < 0.003);
            } else {
                assert!(
                    flight
                        .drives
                        .iter()
                        .all(|d| d.status == DriveStatus::Locked),
                    "{name} {:?}",
                    flight.drives
                );
            }
            bincode::serialize(&flight).unwrap().hash(&mut trace);
        }
    }
    bincode::serialize(&flight).unwrap().hash(&mut trace);
    let id = trace.finish();
    let n = craft.count();
    let [p50, p95, p99] = series::summarize(name, "motor", n, id, 1, &mut times);
    assert!(flight.drives.iter().all(|d| d.position > 0.));
    eprintln!("{name} {n} {id:016x} {p50} {p95} {p99} resets={completed}");
}

#[test]
#[ignore = "release flight motor timing"]
fn flight_motor_timing() {
    motor(
        "arm",
        Craft::decode(include_str!("../examples/inspection-arm.craft")).unwrap(),
        &[(1, 100), (2, 100), (3, 48)],
    );
    motor(
        "obstruction",
        Craft::decode(include_str!("../examples/elbow-fit.craft")).unwrap(),
        &[(1, 100)],
    );
    for (name, n, code) in [
        ("slew_32", 32, "~01C1a"),
        ("ram_128", 128, "~01C3a"),
        ("elbow_128", 128, "~01C2a"),
        ("slew_500", 500, "~01C1a"),
    ] {
        let index = n / 2;
        let top = "Ba".repeat(index);
        let bottom = "Ba".repeat(index - 2);
        let craft = Craft::decode(&format!("KSP7 0 {top}{code}{bottom}~02F0a")).unwrap();
        assert_eq!(craft.count(), n);
        motor(name, craft, &[(index, 100)]);
    }
}
