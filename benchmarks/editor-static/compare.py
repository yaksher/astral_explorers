"""Compare paired release civilian_static_assembly_frames diagnostics."""
import argparse
import collections
import csv
import gzip
import math
import re
import statistics

CASES = (
    "stock", "hangar-stock", "small-parked", "parked-stack",
    "parked-orbit", "many-parked", "braced-parked", "large-mass",
)
SAMPLES = 360


def read(path, cases=CASES):
    samples = collections.defaultdict(list)
    ends = {}
    with open(path, encoding="utf-8") as log:
        for line in log:
            m = re.search(r"static,([\w-]+),(\d+),(\d+),(\d+)\s*$", line)
            if m:
                case, index, cpu, wall = m.groups()
                if case not in cases or int(index) != len(samples[case]):
                    raise ValueError(f"{path}: unordered or unknown sample")
                samples[case].append((int(cpu), int(wall)))
            m = re.search(r"static-end,([\w-]+),(\d+),(\d+),(\d+),(\d+),([0-9a-f]+)\s*$", line)
            if m:
                case, active, parked, n, rev, digest = m.groups()
                if case in ends:
                    raise ValueError(f"{path}: duplicate end")
                ends[case] = (int(active), int(parked), int(n), int(rev), digest)
    if set(samples) != set(cases) or set(ends) != set(cases):
        raise ValueError(f"{path}: missing cases")
    if any(len(samples[c]) != SAMPLES or ends[c][2] != SAMPLES for c in cases):
        raise ValueError(f"{path}: wrong sample count")
    return samples, ends


def p95(rows):
    return sorted(rows)[math.ceil(0.95 * len(rows)) - 1]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("logs", nargs="+", help="alternating baseline and optimized logs")
    p.add_argument("--case", choices=CASES, help="compare single-case logs")
    p.add_argument("--raw", help="compressed timing CSV")
    p.add_argument("--ends", help="per-run exact digest CSV")
    a = p.parse_args()
    cases = (a.case,) if a.case else CASES
    if len(a.logs) < 6 or len(a.logs) % 2:
        p.error("provide at least three pairs")
    runs = [read(path, cases) for path in a.logs]
    if any(ends != runs[0][1] for _, ends in runs):
        raise ValueError("mesh/packet digest or static revision changed")
    print("case,base_p50_ms,opt_p50_ms,base_p95_ms,opt_p95_ms,p50_speedup")
    for case in cases:
        stats = []
        for side in (0, 1):
            series = [[c for c, _ in samples[case]] for samples, _ in runs[side::2]]
            stats.append((
                statistics.median(statistics.median(s) for s in series) / 1e6,
                statistics.median(p95(s) for s in series) / 1e6,
            ))
        (b50, b95), (o50, o95) = stats
        print(f"{case},{b50:.5f},{o50:.5f},{b95:.5f},{o95:.5f},{b50/o50:.3f}")
    if a.raw:
        with gzip.open(a.raw, "wt", encoding="utf-8", newline="") as out:
            w = csv.writer(out)
            w.writerow(("variant", "pair", "case", "index", "cpu_ns", "wall_ns"))
            for i, (samples, _) in enumerate(runs):
                for case in cases:
                    for j, row in enumerate(samples[case]):
                        w.writerow(("base" if i % 2 == 0 else "opt", i // 2 + 1, case, j, *row))
    if a.ends:
        with open(a.ends, "w", encoding="utf-8", newline="") as out:
            w = csv.writer(out, lineterminator="\n")
            w.writerow(("variant", "pair", "case", "active", "parked", "frames", "revision", "digest"))
            for i, (_, ends) in enumerate(runs):
                for case in cases:
                    w.writerow(("base" if i % 2 == 0 else "opt", i // 2 + 1, case, *ends[case]))


if __name__ == "__main__":
    main()
