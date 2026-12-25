"""Compare paired civilian_catalogue_filter_frames release diagnostics."""
import argparse
import collections
import csv
import gzip
import math
import re
import statistics

CASES = ("all", "all-deep", "category-deep", "tank-query", "survey-deep", "no-match")
SAMPLES = 360


def read(path, cases=CASES):
    rows = collections.defaultdict(list)
    ends = {}
    with open(path, encoding="utf-8") as log:
        for line in log:
            m = re.search(r"filter,([\w-]+),(\d+),(\d+),(\d+)\s*$", line)
            if m:
                case, i, cpu, wall = m.groups()
                if case not in cases or int(i) != len(rows[case]):
                    raise ValueError(f"{path}: unknown or unordered sample")
                rows[case].append((int(cpu), int(wall)))
            m = re.search(r"filter-end,([\w-]+),(\d+),(\d+),(\d+),([0-9a-f]+)\s*$", line)
            if m:
                case, size, n, changes, digest = m.groups()
                if case in ends:
                    raise ValueError(f"{path}: duplicate case")
                ends[case] = (int(size), int(n), int(changes), digest)
    if set(rows) != set(cases) or set(ends) != set(cases):
        raise ValueError(f"{path}: missing cases")
    if any(len(rows[c]) != SAMPLES or ends[c][1] != SAMPLES for c in cases):
        raise ValueError(f"{path}: unexpected sample count")
    return rows, ends


def p95(rows):
    return sorted(rows)[math.ceil(0.95 * len(rows)) - 1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="+", help="baseline/optimized fresh pairs")
    parser.add_argument("--raw", help="raw compressed sample CSV")
    parser.add_argument("--ends", help="per-run packet digests")
    parser.add_argument("--case", choices=CASES, help="compare single-case logs")
    args = parser.parse_args()
    cases = (args.case,) if args.case else CASES
    if len(args.logs) < 6 or len(args.logs) % 2:
        parser.error("provide at least three pairs")
    runs = [read(p, cases) for p in args.logs]
    if any(end != runs[0][1] for _, end in runs):
        raise ValueError("catalogue size, frame digest or update counts differ")
    print("case,base_p50_ms,opt_p50_ms,base_p95_ms,opt_p95_ms,p50_speedup")
    for case in cases:
        stats = []
        for side in (0, 1):
            all_rows = [[c for c, _ in rows[case]] for rows, _ in runs[side::2]]
            stats.append((
                statistics.median(statistics.median(r) for r in all_rows) / 1e6,
                statistics.median(p95(r) for r in all_rows) / 1e6,
            ))
        (b50, b95), (o50, o95) = stats
        print(f"{case},{b50:.5f},{o50:.5f},{b95:.5f},{o95:.5f},{b50/o50:.3f}")
    if args.raw:
        with gzip.open(args.raw, "wt", newline="", encoding="utf-8") as f:
            writer = csv.writer(f)
            writer.writerow(("variant", "pair", "case", "index", "cpu_ns", "wall_ns"))
            for i, (data, _) in enumerate(runs):
                for case in cases:
                    for j, row in enumerate(data[case]):
                        writer.writerow(("base" if i % 2 == 0 else "opt", i // 2 + 1, case, j, *row))
    if args.ends:
        with open(args.ends, "w", newline="", encoding="utf-8") as f:
            writer = csv.writer(f, lineterminator="\n")
            writer.writerow(("variant", "pair", "case", "parts", "frames", "thumbnail_updates", "digest"))
            for i, (_, ends) in enumerate(runs):
                for case in cases:
                    writer.writerow(("base" if i % 2 == 0 else "opt", i // 2 + 1, case, *ends[case]))


if __name__ == "__main__":
    main()
