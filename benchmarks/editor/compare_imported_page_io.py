#!/usr/bin/env python3
"""Compare cold and changed-roster imported texture reads in release tests."""
import argparse
import csv
from pathlib import Path
import statistics
import subprocess


def run(binary, cpu):
    command = [str(binary.resolve()), "profile_imported_page_io", "--ignored",
               "--nocapture", "--test-threads=1"]
    if cpu is not None:
        command = ["taskset", "-c", str(cpu), *command]
    result = subprocess.run(command, capture_output=True, text=True, check=True)
    data = {}
    for line in result.stdout.splitlines():
        if "page_io," in line:
            label, *values = line.split("page_io,", 1)[1].split(",")
            data[label] = tuple(map(int, values))
    expected = {f"{count}_{mode}" for count in (1, 8, 32)
                for mode in ("cold", "changed")}
    if set(data) != expected:
        raise RuntimeError(result.stdout)
    return data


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
        order = [("baseline", args.baseline), ("candidate", args.candidate)]
        if pair % 2:
            order.reverse()
        for version, binary in order:
            data = run(binary, args.cpu)
            for op, values in data.items():
                rows.append((pair, version, op, *values))
    if args.csv:
        with args.csv.open("w", newline="") as file:
            writer = csv.writer(file, lineterminator="\n")
            writer.writerow(["pair", "version", "operation", "calls_per_batch",
                             "cpu_p50_ns", "cpu_p95_ns", "wall_p50_ns",
                             "wall_p95_ns"])
            writer.writerows(rows)
    print(f"{args.pairs} pairs passed all complete page-byte and layer checks")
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
