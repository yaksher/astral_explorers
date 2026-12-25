#!/usr/bin/env python3
"""Compare real saved-design encoding and library publication."""
import argparse
import csv
import os
from pathlib import Path
import statistics
import subprocess
import tempfile

CASES = ("stock", "center514", "radial128", "radial512", "radial2048")


def run(binary, output, cpu):
    command = [str(binary.resolve()), "profile_saved_design_write", "--ignored",
               "--nocapture", "--test-threads=1"]
    if cpu is not None:
        command = ["taskset", "-c", str(cpu), *command]
    env = dict(os.environ, ASTRAL_DESIGN_WRITE_OUT=str(output))
    result = subprocess.run(command, env=env, capture_output=True, text=True,
                            check=True)
    data = {}
    for line in result.stdout.splitlines():
        if "design_write," in line:
            label, *values = line.split("design_write,", 1)[1].split(",")
            data[label] = tuple(map(int, values))
    expected = {f"{case}_{op}" for case in CASES for op in ("encode", "save")}
    if set(data) != expected:
        raise RuntimeError(result.stdout)
    return data


def exact(a, b):
    wanted = sorted(f"{case}.craft" for case in CASES)
    for out in (a, b):
        if sorted(p.name for p in out.iterdir()) != wanted:
            raise RuntimeError(f"Missing or extra craft files: {out}")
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
        with tempfile.TemporaryDirectory(prefix="astral-design-io-") as root:
            root = Path(root)
            order = [("baseline", args.baseline), ("candidate", args.candidate)]
            if pair % 2:
                order.reverse()
            for version, binary in order:
                for label, data in run(binary, root / version, args.cpu).items():
                    rows.append((pair, version, label, *data))
            exact(root / "baseline", root / "candidate")
    if args.csv:
        with args.csv.open("w", newline="") as file:
            writer = csv.writer(file, lineterminator="\n")
            writer.writerow(["pair", "version", "operation", "calls_per_batch",
                             "cpu_p50_ns", "cpu_p95_ns", "wall_p50_ns",
                             "wall_p95_ns"])
            writer.writerows(rows)
    print(f"{args.pairs} pairs: five saved craft files byte-identical per pair")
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
