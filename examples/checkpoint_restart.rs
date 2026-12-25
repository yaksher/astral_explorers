//! T09 headless supervisor. A worker runs out of capacity between two
//! impacts. Restart from the last published record in a new process and
//! compare every subsequent motion record with an uninterrupted run.
use astral_explorers::{
    checkpoint::MotionStore,
    encounter::Piece,
    epoch::Epoch,
    flight::{
        Body, OrbitalState, Vec3,
        mechanism::{FrameKey, Mechanism, MotionError, Rigid},
    },
};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::Path,
    process::{Command, ExitCode, Stdio},
    time::{Duration, Instant},
};

const KEY: FrameKey = FrameKey { id: 9, revision: 1 };
const CONTINUATION: usize = 20;
const CAPACITY: u8 = 75;
const UNIT_MISMATCH: u8 = 65;
const WRONG_SCENE: u8 = 66;
const SUPERVISOR_EXIT: i32 = 76;

fn scene() -> Mechanism {
    let mut rig = Mechanism::default();
    let wall = rig.insert(Rigid::fixed(Vec3::X * 0.125));
    let slab = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.125, 2., 1.));
    // The two lanes strike the same wall 46 and 153 ms into the run.
    for (gap, y) in [(0.046, -1.), (0.153, 1.)] {
        let center = Vec3::new(-0.25 - gap, y, 0.);
        let ball = rig.insert(Rigid::sphere(center, 0.25, 2.).moving(Vec3::X, Vec3::Z));
        rig.collide([wall, ball], [slab, Piece::sphere(Vec3::ZERO, 0.25)], 0.);
    }
    rig
}

fn step(rig: &mut Mechanism, frame: &mut OrbitalState) {
    rig.step(0.01, Vec3::ZERO).unwrap();
    frame.epoch = frame.epoch.checked_add_nanos(10_000_000).unwrap();
    frame.position = frame.position + frame.velocity * 0.01;
}

fn worker(fail: bool) -> io::Result<ExitCode> {
    let mut rig = scene();
    let mut bytes = Vec::new();
    io::stdin().take(4096).read_to_end(&mut bytes)?;
    let mut frame = match rig.restore_motion(KEY, &bytes) {
        Ok(frame) => frame,
        Err(MotionError::Units) => return Ok(ExitCode::from(UNIT_MISMATCH)),
        Err(MotionError::WrongScene) => return Ok(ExitCode::from(WRONG_SCENE)),
        Err(e) => return Err(io::Error::other(format!("restore failed: {e:?}"))),
    };
    if fail {
        // Simulate a job that has advanced privately and cannot reserve
        // space to publish. Capacity overflow fails without allocating.
        step(&mut rig, &mut frame);
        bytes.try_reserve_exact(usize::MAX).unwrap_err();
        return Ok(ExitCode::from(CAPACITY));
    }

    let mut out = io::stdout().lock();
    out.write_all(&rig.save_motion(KEY, frame).unwrap())?;
    out.flush()?;
    for _ in 0..CONTINUATION {
        step(&mut rig, &mut frame);
        out.write_all(&rig.save_motion(KEY, frame).unwrap())?;
    }
    out.flush()?;
    Ok(ExitCode::SUCCESS)
}

// Input is exactly one checkpoint. The worker returns one fixed-size
// record at the restart instant, then one for every accepted step.
fn run(mode: &str, checkpoint: &[u8], expected: &[Vec<u8>], exit: i32) -> io::Result<Duration> {
    let start = Instant::now();
    let mut child = Command::new(env::current_exe()?)
        .arg(mode)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let result = (|| {
        child.stdin.take().unwrap().write_all(checkpoint)?;
        let mut stream = child.stdout.take().unwrap();
        let mut record = vec![0; checkpoint.len()];
        let mut first = Duration::ZERO;
        for (i, reference) in expected.iter().enumerate() {
            stream.read_exact(&mut record)?;
            if &record != reference {
                return Err(io::Error::other(format!("motion differs at step {i}")));
            }
            if i == 0 {
                first = start.elapsed();
            }
        }
        if stream.read(&mut [0])? != 0 {
            return Err(io::Error::other("unexpected worker output"));
        }
        Ok(first)
    })();
    let status = child.wait()?;
    if status.code() != Some(exit) {
        return Err(io::Error::other(format!(
            "worker {mode} exited with {status}"
        )));
    }
    result
}

