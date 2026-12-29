"""Require exact cold process parity for all release arms and worker counts."""
import csv
import os
from pathlib import Path
import subprocess
import sys

from paired import CASES
from secondary import CASES as SMALL


def check(root, arms):
    ref = {}
    for arm in arms:
        for workers in (1, 4):
            for name, args in [*CASES.items(), ("small", SMALL)]:
                command = ([root / arm / "fast_work", "trace", "1", *args] if name == "small"
                           else [root / arm / "saturn_crash", "--trace", *args])
                path = root / f"{arm}-{workers}-{name}.csv"
                with path.open("xb") as f, path.with_suffix(".log").open("xb") as g:
                    subprocess.run(command, check=True, stdout=f, stderr=g, timeout=80,
                                   env=dict(os.environ, ASTRAL_PHYSICS_THREADS=str(workers)))
                data = path.read_bytes()
                expected = 59 if name == "small" else int(args[-1])
                if (len(list(csv.DictReader(data.decode().splitlines()))) != expected
                        or data != ref.setdefault(name, data)):
                    raise ValueError(path)


if __name__ == "__main__":
    check(Path(sys.argv[1]), sys.argv[2:] or ("stock", "cache", "patch", "both"))
