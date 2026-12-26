//! Record two releases from the same payload design for inspection or replay.
//! Pass an output directory, e.g. cargo run --example fairing -- target/fairings.
use astral_explorers::{
    craft::Craft,
    flight::Body,
    pilot::Command,
    recording::{Recording, Session, Start},
};
use std::{fs, path::PathBuf};

fn main() {
    let path = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("supply the output directory"),
    );
    fs::create_dir_all(&path).unwrap();
    for (name, start, tick, action) in [
        ("clamshell", Start::Pad, 600, Command::Stage),
        (
            "segmented",
            Start::Orbit(Body::Earth),
            60,
            Command::Jettison,
        ),
    ] {
        let mut c = Craft::decode(include_str!("payload-fairing.craft")).unwrap();
        if start != Start::Pad {
            let mut config = c.config(4).unwrap();
            let f = config.fairing.as_mut().unwrap();
            f.sides = 4;
            f.clamshell = false;
            f.staged = false;
            c.set_config(4, config).unwrap();
        }
        let mut run = Session::recorded(c, start.clone()).unwrap();
        if start == Start::Pad {
            run.command(Command::Stage);
        }
        for _ in 0..tick {
            run.tick();
        }
        assert!(run.run().sim.has_fairing());
        let mass = run.run().sim.mass();
        run.command(action);
        let sim = &run.run().sim;
        let release = sim.fairing_release().expect("fairing must open");
        let dropped = mass - sim.mass();
        assert!((dropped - release.shell.shell_mass()).abs() < 1e-7);
        println!(
            "{name} at tick {tick} released {} pieces, {dropped:.1} kg",
            release.pieces()
        );
        for _ in 0..240 {
            run.tick();
        }
        let raw = run.recording().unwrap().encode().unwrap();
        let replay = Recording::decode(&raw).unwrap().resume().unwrap();
        assert_eq!(replay.run().sim.sample(), run.run().sim.sample());
        fs::write(path.join(format!("{name}.kmr")), raw).unwrap();
    }
}