fn initial_frame() -> OrbitalState {
    OrbitalState {
        primary: Body::Earth,
        epoch: Epoch::new(1_000_000_000_000, 875_000_000).unwrap(),
        position: Vec3::X * 150_000_000_000.,
        velocity: Vec3::X * 7500.,
    }
}

fn publish(dir: &Path) -> io::Result<ExitCode> {
    fs::create_dir(dir)?;
    let mut store = MotionStore::open(dir, KEY)?;
    let mut rig = scene();
    let mut frame = initial_frame();
    store.publish(&rig, frame)?;
    for _ in 0..10 {
        step(&mut rig, &mut frame);
    }
    store.publish(&rig, frame)?;
    // Exit with the store still locked and an unpublished step in memory.
    step(&mut rig, &mut frame);
    std::process::exit(SUPERVISOR_EXIT);
}

fn recover() -> io::Result<Vec<u8>> {
    let dir = env::temp_dir().join(format!("astral-explorers-restart-{}", std::process::id()));
    let status = Command::new(env::current_exe()?)
        .arg("--publish")
        .arg(&dir)
        .status()?;
    if status.code() != Some(SUPERVISOR_EXIT) {
        return Err(io::Error::other(format!("supervisor exited with {status}")));
    }
    let mut rig = scene();
    let (generation, frame) = MotionStore::open(&dir, KEY)?.restore(&mut rig)?;
    assert_eq!(generation, 2);
    fs::remove_dir_all(dir)?;
    Ok(rig.save_motion(KEY, frame).unwrap())
}

fn main() -> io::Result<ExitCode> {
    match env::args().nth(1).as_deref() {
        Some("--publish") => {
            let dir = env::args_os().nth(2).ok_or(io::ErrorKind::InvalidInput)?;
            return publish(Path::new(&dir));
        }
        Some("--restore") => return worker(false),
        Some("--fail-reservation") => return worker(true),
        Some(_) => return Err(io::Error::other("run without arguments")),
        None => (),
    }

    let saved = recover()?;
    let mut rig = scene();
    let mut frame = initial_frame();
    for _ in 0..10 {
        step(&mut rig, &mut frame);
    }
    assert_eq!(saved, rig.save_motion(KEY, frame).unwrap());
    // Serialize the same recovered motion against another immutable
    // frame revision. Only the key changes, never the state or length.
    let stale = rig
        .save_motion(
            FrameKey {
                revision: KEY.revision + 1,
                ..KEY
            },
            frame,
        )
        .unwrap();
    assert_eq!(stale.len(), saved.len());
    assert_ne!(stale, saved);
    let epoch = frame.epoch;
    assert_eq!(rig.impact_cursor(), 1);
    let mut expected = vec![saved.clone()];
    for i in 1..=CONTINUATION {
        step(&mut rig, &mut frame);
        assert_eq!(rig.impact_cursor(), if i < 6 { 1 } else { 2 });
        expected.push(rig.save_motion(KEY, frame).unwrap());
    }

    // The supervisor retains the previous good record on all failures.
    let mut wrong_units = saved.clone();
    let units = b"m |kg|s |rad";
    let pos = wrong_units
        .windows(units.len())
        .position(|x| x == units)
        .unwrap();
    wrong_units[pos..pos + 2].copy_from_slice(b"cm");
    run("--restore", &wrong_units, &[], UNIT_MISMATCH.into())?;
    run("--restore", &stale, &[], WRONG_SCENE.into())?;
    run("--fail-reservation", &saved, &[], CAPACITY.into())?;
    let first = run("--restore", &saved, &expected, 0)?;
    let (s, ns) = epoch.parts();
    println!(
        "disk_generation=2 checkpoint_bytes={} epoch_s={s}.{ns:09} cursor=1 final_cursor={} steps={CONTINUATION}",
        saved.len(),
        rig.impact_cursor()
    );
    println!(
        "units=rejected stale_revision=WrongScene capacity=refused restart=identical first_correct_us={}",
        first.as_micros()
    );
    Ok(ExitCode::SUCCESS)
}
