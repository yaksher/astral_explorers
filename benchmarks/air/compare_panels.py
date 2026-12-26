"""Compare two release panel_perf binaries on this checkout's identical craft.
Run from repository root. CPU time includes process startup and one warm batch.
"""
import argparse
import csv
import os
from pathlib import Path
import resource
import statistics
import subprocess
import sys

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("before", type=Path)
parser.add_argument("after", type=Path)
parser.add_argument("pairs", type=int, nargs="?", default=4)
parser.add_argument("--before-parts", type=Path, default=Path("content/parts.toml"))
parser.add_argument("--same-physics", action="store_true", help="require identical load sums")
parser.add_argument("--vary-layout", action="store_true", help="cycle four launch layouts in pairs")
options = parser.parse_args()
if options.pairs < 1:
    parser.error("at least one pair is required")
bins = [options.before.resolve(), options.after.resolve()]
env = dict(os.environ, ASTRAL_STOCK_PARTS=str(Path("content/parts.toml").resolve()))
env.pop("ASTRAL_KSP_PARTS", None)
envs = [dict(env, ASTRAL_STOCK_PARTS=str(options.before_parts.resolve())), env]
cases = {"Kestrel": [], "Survey": ["examples/survey-plane.craft"],
         "64-part": ["benchmarks/air/panel-stress.craft"]}
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(("pair", "craft", "build", "cpu_ns_per_sample", "median_batch_wall_ns_per_sample", "force_sum"))
reference = {}
for pair in range(options.pairs):
    if options.vary_layout:
        # Even a one-byte change in the launch arguments affected timings
        # on arm64 macOS. Pair each size with both orders of execution.
        for variables in envs:
            variables["PANEL_PERF_PADDING"] = "." * (16 * ((pair // 2) % 4))
    for name, args in cases.items():
        for side in ([0, 1] if pair % 2 == 0 else [1, 0]):
            before = resource.getrusage(resource.RUSAGE_CHILDREN)
            run = subprocess.run([bins[side], *args], env=envs[side], stdout=subprocess.PIPE, text=True, check=True)
            after = resource.getrusage(resource.RUSAGE_CHILDREN)
            elapsed = after.ru_utime - before.ru_utime + after.ru_stime - before.ru_stime
            rows = [s.split() for s in run.stdout.splitlines()]
            assert len(rows) == 21 and len({r[1] for r in rows}) == 1
            key = (name, None if options.same_physics else side)
            if reference.setdefault(key, rows[0][1]) != rows[0][1]:
                raise ValueError(f"Load sum changed for {name} in pair {pair + 1}")
            writer.writerow((pair+1, name, ("before", "after")[side],
                             round(elapsed*1e9/(22*16*1024), 2),
                             statistics.median(float(r[0]) for r in rows), rows[0][1]))
            sys.stdout.flush()
