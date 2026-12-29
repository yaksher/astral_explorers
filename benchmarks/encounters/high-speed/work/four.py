"""Four-arm independent trial. Use a Williams square to balance order."""
from datetime import datetime, timezone
from pathlib import Path
import csv
import os
import subprocess
import sys

from paired import CASES, run
from secondary import CASES as SMALL

ARMS = ["stock", "cache", "patch", "both"]


def launch(binary, path, case):
    if case != "small":
        return run(binary / "saturn_crash", CASES[case], path)
    # Two repeats per case in the longer four-arm trial.
    with path.open("xb") as f, path.with_suffix(".log").open("xb") as g:
        subprocess.run([binary / "fast_work", "time", "2", *SMALL], stdout=f, stderr=g,
                       env=dict(os.environ, ASTRAL_PHYSICS_THREADS="1"), check=True, timeout=12)
    with path.open() as f:
        rows = list(csv.DictReader(f))
    for row in rows:
        row.pop("step_ns")
    if len(rows) != 118 or any(r["limited"] != "false" for r in rows):
        raise ValueError(path)
    return rows


def main(folder, *bins):
    binaries = dict(zip(ARMS, bins, strict=True))
    folder.mkdir(parents=True)
    ref = {}
    for block in range(13):
        cases = [*CASES, "small"]
        for index, case in enumerate(cases[block % 4:] + cases[:block % 4]):
            for offset in [0, 1, 3, 2]:
                arm = ARMS[(block + offset) % len(ARMS)]
                stem = f"{block:02}-{case}-{arm}"
                print(datetime.now(timezone.utc).isoformat(), stem, flush=True)
                rows = launch(binaries[arm], folder / (stem + ".csv"), case)
                if ref.setdefault(case, rows) != rows:
                    raise ValueError(f"work or payload mismatch in {stem}")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
