"""Capture unchanged and instrumented natural ticks in separate directories."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
CASES = "normal oblique ridge clear slow landing earth earth-intact".split()


def instrument(root):
    # These are private copies. Keep records in the trial object itself so
    # that the existing clone, accept and discard logic selects the trace.
    def edit(file, replacements):
        path = root / "src" / file
        s = path.read_text()
        for old, new in replacements:
            if s.count(old) != 1:
                raise ValueError(f"{path}: expected one instance of {old!r}")
            s = s.replace(old, new)
        path.write_text(s)

    field = "#[serde(skip)]\n    pub(in crate::flight) probe: ground::fast_ground::Trail,\n"
    edit("flight.rs", [
        ("pub struct Flight {\n", "pub struct Flight {\n    " + field),
        ("vehicle_fields!(\n    time,", "vehicle_fields!(\n    probe,\n    time,"),
        ("let mut flight = Self {\n", "let mut flight = Self {\n            probe: Vec::new(),\n"),
        ("self.contact_step(elapsed, applied, high_energy);", """
            let incoming = ground::fast_ground::pilot(self, elapsed, high_energy);
            self.contact_step(elapsed, applied, high_energy);
            ground::fast_ground::after_pilot(self, incoming);"""),
        ("self.advance_vehicle(end, warp_band);", """self.advance_vehicle(end, warp_band);
                ground::fast_ground::world(self, "accepted");"""),
        ("let excavated = self.resolve_earthworks();", """
            ground::fast_ground::world(self, "accepted");
            let excavated = self.resolve_earthworks();
            if excavated { ground::fast_ground::world(self, "edit"); }"""),
    ])
    edit("debris.rs", [
        ("pub struct Debris {\n", "pub struct Debris {\n    " + field),
        ("reuse_clone!(Debris {\n", "reuse_clone!(Debris {\n    probe,\n"),
        ("let mut piece = Self {\n", "let mut piece = Self {\n            probe: Vec::new(),\n"),
        ("let settled = self.contact(&mut arc, dt, terrain, applied, measured);", """
            let incoming = ground::fast_ground::loose(self, arc, terrain, dt);
            let settled = self.contact(&mut arc, dt, terrain, applied, measured);
            ground::fast_ground::after_loose(self, incoming, arc, terrain);"""),
    ])
    edit("intercraft.rs", [
        ("            world.commit_piece_cuts();\n            // If an event", """
            ground::fast_ground::world(world, "accepted");
            world.commit_piece_cuts();
            ground::fast_ground::world(world, "accepted");
            // If an event"""),
        ("self.resolve(world, world.time - start, t >= dt);", """
                                ground::fast_ground::world(world, "pair-in");
                                self.resolve(world, world.time - start, t >= dt);
                                ground::fast_ground::world(world, "pair-out");"""),
    ])
    edit("ground/fast_ground.rs", [
        ("use super::*;", 'use super::*;\n#[path = "capture.rs"] mod capture;\npub(in crate::flight) use capture::*;'),
        ("for tick in 1..=steps {", """
        let mut output = Observer::new(path.as_ref().unwrap(), name, site, &mut run.sim);
        for tick in 1..=steps {"""),
        ("let stopped = run.tick();", """
            let backup = run.sim.clone();
            let stopped = run.tick();
            output.publish(&mut run.sim, backup, tick);"""),
        ("let f = &run.sim;\n        if name", "output.finish();\n        let f = &run.sim;\n        if name"),
    ])
    shutil.copyfile(HERE / "capture.rs", root / "src/ground/capture.rs")


def source(directory):
    directory.mkdir(parents=True)
    for entry in ["Cargo.lock", "Cargo.toml", "build.rs"]:
        shutil.copyfile(ROOT / entry, directory / entry)
    for entry in ["content", "examples", "benchmarks", "native", "tests"]:
        (directory / entry).symlink_to(ROOT / entry, target_is_directory=True)
    shutil.copytree(ROOT / "src", directory / "src")
    instrument(directory)


def build(root, target):
    env = dict(os.environ, CARGO_BUILD_JOBS="1", CARGO_INCREMENTAL="0",
               CARGO_PROFILE_TEST_DEBUG="0", CARGO_PROFILE_TEST_OPT_LEVEL="0",
               RUSTC_WRAPPER="", CARGO_TARGET_DIR=str(target))
    command = ["cargo", "test", "--frozen", "--offline", "--no-default-features",
               "--lib", "--no-run", "--message-format=json-render-diagnostics"]
    report = subprocess.check_output(command, cwd=root, env=env, timeout=240)
    binary, = [msg["executable"] for msg in map(json.loads, report.splitlines())
               if msg.get("executable") and msg["profile"]["test"]]
    return binary


def run(root, target, out, cases):
    binary = build(root, target)
    for case in cases:
        name = "ground-" + case
        print(f"{out.name} {name}", flush=True)
        path = out / name
        path.mkdir(parents=True)
        with (path / "test.log").open("wb") as log:
            subprocess.run([binary, "flight::ground::fast_ground::fast_ground", "--exact",
                            "--nocapture", "--test-threads=1"], check=True, timeout=45,
                           env=dict(os.environ, GROUND_CASE=name, GROUND_OUT=str(out)),
                           cwd=root, stdout=log, stderr=subprocess.STDOUT)
        if not (path / "ticks.csv").is_file():
            raise ValueError("missing natural ticks")


def parity(base, traced, cases):
    for case in cases:
        name = "ground-" + case
        for file in ["path.csv", "pairs.csv", "events.csv"]:
            if not (traced / name / file).is_file():
                raise ValueError(f"missing observer file {file}")
        count = {"landing": 120, "clear": 3}.get(case, 4)
        files = [base / name / f"tick-{i + 1}.bin" for i in range(count)]
        files.append(base / name / "ticks.csv")
        for item in files:
            if item.read_bytes() != (traced / name / item.name).read_bytes():
                raise ValueError(f"observer changed {item}")
        print(f"{name}: {len(files) - 1} identical checkpoints", flush=True)


if __name__ == "__main__":
    args = argparse.ArgumentParser()
    args.add_argument("--out", type=Path, default=ROOT / "target/fast-ground/run")
    args.add_argument("--case", choices=CASES, action="append")
    opts = args.parse_args()
    out = opts.out.resolve()
    cases = opts.case or CASES
    out.mkdir(parents=True)
    cache = ROOT / "target/fast-ground-build"
    run(ROOT, cache, out / "plain", cases)
    source(out / "source")
    run(out / "source", cache, out / "observed", cases)
    parity(out / "plain", out / "observed", cases)
