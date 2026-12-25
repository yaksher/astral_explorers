"""Long stock checks using child process CPU (including startup), not frame CPU."""
import argparse
import csv
import os
import re
import resource
import statistics
import subprocess

from compare import CASES

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("baseline")
p.add_argument("optimized")
p.add_argument("--cpu", default="3")
p.add_argument("--pairs", type=int, default=7)
p.add_argument("--raw", required=True)
a = p.parse_args()
if a.pairs < 3:
    p.error("provide at least three pairs")
executables = {"baseline": a.baseline, "opt": a.optimized}
with open(a.raw, "w", newline="", encoding="utf-8") as f:
    writer = csv.writer(f, lineterminator="\n")
    writer.writerow(("case", "pair", "variant", "user_seconds", "system_seconds"))
    for case in CASES:
        ends = set()
        stats = {}
        for i in range(1, a.pairs + 1):
            order = ("baseline", "opt") if i % 2 else ("opt", "baseline")
            for side in order:
                env = dict(os.environ, ASTRAL_EDITOR_FILTER_CASE=case, ASTRAL_EDITOR_FILTER_PROFILE="1")
                env.pop("ASTRAL_KSP_PARTS", None)
                before = resource.getrusage(resource.RUSAGE_CHILDREN)
                run = subprocess.run(
                    ["taskset", "-c", a.cpu, executables[side], "civilian_catalogue_filter_frames",
                     "--ignored", "--nocapture", "--test-threads=1"],
                    env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, check=True,
                )
                after = resource.getrusage(resource.RUSAGE_CHILDREN)
                user = after.ru_utime - before.ru_utime
                system = after.ru_stime - before.ru_stime
                stats[i, side] = user + system
                writer.writerow((case, i, side, f"{user:.6f}", f"{system:.6f}"))
                ends.add(re.search(r"filter-end,.*", run.stdout).group())
        if len(ends) != 1:
            raise ValueError(f"{case}: workload mismatch")
        b = [stats[i, "baseline"] for i in range(1, a.pairs + 1)]
        o = [stats[i, "opt"] for i in range(1, a.pairs + 1)]
        print(case, "median total CPU seconds", round(statistics.median(b), 6),
              round(statistics.median(o), 6), "paired ratio",
              round(statistics.median(y / x for x, y in zip(b, o)), 3))
