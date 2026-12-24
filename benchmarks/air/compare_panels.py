"""Compare two release panel_perf binaries on this checkout's identical craft.
Usage (Linux/macOS): python3 benchmarks/air/compare_panels.py BEFORE AFTER [PAIRS] > timings.csv
Run from repository root. CPU time includes process startup and one warm batch.
"""
import csv
import os
from pathlib import Path
import resource
import statistics
import subprocess
import sys

if len(sys.argv) not in (3, 4):
    sys.exit(__doc__)
bins = list(map(lambda p: str(Path(p).resolve()), sys.argv[1:3]))
env = dict(os.environ, ASTRAL_STOCK_PARTS=str(Path("content/parts.toml").resolve()))
env.pop("ASTRAL_KSP_PARTS", None)
cases = {"Kestrel": [], "Survey": ["examples/survey-plane.craft"],
         "64-part": ["benchmarks/air/panel-stress.craft"]}
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(("pair", "craft", "build", "cpu_ns_per_sample", "median_batch_wall_ns_per_sample", "force_sum"))
pairs = int(sys.argv[3]) if len(sys.argv) == 4 else 4
for pair in range(pairs):
    for name, args in cases.items():
        for side in ([0, 1] if pair % 2 == 0 else [1, 0]):
            before = resource.getrusage(resource.RUSAGE_CHILDREN)
            run = subprocess.run([bins[side], *args], env=env, stdout=subprocess.PIPE, text=True, check=True)
            after = resource.getrusage(resource.RUSAGE_CHILDREN)
            elapsed = after.ru_utime - before.ru_utime + after.ru_stime - before.ru_stime
            rows = [s.split() for s in run.stdout.splitlines()]
            assert len(rows) == 21 and len({r[1] for r in rows}) == 1
            writer.writerow((pair+1, name, ("before", "after")[side],
                             round(elapsed*1e9/(22*16*1024), 2),
                             statistics.median(float(r[0]) for r in rows), rows[0][1]))
            sys.stdout.flush()
