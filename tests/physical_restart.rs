//! A changed physical catalogue must not reinterpret an existing flight.
use astral_explorers::{
    craft::{Craft, Part},
    flight::Body,
    pilot::Command,
    recording::{Error, Recording, Session, Start},
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
    time::SystemTime,
};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn next_tick(mut session: Session) -> Vec<u8> {
    let before = session.run().sim.time;
    session.command(Command::Suspend(false));
    session.tick();
    assert!(session.run().sim.time > before);
    session.command(Command::Suspend(true));
    session.snapshot().unwrap()
}

fn check_flight(dir: &Path, mode: &str) {
    let craft = Craft::decode(include_str!("../examples/friendship.craft").trim()).unwrap();
    let mut flight = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
    let mass = flight.run().sim.mass();
    let save = dir.join("flight.kss");
    let tape = dir.join("flight.kmr");
    let next = dir.join("next.kss");
    match mode {
        "save" => {
            assert_eq!(Part::FriendshipCommand.spec().dry, 950.);
            flight.tick();
            flight.command(Command::Suspend(true));
            let suspended = flight.snapshot().unwrap();
            fs::write(save, &suspended).unwrap();
            fs::write(tape, flight.recording().unwrap().encode().unwrap()).unwrap();
            fs::write(dir.join("mass"), mass.to_le_bytes()).unwrap();
            // An on-disk edit cannot replace a running process's catalogue.
            fs::copy(dir.join("changed.toml"), dir.join("parts.toml")).unwrap();
            assert_eq!(Part::FriendshipCommand.spec().dry, 950.);
            assert_eq!(flight.snapshot().unwrap(), suspended);
            fs::write(next, next_tick(flight)).unwrap();
        }
        "changed" => {
            assert_eq!(Part::FriendshipCommand.spec().dry, 951.);
            let old = f64::from_le_bytes(fs::read(dir.join("mass")).unwrap().try_into().unwrap());
            assert!((mass - old - 1.).abs() < 1e-8);
            assert!(matches!(
                Session::from_snapshot(&fs::read(save).unwrap()),
                Err(Error::Model)
            ));
            assert!(matches!(
                Recording::decode(&fs::read(tape).unwrap()),
                Err(Error::Model)
            ));
        }
        "restore" => {
            let bytes = fs::read(save).unwrap();
            let replay = Recording::decode(&fs::read(tape).unwrap())
                .unwrap()
                .resume()
                .unwrap();
            let expected = fs::read(next).unwrap();
            for restored in [Session::from_snapshot(&bytes).unwrap(), replay] {
                assert_eq!(restored.snapshot().unwrap(), bytes);
                assert_eq!(next_tick(restored), expected);
            }
        }
        _ => panic!("unknown child mode"),
    }
}

#[test]
fn physical_manifest_restart() {
    // Each child gets its own immutable catalogue at the same file path.
    if let Ok(mode) = env::var("ASTRAL_TEST_PHYSICAL_RESTART_MODE") {
        let dir = PathBuf::from(env::var_os("ASTRAL_TEST_PHYSICAL_RESTART_DIR").unwrap());
        return check_flight(&dir, &mode);
    }
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = env::temp_dir().join(format!("astral-physical-restart-{}-{stamp}", process::id()));
    fs::create_dir(&path).unwrap();
    let dir = Scratch(path);
    let manifest = dir.0.join("parts.toml");
    let stock = include_str!("../content/parts.toml");
    assert_eq!(stock.matches("dry = 950").count(), 1);
    fs::write(&manifest, stock).unwrap();
    fs::write(
        dir.0.join("changed.toml"),
        stock.replacen("dry = 950", "dry = 951", 1),
    )
    .unwrap();
    for mode in ["save", "changed", "restore"] {
        if mode == "restore" {
            fs::write(&manifest, stock).unwrap();
        }
        let result = process::Command::new(env::current_exe().unwrap())
            .args(["--exact", "physical_manifest_restart", "--nocapture"])
            .env("ASTRAL_TEST_PHYSICAL_RESTART_MODE", mode)
            .env("ASTRAL_TEST_PHYSICAL_RESTART_DIR", &dir.0)
            .env("ASTRAL_STOCK_PARTS", &manifest)
            .env_remove("ASTRAL_KSP_PARTS")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{mode}: {}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }
    assert!(dir.0.join("next.kss").is_file());
}
