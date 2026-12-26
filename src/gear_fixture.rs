//! One control interval of a ram and a landing gear command in orbit.
//! Include the joint solve, accepted pose, gear clearance and stroke.
//! Leave propagation, serialization and resets outside the timer.
use super::*;
use crate::{series, thread_clock::thread_ns};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
};

fn gear_drive(name: &str, craft: &Craft) {
    let mut start = Flight::try_new(craft).unwrap();
    start.orbit_test();
    start.set_sas(false);
    let ram = start.part_id(2).unwrap();
    let retract = name == "retract";
    if retract {
        assert!(start.command_joint(ram, Some(100)));
        for _ in 0..240 {
            start.advance_drives(CONTROL_DT);
        }
        start.toggle_gear();
        start.gear = start.gear.after(3.);
        assert_eq!(start.gear, Gear::Deployed);
        assert!(start.command_joint(ram, Some(0)));
        for _ in 0..240 {
            start.advance_drives(CONTROL_DT);
        }
    }
    start.toggle_gear();
    if matches!(name, "extend" | "retract") {
        start.gear = start.gear.after(3.);
        assert!(start.gear.blocked());
    }
    assert!(start.command_joint(ram, Some(100)));
    let mut f = start.clone();
    let tick = |f: &mut Flight| {
        f.advance_drives(CONTROL_DT);
        f.gear = f.gear.after(CONTROL_DT);
    };
    for _ in 0..24 {
        tick(&mut f);
    }
    assert!(f.driving(), "{name} {:?}", f.joints().next());
    let mut times = [0; 401];
    let mut trace = DefaultHasher::new();
    let mut resets = 0;
    for ns in &mut times {
        if !f.driving() || matches!(f.gear, Gear::Stowed | Gear::Deployed) {
            assert!(f.drives[0].position > 0. && f.gear.fraction() != start.gear.fraction());
            bincode::serialize(&f).unwrap().hash(&mut trace);
            f.clone_from(&start);
            resets += 1;
        }
        let before = thread_ns();
        tick(black_box(&mut f));
        *ns = thread_ns() - before;
        bincode::serialize(&(&f.drives, f.gear))
            .unwrap()
            .hash(&mut trace);
    }
    assert!(resets > 0);
    bincode::serialize(&f).unwrap().hash(&mut trace);
    let id = trace.finish();
    let n = craft.count();
    let [p50, p95, p99] = series::summarize(name, "gear", n, id, 1, &mut times);
    eprintln!("{name} {n} {id:016x} {p50} {p95} {p99} resets={resets}");
}

#[test]
#[ignore = "release landing gear timing under joint motion"]
fn gear_drive_timing() {
    let reach = Craft::decode(include_str!("../examples/reach-gear.craft")).unwrap();
    gear_drive("extend", &reach);
    gear_drive("retract", &reach);
    for (name, n) in [("clear", 4), ("long", 128)] {
        let tanks = "~02A9a".repeat(n - 3);
        let craft = Craft::decode(&format!("KSP7 0 ~02EEa~02F6a~01C3a{tanks}")).unwrap();
        gear_drive(name, &craft);
    }
    let wheels = Craft::decode("KSP7 0 ~02EEa~02A9a~01C3a~02A9a 1,90,0,2,0,0,~0303a").unwrap();
    gear_drive("wheels", &wheels);
}
