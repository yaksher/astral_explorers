#!/usr/bin/env python3
"""Capture or report balanced paired fleet staging and publication timings."""

import argparse
import csv
from itertools import islice
import math
from pathlib import Path
import random
import subprocess
import sys
from typing import NamedTuple

from fleet_compare import SIDES, comparison, order, series


TEST = "flight::fleet::workload::fleet_staging_publication"
COMMAND = ("--ignored", "--nocapture", "--exact", TEST)
STEPS = (1, 2, 4)
FRAMES = range(110, 361)
KEYS = [(str(steps), str(frame)) for steps in STEPS for frame in FRAMES]
FIELDS = ("steps", "frame", "cpu_us", "wall_us", "hits", "pushes", "impulse_ns",
          "peak_spin_nms", "peak_linear_ns", "peak_angular_nms")
HEADER = ("pair", "first", "side", *FIELDS)
LIMITS_US = (1e6 / 60, 1e6 / 30)


class Sample(NamedTuple):
    cpu_us: float
    wall_us: float
    hits: int
    pushes: int
    impulse_ns: float
    peak_spin_nms: float
    peak_linear_ns: float
    peak_angular_nms: float


def validate(rows):
    if len(rows) != len(KEYS):
        raise ValueError(f"expected {len(KEYS)} staging frames, found {len(rows)}")
    run = {steps: [] for steps in STEPS}
    for row, (steps, frame) in zip(rows, KEYS):
        if len(row) != len(FIELDS) or tuple(row[:2]) != (steps, frame):
            raise ValueError(f"expected steps {steps}, frame {frame}: got {row}")
        label = f"steps {steps}, frame {frame}"
        try:
            sample = Sample(*map(float, row[2:4]), *map(int, row[4:6]), *map(float, row[6:]))
        except ValueError as error:
            raise ValueError(f"{label}: invalid timing or transfer field") from error
        if any(not math.isfinite(value) or value < 0 for value in (*sample[:2], *sample[4:])):
            raise ValueError(f"{label}: invalid timing or transfer field")
        if min(sample[:2]) <= 0 or min(sample.hits, sample.pushes) < 0:
            raise ValueError(f"{label}: invalid clock or count")
        if sample.peak_linear_ns >= 1e-7 or sample.peak_angular_nms >= 1e-6:
            raise ValueError(f"{label}: momentum residual outside tolerance")
        samples = run[int(steps)]
        if samples and any(a > b for a, b in zip(samples[-1][2:], sample[2:])):
            raise ValueError(f"{label}: cumulative transfer field decreased")
        samples.append(sample)
    for steps, samples in run.items():
        last = samples[-1]
        if last.pushes < steps * len(samples) or last.impulse_ns <= 1e4 or last.peak_spin_nms <= 1:
            raise ValueError(f"steps {steps}: insufficient sustained contact")
    reference = run[4][-1]
    if reference.hits or any(abs(run[k][-1].impulse_ns / reference.impulse_ns - 1) >= .001
                             for k in (1, 2)):
        raise ValueError("impulse or reference impact count outside staging tolerance")
    return run


def parse_log(output):
    lines = output.splitlines()
    header = ",".join(FIELDS)
    headers = [i + 1 for i, line in enumerate(lines) if line.strip().endswith(header)]
    if len(headers) != 1:
        raise ValueError("expected exactly one fleet staging header")
    if f"test {TEST} ... ok" not in lines or not any(
            line.startswith("test result: ok. 1 passed;") for line in lines):
        raise ValueError("expected exactly one successful fleet staging test")
    rows = [row for row in csv.reader(lines[headers[0]:], strict=True) if row and row[0].isdigit()]
    return rows, validate(rows)


def validate_repeat(references, side, pair, run):
    current = {steps: [sample[2:] for sample in run[steps]] for steps in STEPS}
    previous = references.setdefault(side, current)
    for steps in STEPS:
        for frame, (expected, actual) in enumerate(zip(previous[steps], current[steps]), FRAMES.start):
            if expected != actual:
                raise ValueError(f"pair {pair} {side}, steps {steps}, frame {frame}: transfer fields changed")


