"""Capture deterministic traces or separate matched timings in a reserved window."""
from datetime import datetime, timezone
from pathlib import Path
from random import Random
import csv
import os
import subprocess
import sys

HERE = Path(__file__).resolve().parent
FAST = HERE.parents[1] / 'high-speed'
sys.path.insert(0, str(FAST / 'work'))
from paired import CASES
from secondary import CASES as SHORT

SMALL = [*SHORT, "ground-ridge"]
ARMS = ("stock", "trial")
SEED = 0x745014CF


def schedule(n):
    rng = Random(SEED + n)
    order = {}
    names = [*CASES, "small"]
    for name in names:
        starts = [0, 1] * (n // 2)
        rng.shuffle(starts)
        order[name] = [0] + starts
    for b in range(n + 1):
        rng.shuffle(names)
        for name in names:
            for arm in ARMS[::1 - 2 * order[name][b]]:
                yield b, name, arm


def command(root, name, threads, case, cold):
    little = case == "small"
    args = ([root / "fast_work", "trace" if cold else "time", "1" if cold else "2", *SMALL]
            if little else [root / "saturn_crash", *(["--trace"] if cold else []), *CASES[case]])
    with name.open("xb") as out, name.with_suffix(".log").open("xb") as err:
        subprocess.run(args, stdout=out, stderr=err, timeout=60 if cold else 20, check=True,
                       env=dict(os.environ, ASTRAL_PHYSICS_THREADS=str(threads)))
    with name.open() as f:
        rows = list(csv.DictReader(f))
    expected = (63 * (1 if cold else 2)) if little else int(CASES[case][-1])
    if len(rows) != expected or any(row.get("limited", "false") != "false" for row in rows):
        raise ValueError(name)
    if not cold:
        for row in rows:
            row.pop("step_ns" if little else "step_ms")
    return rows


def trace(root, binaries, arms, threads):
    root.mkdir(parents=True)
    ref = {}
    for arm in arms:
        for n in threads:
            for case in [*CASES, "small"]:
                name = root / f"{arm}-{n}-{case}.csv"
                print(name, flush=True)
                rows = command(binaries / arm, name, n, case, True)
                if ref.setdefault(case, rows) != rows:
                    raise ValueError(f"state or clock mismatch {name}")


def time(root, binaries, n):
    root.mkdir(parents=True)
    ref = {}
    with (root / "order.log").open("x") as order:
        for b, case, arm in schedule(n):
            stem = f"{b:02}-{case}-{arm}"
            print(datetime.now(timezone.utc).isoformat(), stem, file=order, flush=True)
            name = root / (stem + ".csv")
            rows = command(binaries / arm, name, 1 if case == "small" else 4, case, False)
            if ref.setdefault(case, rows) != rows:
                raise ValueError(f"clock or workload mismatch {name}")


if __name__ == "__main__":
    method, folder, binaries, *extra = sys.argv[1:]
    if method == "trace":
        trace(Path(folder), Path(binaries), extra or ARMS, (1, 4, 2, 5) if not extra else (4,))
    elif method in ("pilot", "confirm"):
        time(Path(folder), Path(binaries), 12 if method == "pilot" else 60)
    else:
        raise SystemExit("use trace, pilot or confirm")
