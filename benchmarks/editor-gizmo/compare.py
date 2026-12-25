"""Compare paired release civilian_gizmo_frames diagnostics."""
import argparse
import collections
import csv
import gzip
import math
import re
import statistics

CASES = (
    "stock-control", "vab-rotate-idle", "vab-rotate-hover",
    "hangar-rotate-hover", "vab-translate-hover", "vab-rotate-orbit",
)
SAMPLES = 360


def read(path):
    samples = collections.defaultdict(list)
    ends = {}
    with open(path, encoding="utf-8") as log:
        for line in log:
            m = re.search(r"gizmo,([\w-]+),(\d+),(\d+),(\d+)\s*$", line)
            if m:
                case, i, cpu, wall = m.groups()
                if case not in CASES or int(i) != len(samples[case]):
                    raise ValueError(f"{path}: unknown/unordered sample")
                samples[case].append((int(cpu), int(wall)))
            m = re.search(r"gizmo-end,([\w-]+),(\d+),(\d+),(\d+),([0-9a-f]+)\s*$", line)
            if m:
                case, n, count, mouse, digest = m.groups()
                if case in ends:
                    raise ValueError(f"{path}: duplicate case")
                ends[case] = (int(n), int(count), int(mouse), digest)
    if set(samples) != set(CASES) or set(ends) != set(CASES):
        raise ValueError(f"{path}: missing cases")
    if any(len(samples[k]) != SAMPLES or ends[k][0] != SAMPLES for k in CASES):
        raise ValueError(f"{path}: sample count mismatch")
    return samples, ends


def p95(rows):
    return sorted(rows)[math.ceil(0.95 * len(rows)) - 1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="+", help="alternating base and optimized pairs")
    parser.add_argument("--raw", help="optional compressed raw timing CSV")
    parser.add_argument("--ends", help="optional packet digest CSV")
    args = parser.parse_args()
    if len(args.logs) < 6 or len(args.logs) % 2:
        parser.error("provide at least three paired processes")
    runs = [read(p) for p in args.logs]
    if any(end != runs[0][1] for _, end in runs):
        raise ValueError("visible packet bits, work count or frame state differs")
    print("case,base_p50_ms,opt_p50_ms,base_p95_ms,opt_p95_ms,p50_speedup")
    for case in CASES:
        stats = []
        for variant in (0, 1):
            rows = [[c for c, _ in data[case]] for data, _ in runs[variant::2]]
            stats.append((
                statistics.median(statistics.median(row) for row in rows) / 1e6,
                statistics.median(p95(row) for row in rows) / 1e6,
            ))
        (b50, b95), (o50, o95) = stats
        print(f"{case},{b50:.5f},{o50:.5f},{b95:.5f},{o95:.5f},{b50/o50:.3f}")
    if args.raw:
        with gzip.open(args.raw, "wt", encoding="utf-8", newline="") as out:
            writer = csv.writer(out)
            writer.writerow(("variant", "pair", "case", "index", "cpu_ns", "wall_ns"))
            for i, (data, _) in enumerate(runs):
                for case in CASES:
                    for j, row in enumerate(data[case]):
                        writer.writerow(("base" if i % 2 == 0 else "opt", i // 2 + 1, case, j, *row))
    if args.ends:
        with open(args.ends, "w", encoding="utf-8", newline="") as out:
            writer = csv.writer(out, lineterminator="\n")
            writer.writerow(("variant", "pair", "case", "frames", "vertices", "pointer_frames", "digest"))
            for i, (_, ends) in enumerate(runs):
                for case in CASES:
                    writer.writerow(("base" if i % 2 == 0 else "opt", i // 2 + 1, case, *ends[case]))


if __name__ == "__main__":
    main()