def capture(path, executables, pairs, seed):
    if pairs < 2 or pairs % 2:
        raise ValueError("pairs must be positive and even")
    firsts = list(SIDES) * (pairs // 2)
    random.Random(seed).shuffle(firsts)
    commands = {side: [str(Path(binary).resolve()), *COMMAND] for side, binary in zip(SIDES, executables)}
    references = {}
    with series(path, "xt") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(HEADER)
        for pair, first in enumerate(firsts, 1):
            print(f"staging pair {pair}/{pairs}, {first} first", file=sys.stderr, flush=True)
            matched = {}
            for side in order(first):
                result = subprocess.run(commands[side], stdout=subprocess.PIPE, text=True, check=True)
                rows, run = parse_log(result.stdout)
                validate_repeat(references, side, pair, run)
                matched[side] = rows
            for side, rows in matched.items():
                writer.writerows((pair, first, side, *row) for row in rows)
            stream.flush()


def load(stream):
    reader = csv.reader(stream, strict=True)
    if next(reader, None) != list(HEADER):
        raise ValueError("unexpected staging archive header")
    runs = {side: [] for side in SIDES}
    references = {}
    firsts = []
    row = next(reader, None)
    while row is not None:
        pair = len(firsts) + 1
        first = row[1] if len(row) > 1 else None
        if first not in SIDES:
            raise ValueError(f"pair {pair}: invalid first side")
        firsts.append(first)
        for side in order(first):
            block = [row, *islice(reader, len(KEYS) - 1)]
            if any(line is None or line[:3] != [str(pair), first, side] for line in block):
                raise ValueError(f"pair {pair} {side}: incomplete or unordered run")
            run = validate([line[3:] for line in block])
            validate_repeat(references, side, pair, run)
            runs[side].append(run)
            row = next(reader, None)
    if not firsts or firsts.count("before") != firsts.count("after"):
        raise ValueError("expected a positive even number of balanced pairs")
    return runs


def report(runs, out):
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(("steps", "clock", "pairs", "warm_frames", "stat", "before_us", "after_us",
                     "paired_change_pct", "ci_low_pct", "ci_high_pct",
                     "before_over_1_60s", "after_over_1_60s", "before_over_1_30s", "after_over_1_30s",
                     "before_max_warm_us", "after_max_warm_us", "before_max_all_us", "after_max_all_us"))
    for steps in STEPS:
        for clock in ("cpu", "wall"):
            blocks = {side: [[getattr(row, f"{clock}_us") for row in run[steps]] for run in runs[side]]
                      for side in SIDES}
            # Frame 110 includes the staging command. Retain it only in the all-frame maximum.
            warm = {side: [block[1:] for block in blocks[side]] for side in SIDES}
            pooled = {side: [value for block in warm[side] for value in block] for side in SIDES}
            misses = [sum(value > limit for value in pooled[side]) for limit in LIMITS_US for side in SIDES]
            max_warm = [f"{max(pooled[side]):.3f}" for side in SIDES]
            max_all = [f"{max(max(block) for block in blocks[side]):.3f}" for side in SIDES]
            for stat, p in (("p95", .95), ("p99", .99)):
                writer.writerow((steps, clock, len(blocks["before"]), len(pooled["before"]), stat,
                                 *comparison(warm, p), *misses, *max_warm, *max_all))


def report_transfers(runs, out):
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(("steps", "side", "frame", *FIELDS[4:], "changed_hit_frames", "changed_push_frames"))
    for steps in STEPS:
        before, after = (runs[side][0][steps] for side in SIDES)
        changes = (sum(a.hits != b.hits for a, b in zip(before, after)),
                   sum(a.pushes != b.pushes for a, b in zip(before, after)))
        for side, rows in zip(SIDES, (before, after)):
            for frame in (120, FRAMES.stop - 1):
                writer.writerow((steps, side, frame, *rows[frame - FRAMES.start][2:], *changes))


def main():
    parser = argparse.ArgumentParser(description=__doc__, epilog="Timing CSV on stdout, transfer audit on stderr.")
    parser.add_argument("archive", type=Path, help="paired staging CSV, optionally gzip")
    parser.add_argument("--compare", nargs=2, metavar=("OLD", "NEW"), help="capture from two library test binaries")
    parser.add_argument("--pairs", type=int, default=40)
    parser.add_argument("--seed", type=int, default=235007)
    args = parser.parse_args()
    try:
        if args.compare:
            capture(args.archive, args.compare, args.pairs, args.seed)
        with series(args.archive, "rt") as stream:
            runs = load(stream)
        report(runs, sys.stdout)
        report_transfers(runs, sys.stderr)
    except (OSError, EOFError, ValueError, csv.Error, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
