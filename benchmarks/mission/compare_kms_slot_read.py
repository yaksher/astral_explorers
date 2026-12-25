#!/usr/bin/env python3
"""Pair actual rotating KMS slot reads and valid saved-world restoration."""
import argparse
import csv
from pathlib import Path
import statistics
import subprocess
import tempfile

CASES = ("single", "pods128", "pods512", "pods2048")


def run(binary, output, cpu):
    command = [str(binary.resolve()), str(output)]
    if cpu is not None:
        command = ["taskset", "-c", str(cpu), *command]
    result = subprocess.run(command, capture_output=True, text=True, check=True)
    data = {}
    for line in result.stdout.splitlines():
        if line.startswith("kms_slot_read,"):
            _, label, *values = line.split(",")
            data[label] = tuple(map(int, values))
    expected = {f"{case}_{parity}_{op}" for case in CASES
                for parity in ("even", "odd") for op in ("storage", "restore")}
    if set(data) != expected:
        raise RuntimeError(result.stdout)
    return data


def exact(a, b):
    wanted = sorted([f"{case}.kss" for case in CASES] +
                    [f"{case}-{parity}-{slot}.kms" for case in CASES
                     for parity in ("even", "odd") for slot in (0, 1)])
    for out in (a, b):
        if sorted(path.name for path in out.iterdir()) != wanted:
            raise RuntimeError(f"Missing or extra KMS files: {out}")
    for name in wanted:
        if (a / name).read_bytes() != (b / name).read_bytes():
            raise RuntimeError(f"Different saved bytes: {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--pairs", type=int, default=5)
    parser.add_argument("--cpu", type=int)
    parser.add_argument("--csv", type=Path)
    args = parser.parse_args()
    if args.pairs < 2:
        parser.error("at least two paired blocks")
    rows = []
    for pair in range(args.pairs):
        with tempfile.TemporaryDirectory(prefix="astral-kms-read-pair-") as root:
            root = Path(root)
            order = [("baseline", args.baseline), ("candidate", args.candidate)]
            if pair % 2:
                order.reverse()
            for version, binary in order:
                for label, values in run(binary, root / version, args.cpu).items():
                    rows.append((pair, version, label, *values))
            exact(root / "baseline", root / "candidate")
    if args.csv:
        with args.csv.open("w", newline="") as file:
            writer = csv.writer(file, lineterminator="\n")
            writer.writerow(["pair", "version", "operation", "calls_per_batch",
                             "cpu_p50_ns", "cpu_p95_ns", "wall_p50_ns",
                             "wall_p95_ns"])
            writer.writerows(rows)
    print(f"{args.pairs} pairs: all 20 complete KSS/KMS files equal per pair")
    print("operation,base_cpu_p50,new_cpu_p50,base_cpu_p95,new_cpu_p95,"
          "base_wall_p50,new_wall_p50,base_wall_p95,new_wall_p95")
    for op in sorted({row[2] for row in rows}):
        versions = [[row[4:] for row in rows
                     if row[1] == version and row[2] == op]
                    for version in ("baseline", "candidate")]
        values = [statistics.median(row[i] for row in version)
                  for i in range(4) for version in versions]
        print(op, *values, sep=",")


if __name__ == "__main__":
    main()
