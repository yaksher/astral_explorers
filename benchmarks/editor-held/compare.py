"""Compare fresh paired civilian_large_held_frames release diagnostics."""
import argparse
import collections
import csv
import gzip
import math
import re
import statistics

CASES = (
    "vab-stock-held", "vab-48-held", "vab-192-held",
    "hangar-192-held", "vab-512-held",
)
SAMPLES = 180


def read(path):
    rows = collections.defaultdict(list)
    end = {}
    with open(path, encoding="utf-8") as log:
        for line in log:
            m = re.search(r"sample,([\w-]+),(\d+),(\d+),(\d+)\s*$", line)
            if m:
                case, i, cpu, wall = m.groups()
                if case not in CASES or int(i) != len(rows[case]):
                    raise ValueError(f"{path}: unknown or unordered sample")
                rows[case].append((int(cpu), int(wall)))
            m = re.search(r"end,([\w-]+),(\d+),(\d+),(\d+),(\d+),([0-9a-f]+)\s*$", line)
            if m:
                case, *values = m.groups()
                if case in end:
                    raise ValueError(f"{path}: duplicate end")
                end[case] = tuple(values)
    if set(rows) != set(CASES) or set(end) != set(CASES):
        raise ValueError(f"{path}: missing scenario")
    if any(len(rows[case]) != SAMPLES for case in CASES):
        raise ValueError(f"{path}: wrong frame count")
    return rows, end


def p95(values):
    return sorted(values)[math.ceil(0.95 * len(values)) - 1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="+", help="baseline/optimized pairs")
    parser.add_argument("--raw", help="compressed raw timing CSV")
    parser.add_argument("--ends", help="per-process exact callback digests")
    args = parser.parse_args()
    if len(args.logs) < 6 or len(args.logs) % 2:
        parser.error("provide at least three complete pairs")
    runs = [read(path) for path in args.logs]
    if any(end != runs[0][1] for _, end in runs):
        raise ValueError("frame state or work count differs")
    print("case,base_p50_ms,opt_p50_ms,base_p95_ms,opt_p95_ms,p50_speedup")
    for case in CASES:
        stats = []
        for side in (0, 1):
            rows = [[c for c, _ in data[case]] for data, _ in runs[side::2]]
            stats.append((
                statistics.median(statistics.median(v) for v in rows) / 1e6,
                statistics.median(p95(v) for v in rows) / 1e6,
            ))
        (b50, b95), (o50, o95) = stats
        print(f"{case},{b50:.5f},{o50:.5f},{b95:.5f},{o95:.5f},{b50/o50:.3f}")
    if args.raw:
        with gzip.open(args.raw, "wt", encoding="utf-8", newline="") as f:
            writer = csv.writer(f)
            writer.writerow(("variant", "pair", "case", "index", "cpu_ns", "wall_ns"))
            for i, (data, _) in enumerate(runs):
                for case in CASES:
                    for j, row in enumerate(data[case]):
                        writer.writerow(("base" if i % 2 == 0 else "opt", i // 2 + 1, case, j, *row))
    if args.ends:
        with open(args.ends, "w", encoding="utf-8", newline="") as f:
            writer = csv.writer(f, lineterminator="\n")
            writer.writerow(("variant", "pair", "case", "parts", "triangles", "model_revisions", "hit_frames", "frame_digest"))
            for i, (_, ends) in enumerate(runs):
                for case in CASES:
                    writer.writerow(("base" if i % 2 == 0 else "opt", i // 2 + 1, case, *ends[case]))


if __name__ == "__main__":
    main()
