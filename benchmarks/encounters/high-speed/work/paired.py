"""Balanced stock/cache release blocks. Run only with an idle host."""
import csv
import datetime
import os
from pathlib import Path
import subprocess
import sys

CASES = {"500": ["parked", "500", "181"], "250": ["parked", "250", "181"],
         "fly": ["fly", "120", "1200"]}
env = dict(os.environ, ASTRAL_PHYSICS_THREADS="4")


def run(binary, args, output):
    with output.open("xb") as out, output.with_suffix(".log").open("xb") as log:
        subprocess.run([binary, *args], stdout=out, stderr=log, timeout=15,
                       env=env, check=True)
    with output.open() as f:
        rows = list(csv.DictReader(f))
    if [int(r["tick"]) for r in rows] != list(range(int(args[-1]))):
        raise ValueError(f"incomplete tick sequence in {output}")
    return [{k: v for k, v in r.items() if k != "step_ms"} for r in rows]


def main(folder, stock, cache):
    folder.mkdir(parents=True)
    ref = {}
    for block in range(13):
        cases = list(CASES)
        start = block % 3
        for i, case in enumerate(cases[start:] + cases[:start]):
            arms = [("stock", stock), ("cache", cache)]
            if (block + i) % 2:
                arms.reverse()
            for arm, binary in arms:
                name = f"{block:02}-{case}-{arm}"
                print(datetime.datetime.now(datetime.timezone.utc).isoformat(), name, flush=True)
                rows = run(binary, CASES[case], folder / (name + ".csv"))
                if ref.setdefault(case, rows) != rows:
                    raise ValueError(f"changed work or output in {name}")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
