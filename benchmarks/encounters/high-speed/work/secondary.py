"""Matched checks for the high-speed fixtures, independent of the Saturn runs."""
import csv
from datetime import datetime, timezone
import os
from pathlib import Path
import subprocess
import sys

CASES = ["pair-head", "pair-glance", "pair-opposed", "pair-clear", "pair-slow",
         "tank-head", "tank-slow", "tank-clear", "ground-normal", "ground-oblique",
         "ground-earth-intact", "ground-clear", "ground-slow"]


def main(mode, folder, *bins):
    folder.mkdir(parents=True)
    trace = mode == "trace"
    ref = None
    repeats = 1 if trace else 5
    for block in range(1 if trace else 13):
        arms = list(zip(["stock", "cache"], bins, strict=True))
        if block % 2:
            arms.reverse()
        for arm, binary in arms:
            base = folder / f"{block:02}-{arm}"
            print(datetime.now(timezone.utc).isoformat(), base, flush=True)
            with base.with_suffix(".csv").open("xb") as f, base.with_suffix(".log").open("xb") as g:
                subprocess.run([binary, mode, str(repeats), *CASES], stdout=f, stderr=g,
                               env=dict(os.environ, ASTRAL_PHYSICS_THREADS="1"),
                               check=True, timeout=12)
            with base.with_suffix(".csv").open() as f:
                rows = list(csv.DictReader(f))
            for row in rows:
                row.pop("step_ns")
            expected = [(c, r, i) for c in CASES for r in range(repeats)
                        for i in range(3 if c == "ground-clear" else 4 if c.startswith("ground-") else 5)]
            if [(r["case"], int(r["run"]), int(r["tick"])) for r in rows] != expected:
                raise ValueError("missing or reordered steps")
            if ref is None:
                ref = rows
            elif ref != rows:
                raise ValueError(f"changed output in {base}")


if __name__ == "__main__":
    main(sys.argv[1], *map(Path, sys.argv[2:]))
