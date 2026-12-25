"""Compare fresh paired civilian_assembly_frames diagnostic processes."""
import argparse
import collections
import gzip
import math
import re
import statistics

SAMPLES = 180
CASES = (
    "vab-stock-idle",
    "vab-stock-pick",
    "hangar-stock-pick",
    "vab-catalogue-hover",
    "vab-192-pick",
    "hangar-192-pick",
    "vab-512-pick",
    "vab-48-held",
)


def read(path, cases=CASES):
    samples = collections.defaultdict(list)
    ends = {}
    for line in open(path, encoding="utf-8"):
        # The Rust test harness can prefix the first printed sample.
        match = re.search(r"sample,([\w-]+),(\d+),(\d+),(\d+)\s*$", line)
        if match:
            case, index, cpu, wall = match.groups()
            if case not in cases or int(index) != len(samples[case]):
                raise ValueError(f"{path}: unordered or unknown sample: {line.strip()}")
            samples[case].append((int(cpu), int(wall)))
        match = re.search(r"end,([\w-]+),(\d+),(\d+),(\d+),(\d+),([0-9a-f]+)\s*$", line)
        if match:
            case, *values = match.groups()
            if case in ends:
                raise ValueError(f"{path}: duplicate end {case}")
            ends[case] = tuple(values)
    if set(samples) != set(cases) or set(ends) != set(cases):
        raise ValueError(f"{path}: missing cases")
    for case, rows in samples.items():
        if len(rows) != SAMPLES:
            raise ValueError(f"{path}: {case}: expected {SAMPLES} samples")
    return samples, ends


def percentile(rows, p):
    return sorted(rows)[math.ceil(len(rows) * p) - 1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="+", help="alternating baseline and optimized logs")
    parser.add_argument("--raw", help="optional compressed per-frame archive")
    parser.add_argument("--case", choices=CASES, help="compare single-case diagnostic logs")
    args = parser.parse_args()
    cases = (args.case,) if args.case else CASES
    if len(args.logs) < 6 or len(args.logs) % 2:
        parser.error("provide at least three baseline/optimized pairs")
    runs = [read(path, cases) for path in args.logs]
    reference = runs[0][1]
    if any(ends != reference for _, ends in runs):
        raise ValueError("frame digest or workload counts changed between runs")
    print("case,base_p50_ms,opt_p50_ms,base_p95_ms,opt_p95_ms,p50_speedup")
    for case in cases:
        summary = []
        for variant in (0, 1):
            series = [rows[case] for rows, _ in runs[variant::2]]
            summary.append((
                statistics.median(statistics.median(c for c, _ in s) for s in series) / 1e6,
                statistics.median(percentile([c for c, _ in s], 0.95) for s in series) / 1e6,
            ))
        (b50, b95), (o50, o95) = summary
        print(f"{case},{b50:.5f},{o50:.5f},{b95:.5f},{o95:.5f},{b50/o50:.3f}")
    if args.raw:
        with gzip.open(args.raw, "wt", encoding="utf-8") as out:
            out.write("variant,pair,case,index,cpu_ns,wall_ns\n")
            for i, (rows, _) in enumerate(runs):
                for case in cases:
                    for j, (c, w) in enumerate(rows[case]):
                        out.write(f"{'base' if i%2==0 else 'opt'},{i//2+1},{case},{j},{c},{w}\n")


if __name__ == "__main__":
    main()
