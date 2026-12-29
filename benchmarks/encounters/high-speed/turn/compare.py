"""Compare clean release executables in fresh processes. Time only in an exclusive slot."""
import argparse
import csv
import hashlib
import os
from pathlib import Path
import random
import subprocess

from record import CASES as INPUTS

CASES = {name: INPUTS[name] for name in ("500", "250", "fly", "normal", "oblique", "ridge")}
ARMS = ("stock", "trial")


def execute(binary, destination, case, trace):
    flags = ["--trace"] if trace else []
    with destination.open("xb") as out, destination.with_suffix(".log").open("xb") as err:
        subprocess.run([binary, *flags, *CASES[case].split()],
                       env=dict(os.environ, ASTRAL_PHYSICS_THREADS="1"),
                       stdout=out, stderr=err, check=True, timeout=35)
    with destination.open() as stream:
        rows = list(csv.DictReader(stream))
        assert [int(r["tick"]) for r in rows] == list(range(int(CASES[case].split()[-1])))
    if not trace:
        for r in rows:
            del r["step_ms"]
    return rows


def run(root, out, blocks, trace, seed):
    if blocks < 2 or blocks % 2:
        raise ValueError("use a positive even number of blocks for balanced order")
    arms = {name: root / name / "saturn_crash" for name in ARMS}
    hashes = {name: hashlib.sha256(exe.read_bytes()).hexdigest() for name, exe in arms.items()}
    if len(set(hashes.values())) != len(ARMS):
        raise ValueError("stock and trial executables are identical")
    if not trace:
        with (root / "check/builds.csv").open() as stream:
            checked = {r["arm"]: r["sha256"] for r in csv.DictReader(stream)}
        if checked != hashes:
            raise ValueError("rerun trace checks on these exact executables")
    out.mkdir(parents=True)
    rng = random.Random(seed)
    orders = {}
    for case in CASES:
        orders[case] = [i % 2 for i in range(blocks)]
        rng.shuffle(orders[case])
    with (out / "order.csv").open("w") as f:
        f.write("case,block,first\n")
        for block in range(blocks):
            cases = list(CASES)
            rng.shuffle(cases)
            for case in cases:
                order = ARMS[::-1] if orders[case][block] else ARMS
                print(block, case, *order, flush=True)
                print(case, block, order[0], sep=",", file=f, flush=True)
                compare = None
                for name in order:
                    dest = out / f"{case}-{block}-{name}.csv"
                    rows = execute(arms[name], dest, case, trace)
                    if compare is not None:
                        assert compare == rows, (case, block, name)
                    if trace:
                        assert dest.read_bytes() == (root / "probe/all" / f"{case}.trace").read_bytes()
                    compare = rows
    with (out / "builds.csv").open("w") as f:
        f.write("arm,sha256\n")
        for name, digest in hashes.items():
            print(name, digest, sep=",", file=f)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("root", type=Path)
    p.add_argument("directory", type=Path)
    p.add_argument("--blocks", type=int, default=2)
    p.add_argument("--timing", action="store_true")
    p.add_argument("--seed", type=int, default=230867)
    args = p.parse_args()
    run(args.root.resolve(), args.directory.resolve(), args.blocks, not args.timing, args.seed)
