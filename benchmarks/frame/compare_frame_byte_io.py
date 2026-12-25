#!/usr/bin/env python3
"""Pair exact KFR pixel-array codecs against the same captured frames."""
import argparse
import csv
from pathlib import Path
import statistics
import subprocess
import tempfile

CASES = ("stock", "parcel", "thumb8", "thumb32", "albedo8_thumb32")


def run(binary, stock, parcel, output, cpu):
    command = [str(binary.resolve()), str(stock.resolve()), str(parcel.resolve()),
               str(output)]
    if cpu is not None:
        command = ["taskset", "-c", str(cpu), *command]
    result = subprocess.run(command, capture_output=True, text=True, check=True)
    data = {}
    for line in result.stdout.splitlines():
        if line.startswith("frame_byte_io,"):
            _, label, *values = line.split(",")
            data[label] = tuple(map(int, values))
    expected = {f"{case}_{operation}" for case in CASES
                for operation in ("encode", "decode", "load")}
    if set(data) != expected:
        raise RuntimeError(result.stdout)
    return data


def exact(a, b):
    files = sorted(f"{case}.kfr" for case in CASES)
    for directory in (a, b):
        if sorted(path.name for path in directory.iterdir()) != files:
            raise RuntimeError(f"Missing or extra KFR files: {directory}")
    for name in files:
        if (a / name).read_bytes() != (b / name).read_bytes():
            raise RuntimeError(f"Different KFR bytes: {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("baseline", "candidate", "stock", "parcel"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--pairs", type=int, default=5)
    parser.add_argument("--cpu", type=int)
    parser.add_argument("--csv", type=Path)
    args = parser.parse_args()
    if args.pairs < 2:
        parser.error("at least two paired blocks")
    rows = []
    for pair in range(args.pairs):
        with tempfile.TemporaryDirectory(prefix="astral-frame-byte-") as directory:
            root = Path(directory)
            order = [("baseline", args.baseline), ("candidate", args.candidate)]
            if pair % 2:
                order.reverse()
            for version, binary in order:
                data = run(binary, args.stock, args.parcel, root / version, args.cpu)
                for op, values in data.items():
                    rows.append((pair, version, op, *values))
            exact(root / "baseline", root / "candidate")
    if args.csv:
        with args.csv.open("w", newline="") as file:
            writer = csv.writer(file, lineterminator="\n")
            writer.writerow(["pair", "version", "operation", "calls_per_batch",
                             "cpu_p50_ns", "cpu_p95_ns", "wall_p50_ns", "wall_p95_ns"])
            writer.writerows(rows)
    print(f"{args.pairs} pairs, five KFR files byte-identical in every pair")
    print("operation,base_cpu_p50,new_cpu_p50,base_cpu_p95,new_cpu_p95,"
          "base_wall_p50,new_wall_p50,base_wall_p95,new_wall_p95")
    for op in sorted({row[2] for row in rows}):
        versions = [[row[4:] for row in rows
                     if row[1] == version and row[2] == op]
                    for version in ("baseline", "candidate")]
        summary = [statistics.median(row[i] for row in version)
                   for i in range(4) for version in versions]
        print(op, *summary, sep=",")


if __name__ == "__main__":
    main()
