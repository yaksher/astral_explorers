#!/usr/bin/env python3
"""Compare two release lib-test executables built with support_cpu_profile.

Both builds must contain the same benchmark harness. The first is the
pre-optimization production implementation; the second is the candidate.
Each pair reverses order and captures the same exact serialized files.
Thread-CPU data are collected by the Rust harness; wall times are reported
separately. Set --cpu when sched_setaffinity is available.
"""
import argparse
import csv
import os
from pathlib import Path
import statistics
import subprocess
import tempfile


def run(binary, path, cpu, test):
    env = dict(os.environ, ASTRAL_SUPPORT_BENCH_OUT=str(path))
    command = [
        str(binary.resolve()),
        test,
        "--ignored",
        "--nocapture",
        "--test-threads=1",
    ]
    if cpu is not None:
        command = ["taskset", "-c", str(cpu), *command]
    result = subprocess.run(command, env=env, capture_output=True, text=True, check=True)
    data = {}
    for line in result.stdout.splitlines():
        if line.startswith("support_cpu,"):
            _, name, count, *times = line.split(",")
            data[name] = (int(count), *map(int, times))
    if not data:
        raise RuntimeError(result.stdout)
    return data


def exact(left, right, test):
    if test == "support_cpu_profile":
        names = ["track.bin", "short.kmr", "long.kmr", "0.kms", "1.kms"]
    else:
        names = ["track.bin", "long.kmr", "large.kmr"]
        names += [f"{family}-{slot}.kms"
                  for family in ["track", "long", "large", "large_io"]
                  for slot in [0, 1]]
    if sorted(names) != sorted(p.name for p in left.iterdir()) or (
            sorted(names) != sorted(p.name for p in right.iterdir())):
        raise RuntimeError("Serialized output file sets differ")
    for name in names:
        if (left / name).read_bytes() != (right / name).read_bytes():
            raise RuntimeError(f"Serialized bytes differ: {name}")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("baseline", type=Path)
    p.add_argument("candidate", type=Path)
    p.add_argument("--pairs", type=int, default=5)
    p.add_argument("--cpu", type=int)
    p.add_argument("--test", choices=["support_cpu_profile", "checkpoint_io_profile"],
                   default="support_cpu_profile")
    p.add_argument("--csv", type=Path)
    args = p.parse_args()
    if args.pairs < 2:
        p.error("at least two paired blocks")
    results = []
    with tempfile.TemporaryDirectory(prefix="astral-support-") as root:
        root = Path(root)
        for pair in range(args.pairs):
            outputs = {}
            order = [("baseline", args.baseline), ("candidate", args.candidate)]
            if pair % 2:
                order.reverse()
            for name, binary in order:
                dest = root / f"{pair}-{name}"
                outputs[name] = run(binary, dest, args.cpu, args.test)
                for op, (count, *times) in outputs[name].items():
                    results.append((pair, name, op, count, *times))
            exact(root / f"{pair}-baseline", root / f"{pair}-candidate", args.test)
            if outputs["baseline"].keys() != outputs["candidate"].keys():
                raise RuntimeError("Support workloads differ")
    header = ["pair", "version", "operation", "batch_count", "cpu_p50_ns",
              "cpu_p95_ns", "wall_p50_ns", "wall_p95_ns"]
    if args.csv:
        with args.csv.open("w", newline="") as file:
            writer = csv.writer(file, lineterminator="\n")
            writer.writerow(header)
            writer.writerows(results)
    print(f"{args.pairs} exact serialized file pairs; median of block quantiles (ns)")
    print("operation,base_cpu_p50,new_cpu_p50,base_cpu_p95,new_cpu_p95,"
          "base_wall_p50,new_wall_p50,base_wall_p95,new_wall_p95")
    for op in sorted({row[2] for row in results}):
        by_version = [
            [row[4:] for row in results if row[1] == version and row[2] == op]
            for version in ["baseline", "candidate"]
        ]
        summary = [statistics.median(values) for i in range(4)
                   for values in ([row[i] for row in version] for version in by_version)]
        print(op, *summary, sep=",")


if __name__ == "__main__":
    main()
