"""Collect and compare paired tilted-cap contact timings."""
import argparse
import csv
import filecmp
import gzip
import math
import os
from pathlib import Path
from random import Random
from statistics import median
import subprocess
import sys


SIDES = ("before", "after")
OFFSETS = (0, 20, 80, 100, 120, 200, 400)
COMMAND = ("tilted_caps_timing", "--ignored", "--nocapture", "--test-threads=1")
HEADER = ("pair", "first", "side", "case", "offset_mm", "steps", "peak_n",
          "impulse_x", "impulse_z", "loss_j", "samples_ns")
PERCENTILES = (50, 95, 99)


def check_pair_count(pairs):
    if pairs < 2 or pairs % 2:
        raise ValueError("expected a positive even number of pairs")


def order(first):
    return SIDES if first == "before" else SIDES[::-1]


def collect(path, binaries, pairs):
    check_pair_count(pairs)
    before, after = (exe.resolve(strict=True) for exe in binaries)
    if filecmp.cmp(before, after, shallow=False):
        raise ValueError("identical executables")
    executables = dict(zip(SIDES, (before, after)))
    env = {key: value for key, value in os.environ.items() if not key.startswith("ASTRAL_")}
    firsts = list(SIDES) * (pairs // 2)
    Random(20261226).shuffle(firsts)
    with gzip.open(path, "xt", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(HEADER)
        for pair, first in enumerate(firsts, 1):
            for side in order(first):
                result = subprocess.run([executables[side], *COMMAND], capture_output=True,
                                        env=env, text=True)
                if result.returncode:
                    raise ValueError(f"pair {pair} {side} failed\n{result.stdout}{result.stderr}")
                rows = [line.split(",") for line in result.stderr.splitlines()
                        if line.startswith("cap,")]
                if len(rows) != len(OFFSETS):
                    raise ValueError(f"pair {pair} {side}: expected {len(OFFSETS)} cap cases")
                writer.writerows((pair, first, side, *row) for row in rows)
            stream.flush()


def percentile(ordered, p):
    return ordered[math.ceil(len(ordered) * p / 100) - 1]


def load(stream, pairs):
    check_pair_count(pairs)
    rows = csv.reader(stream, strict=True)
    if tuple(next(rows, ())) != HEADER:
        raise ValueError("unexpected paired CSV header")
    runs, physical = {}, {}
    before_first = 0
    row = next(rows, None)
    for pair in range(1, pairs + 1):
        if row is None or len(row) < 2 or row[1] not in SIDES:
            raise ValueError(f"pair {pair}: missing pair or invalid first side")
        first = row[1]
        before_first += first == "before"
        for side in order(first):
            for offset in OFFSETS:
                prefix = [str(pair), first, side, "cap", str(offset)]
                context = f"line {rows.line_num}, pair {pair} {side}, offset {offset} mm"
                if row is None or len(row) != len(HEADER) or row[:len(prefix)] != prefix:
                    raise ValueError(f"{context}: missing or out-of-order case")
                try:
                    steps = int(row[5])
                    metrics = tuple(map(float, row[6:-1]))
                    times = sorted(map(int, row[-1].split()))
                except ValueError as error:
                    raise ValueError(f"{context}: invalid physical metrics or samples") from error
                peak, normal, lateral, loss = metrics
                if (steps <= 0 or not all(map(math.isfinite, metrics))
                        or peak <= 0 or normal <= 0 or lateral >= 0 or loss <= 0):
                    raise ValueError(f"{context}: invalid physical metrics")
                if len(times) != 101 or times[0] <= 0:
                    raise ValueError(f"{context}: expected 101 positive timing samples")
                identity = (steps, *metrics)
                if physical.setdefault((side, offset), identity) != identity:
                    raise ValueError(f"{context}: physical metrics changed within this build")
                runs[pair, side, offset] = [percentile(times, p) for p in PERCENTILES]
                row = next(rows, None)
    if row is not None:
        raise ValueError(f"unexpected data after {pairs} pairs")
    if before_first != pairs // 2:
        raise ValueError("expected balanced build order")
    return runs, physical


def report(runs, physical, pairs, stream):
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(("offset_mm", "pairs", "stat", "before_steps", "after_steps",
                     "before_ns", "after_ns", "paired_change_pct", "ci_low_pct", "ci_high_pct"))
    rng = Random(733)
    for offset in OFFSETS:
        steps = [physical[side, offset][0] for side in SIDES]
        for i, p in enumerate(PERCENTILES):
            before, after = ([runs[pair, side, offset][i] for pair in range(1, pairs + 1)] for side in SIDES)
            changes = [100 * (b / a - 1) for a, b in zip(before, after)]
            # Resample process pairs to retain correlation within each run.
            boot = sorted(median(rng.choices(changes, k=pairs)) for _ in range(10_000))
            writer.writerow((offset, pairs, f"p{p}", *steps, median(before), median(after),
                             *(f"{x:+.2f}" for x in (median(changes), percentile(boot, 2.5),
                                                      percentile(boot, 97.5)))))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("series", type=Path, help="paired gzip CSV archive")
    parser.add_argument("--pairs", type=int, default=30, help="even number of process pairs")
    parser.add_argument("--collect", type=Path, nargs=2, metavar=("BEFORE", "AFTER"))
    args = parser.parse_args()
    try:
        if args.collect:
            collect(args.series, args.collect, args.pairs)
        with gzip.open(args.series, "rt", encoding="utf-8", newline="") as stream:
            runs, physical = load(stream, args.pairs)
        report(runs, physical, args.pairs, sys.stdout)
    except (OSError, EOFError, ValueError, csv.Error) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
