"""Verify natural publications and both independent observers. No timing."""
import argparse
import csv
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
sys.path.insert(0, str(HERE.parent))
from ground import run as ground
from pair import probe, run as pair
from checks.deadline import export as interval

REV = "d42d14526582d995769c80b0a7044e46e505966b"


def same(a, b):
    if a.read_bytes() != b.read_bytes():
        raise ValueError(f"{a} differs from {b}")


def collect(out):
    os.environ.pop("FAST_TIME", None)
    tree = out / "plain-source"
    tree.mkdir(parents=True)
    files = "src Cargo.lock Cargo.toml build.rs content native examples tests".split()
    with subprocess.Popen(["git", "archive", REV, *files], stdout=subprocess.PIPE, cwd=ROOT) as p:
        subprocess.run(["tar", "-xf", "-"], stdin=p.stdout, cwd=tree, check=True)
        if p.wait():
            raise ValueError("export failed")
    (tree / "benchmarks").symlink_to(ROOT / "benchmarks", target_is_directory=True)
    binary = ground.build(tree, out / "plain-cache")
    for n in (1, 2, 4, 5):
        os.environ["ASTRAL_PHYSICS_THREADS"] = str(n)
        for case in pair.CASES:
            path = out / f"threads-{n}" / case
            path.mkdir(parents=True)
            with (path / "run.log").open("xb") as log:
                subprocess.run([binary, "flight::intercraft::fast_pair::export_fast_pair",
                                "--exact", "--ignored", "--nocapture", "--test-threads=1"],
                               env=dict(os.environ, FAST_PAIR=case, FAST_OUT=str(path)),
                               cwd=tree, stdout=log, stderr=subprocess.STDOUT, timeout=45, check=True)
            same(path / "steps.csv", out / "threads-1" / case / "steps.csv")
        g = out / "ground"
        dest = g / ("plain" if n == 1 else f"threads-{n}")
        ground.run(tree, out / "plain-cache", dest, ground.CASES)
        for p in (g / "plain").glob("ground-*/*"):
            if p.suffix in (".bin", ".csv"):
                same(p, dest / p.relative_to(g / "plain"))
    os.environ["ASTRAL_PHYSICS_THREADS"] = "1"
    probe.prepare(out / "pair-source")
    pair.run(Path(ground.build(out / "pair-source", out / "pair-cache")), out / "pair", pair.CASES, 45)
    for case in pair.CASES:
        same(out / "pair" / case / "steps.csv", out / "threads-1" / case / "steps.csv")
    ground.source(g / "source")
    ground.run(g / "source", out / "ground-cache", g / "observed", ground.CASES)
    ground.parity(g / "plain", g / "observed", ground.CASES)


def release(out):
    with (out.parent / "headless-artifacts.jsonl").open() as f:
        binary, = [Path(m["executable"]) for m in map(json.loads, f)
                   if m.get("executable") and m["profile"]["test"] and m["profile"]["opt_level"] == "3"]
    os.environ.pop("FAST_TIME", None)
    print(binary, sha256(binary.read_bytes()).hexdigest())
    for n in (1, 2, 4, 5):
        for case in [*pair.CASES, *("ground-" + c for c in ground.CASES)]:
            folder = out / f"release-{n}"
            path = folder / case
            path.mkdir(parents=True)
            env = dict(os.environ, ASTRAL_PHYSICS_THREADS=str(n))
            args = [binary, "--exact", "--nocapture", "--test-threads=1"]
            if case.startswith("ground-"):
                args += ["flight::ground::fast_ground::fast_ground"]
                env.update(GROUND_CASE=case, GROUND_OUT=str(folder))
                ref = out / "ground/plain" / case
                files = [ref / "ticks.csv", *ref.glob("*.bin")]
            else:
                args += ["--ignored", "flight::intercraft::fast_pair::export_fast_pair"]
                env.update(FAST_PAIR=case, FAST_OUT=str(path))
                files = [out / "threads-1" / case / "steps.csv"]
            with (path / "run.log").open("xb") as log:
                subprocess.run(args, env=env, cwd=ROOT, stdout=log,
                               stderr=subprocess.STDOUT, timeout=45, check=True)
            for p in files:
                same(p, path / p.name)
            print(n, case, len(files), "matched", flush=True)


def deadlines(out):
    interval.BASE = REV
    interval.export(argparse.Namespace(out=out / "interval", report=out / "audit",
                                       control=out / "pair", transient=None, cases=[]))
    verify(out)


def verify(out):
    def rows(p):
        with p.open() as f:
            # Mixed reports can have extra empty columns from the other scenario family.
            return [{k: v for k, v in row.items() if v != ""} for row in csv.DictReader(f)]

    checks = HERE.parent / "checks"
    for report, count in (("inputs", 96), ("summary", 22), ("targets", 190), ("witnesses", 89)):
        name = report + ".csv"
        expected = [r for r in rows(checks / "baseline" / name) if r["case"].startswith("ground-")]
        expected += rows(checks / "split-v2" / name)
        if len(expected) != count or rows(out / "audit" / name) != expected:
            raise ValueError(f"pair or ground {name} changed")
    with (checks / "deadline/links.csv").open() as f:
        for row in csv.DictReader(f):
            for name in ("bodies", "events", "path", "steps", "motion"):
                folder = "interval" if name == "motion" else "pair"
                path = out / folder / row["case"] / (name + ".csv")
                if name == "motion" and not row["motion_sha256"]:
                    if path.exists() or row["case"] not in {"pair-clear", "tank-clear", "tank-glance"}:
                        raise ValueError(f"unexpected motion: {path}")
                    continue
                if sha256(path.read_bytes()).hexdigest() != row[name + "_sha256"]:
                    raise ValueError(f"guard input mismatch: {path}")


if __name__ == "__main__":
    actions = {"collect": collect, "release": release, "deadlines": deadlines, "verify": verify}
    actions[sys.argv[1]](Path(sys.argv[2]).resolve())
