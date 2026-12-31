"""Build the private observer from the recorded game source and pin it under the shared lock."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
BASE = "e786fb056daa8ca78d78e76975ad0bc963f1855e"
WORK = REPO / "dist/14-spin-entry"
if not __debug__:
    raise RuntimeError("Assertions required")


def pin():
    root = Path.cwd()
    out = Path(os.environ["SPIN_RUN"])
    items = [json.loads(line) for line in (out / "build.jsonl").read_text().splitlines()]
    [artifact] = [a for a in items if a.get("executable") and a["target"]["name"] == "astral_explorers"]
    assert not artifact["fresh"] and Path(artifact["manifest_path"]).parent == root
    assert Path(artifact["target"]["src_path"]) == root / "src/lib.rs"
    binary = Path(artifact["executable"])
    assert binary.is_relative_to(Path(os.environ["CARGO_TARGET_DIR"]))
    assert b"src/observer.rs" in binary.read_bytes()
    shutil.copy2(binary, out / "tests")
    with (out / "pins.txt").open("w") as f:
        print(BASE, root, file=f)
        files = ("observer.rs", "replay.rs", "intercraft.rs", "compression.rs",
                 "structure.rs", "transient.rs", "fleet.rs", "fleet_fixture.rs")
        for p in [out / "tests", *(root / "src" / n for n in files), root / "build.rs"]:
            print(hashlib.sha256(p.read_bytes()).hexdigest(), p.name, file=f)


def isolated(root, out):
    removed = ("ASTRAL_", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR")
    env = {k: v for k, v in os.environ.items() if not k.startswith(removed)}
    env.setdefault("CARGO_HOME", str(Path.home() / ".cargo"))
    env.setdefault("RUSTUP_HOME", str(Path.home() / ".rustup"))
    for key in ("HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "TMPDIR"):
        (root / key).mkdir()
        env[key] = str(root / key)
    env.update(RUSTC_WRAPPER="", SPIN_RUN=str(out), ASTRAL_STOCK_PARTS=str(REPO / "content/parts.toml"))
    return env


def instrument(src):
    def replace(name, old, new):
        path = src / name
        text = path.read_text()
        assert text.count(old) == 1, old
        path.write_text(text.replace(old, new))

    replace('fleet.rs', 'mod workload;', 'pub(super) mod workload;')
    replace('fleet_fixture.rs', 'fn closing_pair(', 'pub(in crate::flight) fn closing_pair(')

    def craft(old, new):
        replace('intercraft.rs', old, new)

    craft('pub(super) struct Constraint {', '#[derive(Clone)] pub(super) struct Constraint {')
    begin = 'fn resolve(&mut self, world: &mut Flight, dt: f64, sustained: bool) {'
    craft(begin, begin + '\nspin_entry::resolve(self, world, dt, sustained);')
    craft('if self.start_compression(world) {', 'spin_entry::prepared(&self.contacts, world); if self.start_compression(world) {')
    craft('ship.strike(hit);', 'spin_entry::deliver(id, &hit); ship.strike(hit);')
    craft('add(self.slot, impulse);', 'add(self.slot, impulse); spin_entry::transmitted(source);')
    handoff = 'world.last_collision.as_mut().unwrap().dissipated += pulse.stored;'
    craft(handoff, 'spin_entry::handoff(); ' + handoff)
    # Observe the accepted world only, including the last step of a command.
    comment = '// The old ray ends at a fracture, including cuts accepted'
    craft(comment, 'spin_entry::sample(world); ' + comment)
    with (src / 'intercraft.rs').open('a') as f:
        f.write('\n#[cfg(test)] #[path = "observer.rs"] mod spin_entry;\n')

    def pressure(old, new):
        replace('compression.rs', old, new)

    # This one guard is the entire behavioral difference. In particular, retain
    # both the per-step clearance test in face() and can_sweep_rebound().
    guard = 'a.spin.len() > ENTRY_SPIN || b.spin.len() > ENTRY_SPIN'
    pressure(f'if {guard} {{', f'if ({guard}) && !spin_entry::bypass() {{')
    clear = 'let clear = pulse.advance('
    pressure(clear, 'spin_entry::clearance(); ' + clear)
    attempt = 'if !pulse.advance(&mut trial, end, &plan, self.reserved.is_some())'
    pressure(attempt, 'spin_entry::attempt(); ' + attempt)
    swap = 'std::mem::swap(world, trial.as_mut());'
    pressure(swap, swap + '''
            spin_entry::accepted(world, h, plan.normal_force, plan.loss, std::array::from_fn(|i| {
                let v = &plan.loads[i];
                let b = trial.collider(i).basis;
                let force = b.local(v.force);
                (v.force, v.arm.cross(v.force) + v.couple, v.slot, force,
                    v.local_arm.cross(force) + b.local(v.couple))
            }));
''')

    # Pass diagnostics through the accepted Stress value. Rejected frame
    # substeps and discarded ship snapshots never enter the pulse totals.
    replace('structure.rs', 'pub struct Stress {', """pub struct Stress {
        #[serde(skip)] pub(crate) spin_clip: usize,
        #[serde(skip)] pub(crate) spin_j: Vec3,
        #[serde(skip)] pub(crate) spin_m: Vec3,""")

    def pulse(old, new):
        replace('transient.rs', old, new)

    mark = 'let mut work = projected_work(tail, v, a, h, fraction);'
    pulse(mark, mark + ' let mut observed_scale = 1.;')
    same = 'if step.same_branch(h, x, v, &base, a) {'
    pulse(same, same + ' observed_scale = scale;')
    mark = 'let unit = projected_work(tail, v, a, h, fraction);'
    pulse(mark, mark + ' observed_scale = scale;')
    pulse('work = accepted;', 'work = accepted; observed_scale = interval.0;')
    pulse('stress.pulse_work += work;', """stress.pulse_work += work;
        if let Some(p) = tail.first() {
            stress.spin_clip += usize::from(observed_scale < 1.);
            stress.spin_j = stress.spin_j + p.force * (fraction * observed_scale);
            stress.spin_m = stress.spin_m + p.torque * (fraction * observed_scale);
        }""")


def build(out):
    common = sp.check_output(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"], cwd=REPO, text=True).strip()
    target = Path(common).parent / "target"
    assert Path(os.environ["CARGO_TARGET_DIR"]) == target
    sp.run(["git", "diff", "--exit-code", BASE, "--", "content", "native", "examples"], cwd=REPO, check=True)
    with TemporaryDirectory(dir=WORK) as tmp:
        root = Path(tmp)
        env = isolated(root, out)
        with sp.Popen(["git", "archive", BASE, "src", "Cargo.toml", "Cargo.lock", "build.rs"], cwd=REPO, stdout=sp.PIPE) as archive:
            sp.run(["tar", "-xf", "-"], stdin=archive.stdout, cwd=root, check=True)
            assert archive.wait() == 0
        for name in ("content", "examples", "native", "benchmarks", "tests"):
            (root / name).symlink_to(REPO / name, target_is_directory=True)
        shutil.copyfile(HERE / "observer.rs", root / "src/observer.rs")
        shutil.copyfile(HERE / "replay.rs", root / "src/replay.rs")
        instrument(root / "src")
        commands = """
touch build.rs src/lib.rs src/observer.rs src/replay.rs src/structure.rs src/transient.rs src/intercraft.rs src/compression.rs src/fleet.rs src/fleet_fixture.rs
cargo test --no-default-features --frozen --lib --no-run --message-format=json > "$SPIN_RUN/build.jsonl" ||
  { grep compiler-message "$SPIN_RUN/build.jsonl"; exit 1; }
python3 -B "$SCRIPT" pin
"""
        sp.run(["/usr/bin/lockf", "-k", str(target / "astral-flight-round.lock"), "sh", "-eu", "-c", commands],
               cwd=root, env=dict(env, SCRIPT=str(Path(__file__).resolve())), check=True)


def exercise(out, binary, hz=120, match=False):
    with TemporaryDirectory(dir=WORK) as tmp:
        env = isolated(Path(tmp), out)
        env["SPIN_HZ"] = str(hz)
        env.pop("SPIN_MATCH", None)
        if match:
            env["SPIN_MATCH"] = "1"
        with (out / "controls.log").open("x") as log:
            sp.run([binary, "--test-threads=1", "--nocapture", "t04_branching_frames_keep_pressure",
                    "t04_rebound_sweep_retries", "contact_pulses_cannot_spend_more"],
                   cwd=REPO, env=env, stdout=log, stderr=sp.STDOUT, check=True)
        assert "3 passed" in (out / "controls.log").read_text()
        with (out / "events.log").open("x") as log:
            sp.run([binary, "spin_entry::paired_cutoff", "--test-threads=1", "--nocapture"],
                   cwd=REPO, env=env, stdout=log, stderr=sp.STDOUT, check=True)
        assert "1 passed" in (out / "events.log").read_text()


if __name__ == "__main__":
    if sys.argv[1:] == ["pin"]:
        pin()
    else:
        action, name, *rates = sys.argv[1:]
        WORK.mkdir(parents=True, exist_ok=True)
        (WORK / ".gitignore").write_text("*\n")
        out = (WORK / name).resolve()
        assert out.parent == WORK
        if action == "build":
            out.mkdir()
            build(out)
        elif action == "exercise":
            binary = out / "tests"
            pin_hash = (out / "pins.txt").read_text().splitlines()[1].split()[0]
            assert hashlib.sha256(binary.read_bytes()).hexdigest() == pin_hash
            for rate in rates or (120, 15360, 30720, 61440, 122880, 245760):
                hz = int(rate)
                path = out / str(hz)
                path.mkdir()
                exercise(path, binary, hz, hz in (15360, 30720))
        else:
            raise SystemExit("Use build NAME or exercise NAME [Hz ...]")
