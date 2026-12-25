"""Compare fresh paired civilian_catalogue_frames diagnostic processes."""
import argparse
import collections
import csv
import gzip
import math
import re
import statistics

CASES = {"vab-rotation": 720, "vab-revisit": 360, "hangar-revisit": 360}


def read(path):
    series = collections.defaultdict(list)
    ends = {}
    with open(path, encoding="utf-8") as log:
        for line in log:
            m = re.search(r"catalogue,([\w-]+),(\d+),(\d+),(\d+),([01])\s*$", line)
            if m:
                case, i, c, w, updated = m.groups()
                if case not in CASES or int(i) != len(series[case]):
                    raise ValueError(f"{path}: unknown or unordered sample")
                series[case].append((int(c), int(w), int(updated)))
            m = re.search(r"catalogue-end,([\w-]+),(\d+),(\d+),([0-9a-f]+)\s*$", line)
            if m:
                case, n, changed, digest = m.groups()
                if case in ends:
                    raise ValueError(f"{path}: duplicate end")
                ends[case] = (int(n), int(changed), digest)
    if set(series) != set(CASES) or set(ends) != set(CASES):
        raise ValueError(f"{path}: missing cases")
    for case, n in CASES.items():
        if (
            len(series[case]) != n
            or ends[case][:2] != (n, sum(r[2] for r in series[case]))
        ):
            raise ValueError(f"{path}: incorrect sample/update counts for {case}")
    return series, ends


def p95(rows):
    return sorted(rows)[math.ceil(0.95 * len(rows)) - 1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="+", help="baseline/optimized pairs")
    parser.add_argument("--raw", help="optional compressed raw samples")
    parser.add_argument("--ends", help="optional per-run frame digests")
    args = parser.parse_args()
    if len(args.logs) < 6 or len(args.logs) % 2:
        parser.error("provide at least three paired runs")
    runs = [read(p) for p in args.logs]
    ref = runs[0][1]
    if any(ends != ref for _, ends in runs):
        raise ValueError("frame digest or workload changed")
    for case in CASES:
        pattern = [r[2] for r in runs[0][0][case]]
        if any([r[2] for r in data[case]] != pattern for data, _ in runs):
            raise ValueError(f"{case}: thumbnail update pattern changed")

    print("case,subset,base_p50_ms,opt_p50_ms,base_p95_ms,opt_p95_ms,p50_speedup")
    for case, n in CASES.items():
        windows = [("all", 0, n)] if n == 360 else [
            ("first_turn", 0, 360), ("second_turn", 360, 720)
        ]
        for label, lo, hi in windows:
            for updates_only in (False, True):
                stats = []
                for side in (0, 1):
                    all_runs = []
                    for data, _ in runs[side::2]:
                        rows = [c for c, _, u in data[case][lo:hi] if u or not updates_only]
                        all_runs.append(rows)
                    stats.append((
                        statistics.median(statistics.median(v) for v in all_runs) / 1e6,
                        statistics.median(p95(v) for v in all_runs) / 1e6,
                    ))
                (b50, b95), (o50, o95) = stats
                subset = label + ("_updated" if updates_only else "_all")
                print(f"{case},{subset},{b50:.5f},{o50:.5f},{b95:.5f},{o95:.5f},{b50/o50:.3f}")
    if args.raw:
        with gzip.open(args.raw, "wt", encoding="utf-8", newline="") as out:
            writer = csv.writer(out)
            writer.writerow(("variant", "pair", "case", "index", "cpu_ns", "wall_ns", "updated"))
            for i, (data, _) in enumerate(runs):
                for case in CASES:
                    for j, row in enumerate(data[case]):
                        writer.writerow(("base" if i % 2 == 0 else "opt", i // 2 + 1, case, j, *row))
    if args.ends:
        with open(args.ends, "w", encoding="utf-8", newline="") as out:
            writer = csv.writer(out, lineterminator="\n")
            writer.writerow(("variant", "pair", "case", "frames", "changed", "digest"))
            for i, (_, ends) in enumerate(runs):
                for case in CASES:
                    writer.writerow(("base" if i % 2 == 0 else "opt", i // 2 + 1, case, *ends[case]))


if __name__ == "__main__":
    main()
