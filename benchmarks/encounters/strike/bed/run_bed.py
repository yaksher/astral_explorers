"""Export a private, test-only copy of the accepted-clock high-speed ground producer."""
from pathlib import Path
import argparse
import json
import os
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
sys.path.insert(0, str(ROOT / "benchmarks/encounters/high-speed/ground"))
import run as ground

def edit(file, *edits):
    text = file.read_text()
    for a, b in edits:
        if text.count(a) != 1:
            raise ValueError((file, a, text.count(a)))
        text = text.replace(a, b)
    file.write_text(text)

def export(folder, observed, patch=None):
    base = folder / "source"
    base.mkdir(parents=True)
    for entry in ["Cargo.lock", "Cargo.toml", "build.rs"]:
        shutil.copyfile(ROOT / entry, base / entry)
    for entry in ["content", "examples", "benchmarks", "native", "tests"]:
        (base / entry).symlink_to(ROOT / entry, target_is_directory=True)
    revision = os.environ.get("BED_SRC","745014cfc0dc218d7e23eb528278aedfe56a8138")
    if revision == "work":
        shutil.copytree(ROOT / "src", base / "src")
    else:
        archive = subprocess.check_output(["git","archive",revision,"src"],cwd=ROOT)
        subprocess.run(["tar","-xf","-"],input=archive,check=True,cwd=base)
    if patch:
        subprocess.run(["patch","-s","-p1"], input=patch.read_bytes(), cwd=base, check=True)
    edit(base / "src/ground/fast_ground.rs", ("    f.attitude.basis = rotation::Basis {", """
    let (speed, side, gap) = if let Ok(line) = std::env::var("BED_INPUT") {
        assert!(matches!(name, "ground-normal" | "ground-clear"));
        let values: Vec<f64> = line.split(',').map(|v| v.parse().unwrap()).collect();
        assert_eq!(values.len(), 3);
        (values[0], values[1], values[2])
    } else { (speed, side, gap) };
    if std::env::var_os("BED_TROUGH").is_some() {
        assert_eq!(name, "ground-normal");
        f.terrain.trough(f.body, up * f.body.radius() - lateral * 4., up * f.body.radius() + lateral * 4., 1.0, 0.15).unwrap();
    }
    f.attitude.basis = rotation::Basis {"""))
    with (base / "src/ground/fast_ground.rs").open("a") as private:
        private.write("\n"+(HERE/"rays.rs").read_text())
    edit(base / "src/ground/fast_ground.rs", ("            let start = run.sim.time;", """
            if tick==2 && std::env::var_os("BED_RESTORE").is_some() {
                let saved = bincode::serialize(&run).unwrap();
                run = bincode::deserialize(&saved).unwrap();
                assert_eq!(saved, bincode::serialize(&run).unwrap());
            }
            let start = run.sim.time;"""))
    if observed:
        from observe import instrument
        instrument(base, edit, ground)
        if os.environ.get("BED_SHADOW"):
            import shadow
            shadow.instrument(base, edit)
    return base

def build(folder, observed, patch):
    base = export(folder, observed, patch)
    env = dict(os.environ, CARGO_BUILD_JOBS="1", CARGO_INCREMENTAL="0",
               CARGO_PROFILE_TEST_DEBUG="0", CARGO_PROFILE_TEST_OPT_LEVEL=os.environ.get("BED_OPT", "0"),
               RUSTC_WRAPPER="", CARGO_TARGET_DIR=str(folder / "target"))
    command = ["cargo", "test", "--frozen", "--offline", "--no-default-features",
               "--lib", "--no-run", "--message-format=json-render-diagnostics"]
    report = subprocess.check_output(command, cwd=base, env=env, timeout=320)
    binary, = [msg["executable"] for msg in map(json.loads, report.splitlines())
               if msg.get("executable") and msg["profile"]["test"]]
    shutil.copy2(binary, folder / "flight-tests")

def capture(folder, out, case, vec=None):
    name = "ground-" + case
    path = out / name
    path.mkdir(parents=True)
    print(name, vec or "", flush=True)
    env = dict(os.environ, GROUND_CASE=name, GROUND_OUT=str(out), ASTRAL_PHYSICS_THREADS="1")
    env.pop("BED_INPUT", None)
    if vec:
        env["BED_INPUT"] = vec
    with (path / "test.log").open("xb") as log:
        subprocess.run([folder/"flight-tests", "flight::ground::fast_ground::fast_ground", "--exact",
                        "--nocapture", "--test-threads=1"], check=True, timeout=150,
                       env=env, cwd=folder / "source", stdout=log, stderr=subprocess.STDOUT)
    if not (path / "ticks.csv").is_file():
        raise ValueError("missing natural ticks")

if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("folder", type=Path)
    p.add_argument("--build", choices=("plain", "observed"))
    p.add_argument("--patch", type=Path)
    p.add_argument("--out", type=Path)
    p.add_argument("--case", action="append", choices=ground.CASES)
    p.add_argument("--vec")
    p.add_argument("--compare", type=Path)
    a = p.parse_args()
    if a.build:
        build(a.folder.resolve(), a.build == "observed", a.patch)
    if a.out:
        cases = a.case or ground.CASES
        for case in cases:
            capture(a.folder.resolve(), a.out.resolve(), case, a.vec)
        if a.compare:
            ground.parity(a.compare, a.out, cases)
