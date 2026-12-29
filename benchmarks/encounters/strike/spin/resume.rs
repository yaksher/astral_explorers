// Link against the same release libraries, outside the clean build trees.
use astral_explorers::{flight::fixture, pilot::Run};
use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::args_os().nth(1).unwrap());
    for case in [
        "ground-normal",
        "ground-oblique",
        "ground-ridge",
        "ground-clear",
        "ground-slow",
        "ground-earth",
        "ground-earth-intact",
        "ground-landing",
    ] {
        let mut live = Run::new(fixture(case).0);
        let mut resumed = live.clone();
        let calls = match case {
            "ground-landing" => 120,
            "ground-clear" => 3,
            _ => 4,
        };
        for tick in 0..calls {
            let packed = bincode::serialize(&resumed).unwrap();
            resumed = bincode::deserialize(&packed).unwrap();
            let before = live.sim.time;
            assert_eq!(live.tick(), resumed.tick());
            assert!(live.sim.time > before && !live.sim.encounters.limited);
            let bytes = bincode::serialize(&live).unwrap();
            assert!(
                bytes == bincode::serialize(&resumed).unwrap(),
                "{case} {tick}"
            );
            fs::write(root.join(format!("{case}-{tick:03}.bin")), bytes).unwrap();
        }
        println!("{case},{calls}");
    }
}
