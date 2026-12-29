"""Run from the checkout root. Reserve a quiet slot before using 'clock'."""
import argparse
import csv
import hashlib
import os
from pathlib import Path
import random
import subprocess

PRIMARY = {"500": ("parked", 500, 181), "250": ("parked", 250, 181), "fly": ("fly", 120, 1200)}
EXTRA = {"ring": 360, "tear": 360, "small8": 5, "stack8": 5, "smallpair8": 5}
ARMS = ("stock", "reuse")
SEED = 37123


def command(root, arm, program, args, dest):
    src = root / arm
    env = dict(os.environ, ASTRAL_PHYSICS_THREADS="4", ASTRAL_KSP_PARTS="",
               ASTRAL_STOCK_PARTS=str(src / "content/parts.toml"))
    binary = src / "target/release/examples" / program
    with dest.open("xb") as stdout, dest.with_suffix(".log").open("xb") as stderr:
        subprocess.run([binary, *map(str, args)], stdout=stdout, stderr=stderr,
                       check=True, timeout=30, env=env)


def records(path, count):
    with path.open() as src:
        rows = list(csv.DictReader(src))
    if len(rows) != count or [int(r.get("tick", r.get("step"))) for r in rows] != list(range(count)):
        raise ValueError(f"incomplete output {path}")
    return rows


def equal(a, b, context):
    if a != b:
        raise ValueError(f"mismatch at {context}: {a} / {b}")


def compared(paths):
    subprocess.run(["cmp", *paths], check=True)
    with paths[0].open("rb") as stream:
        return paths[0].stat().st_size, hashlib.file_digest(stream, "sha256").hexdigest()


def cases():
    for name, (_, _, n) in PRIMARY.items():
        yield name, n, 60
    for name, n in EXTRA.items():
        yield name, n, 60
        if name.endswith("8"):
            yield name, n * 2, 120


def observe(root, out):
    with (out / "streams.csv").open("x") as log:
        print("case,hz,steps,payload_bytes,sha256", file=log)
        for arm in ARMS:
            command(root, arm, "clone_allocations", [out / f"{arm}.bin"], out / f"{arm}.csv")
        size, sha = compared([out / f"{arm}.bin" for arm in ARMS])
        print(f"control,0,180,{size},{sha}", file=log)
        for name, n, hz in cases():
            key = f"{name}-{hz}"
            results = []
            for arm in ARMS:
                dst = out / f"{arm}-{key}.csv"
                command(root, arm, "copy_observe", [name, n, hz, dst.with_suffix(".bin")], dst)
                rows = records(dst, n)
                if name in PRIMARY:
                    for repeat in range(2):
                        trace = out / f"{arm}-{key}-trace{repeat}.csv"
                        command(root, arm, "saturn_crash", ["--trace", *PRIMARY[name]], trace)
                        for r, t in zip(rows, records(trace, n), strict=True):
                            equal(r["digest"], t["state"], (arm, key, r["step"], "trace"))
                results.append(rows)
            for a, b in zip(*results, strict=True):
                for field in a:
                    if not field.endswith(("_calls", "_bytes")):
                        equal(a[field], b[field], (key, a["step"], field))
            size, sha = compared([out / f"{arm}-{key}.bin" for arm in ARMS])
            print(f"{name},{hz},{n},{size},{sha}", file=log, flush=True)
            print(key, size, *[sum(int(row["step_calls"]) for row in rows)
                               for rows in results], flush=True)


def schedule():
    rng = random.Random(SEED)
    # Independently balance first position within every primary case.
    orders = {}
    for name in PRIMARY:
        orders[name] = [ARMS, ARMS[::-1]] * 6
        rng.shuffle(orders[name])
    for block in range(12):
        for name in rng.sample(list(PRIMARY), k=3):
            yield block, name, PRIMARY[name][2], 60, orders[name][block]
    for name, n, hz in cases():
        if name not in PRIMARY:
            first = rng.choice((ARMS, ARMS[::-1]))
            for block, arms in enumerate((first, first[::-1])):
                yield block, name, n, hz, arms


def clock(root, out):
    # Each command is a new process. Save every row, including tick zero.
    for block, name, n, hz, arms in schedule():
        key = f"{block:02}-{name}-{hz}"
        for arm in arms:
            dest = out / f"{key}-{arm}.csv"
            if name in PRIMARY:
                command(root, arm, "saturn_crash", PRIMARY[name], dest)
            else:
                command(root, arm, "copy_clock", [name, n, hz], dest)
        print(key, arms[0], flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["observe", "clock"])
    parser.add_argument("src", type=Path)
    parser.add_argument("out", type=Path)
    a = parser.parse_args()
    a.out.mkdir()
    (observe if a.action == "observe" else clock)(a.src.resolve(), a.out.resolve())
