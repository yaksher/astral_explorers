"""Collect or report paired atmospheric pass timings."""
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


CASES = tuple((speed, depth) for speed in (100, 300, 500, 1000, 1800) for depth in (4, -4))
COMMAND = ("drag_pass_timing", "--ignored", "--nocapture", "--test-threads=1")
SIDES = ("before", "after")
PERCENTILES = (95, 99)
BLOCK_SIZE = 4
HEADER = ("block", "pair", "first", "side", "speed", "depth", "trials", "casts",
          "first_ns", "kick", "samples_ns")


def check_pair_count(pairs):
    if pairs < BLOCK_SIZE or pairs % BLOCK_SIZE:
        raise ValueError("pairs must be a positive multiple of four")


def process_rows(executables, pairs):
    schedule = Random(20261226)
    env = {key: value for key, value in os.environ.items() if not key.startswith("ASTRAL_")}
    for block in range(pairs // BLOCK_SIZE):
        firsts = [0, 1, 0, 1]
        schedule.shuffle(firsts)
        for within_block, first in enumerate(firsts, 1):
            pair = block * BLOCK_SIZE + within_block
            for build in (first, 1 - first):
                result = subprocess.run([executables[build], *COMMAND], env=env,
                                        capture_output=True, text=True)
                if result.returncode:
                    raise ValueError(f"pair {pair} {SIDES[build]} failed\n{result.stdout}{result.stderr}")
                rows = [line.split(",")[1:] for line in result.stderr.splitlines()
                        if line.startswith("drag,")]
                if len(rows) != len(CASES):
                    raise ValueError(f"pair {pair} {SIDES[build]}: expected {len(CASES)} drag rows, got {len(rows)}")
                for row in rows:
                    yield [str(block + 1), str(pair), SIDES[first], SIDES[build], *row]


def validate(rows, expected_pairs=None):
    if expected_pairs is not None:
        check_pair_count(expected_pairs)
    physical = {}
    results = {case: [] for case in CASES}
    row = next(rows, None)
    pair = block = 0
    while row is not None:
        block += 1
        before_first = 0
        for _ in range(BLOCK_SIZE):
            pair += 1
            if row is None or len(row) < 3 or row[2] not in SIDES:
                raise ValueError(f"block {block}, pair {pair}: incomplete block or invalid first side")
            first = row[2]
            before_first += first == "before"
            runs = {}
            for side in (SIDES if first == "before" else SIDES[::-1]):
                runs[side] = stats = {}
                for case in CASES:
                    speed, depth = case
                    prefix = [str(block), str(pair), first, side, str(speed), str(depth)]
                    context = f"block {block}, pair {pair} {side} {case}"
                    if row is None or len(row) != len(HEADER) or row[:6] != prefix:
                        raise ValueError(f"{context}: missing or out-of-order drag row")
                    try:
                        trials, casts, first_ns = map(int, row[6:9])
                        kick = float(row[9])
                        times = sorted(map(int, row[10].split()))
                    except ValueError as error:
                        raise ValueError(f"{context}: invalid timing or physical observations") from error
                    if trials < 0 or casts < 0 or first_ns < -1 or not math.isfinite(kick):
                        raise ValueError(f"{context}: invalid physical observations")
                    if len(times) != 101 or times[0] <= 0:
                        raise ValueError(f"{context}: expected 101 positive timing samples")
                    signature = (trials, casts, first_ns, kick)
                    if physical.setdefault((side, case), signature) != signature:
                        raise ValueError(f"{context}: physical observations changed")
                    stats[case] = tuple(times[(len(times) * p + 99) // 100 - 1] for p in PERCENTILES)
                    row = next(rows, None)
            for case, trials in results.items():
                trials.append((runs["before"][case], runs["after"][case]))
        if before_first != BLOCK_SIZE // 2:
            raise ValueError(f"block {block}: expected two pairs in each build order")
    if pair == 0 or (expected_pairs is not None and pair != expected_pairs):
        raise ValueError(f"expected {expected_pairs or 'at least four'} pairs, found {pair}")
    return results


def load(stream, pairs=None):
    rows = csv.reader(stream, strict=True)
    if tuple(next(rows, ())) != HEADER:
        raise ValueError("unexpected drag archive header")
    return validate(rows, pairs)


def collect(executables, output, pairs):
    check_pair_count(pairs)
    before, after = (exe.resolve(strict=True) for exe in executables)
    if filecmp.cmp(before, after, shallow=False):
        raise ValueError("identical executables")
    with gzip.open(output, "xt", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(HEADER)

        def archive_rows():
            for row in process_rows((before, after), pairs):
                yield row
                writer.writerow(row)

        return validate(archive_rows(), pairs)


def report(results, stream):
    rng = Random(733)
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(("speed", "depth", "pairs", "stat", "before_ns", "after_ns",
                     "paired_change_pct", "ci95_low_pct", "ci95_high_pct"))
    for case, trials in results.items():
        for i, p in enumerate(PERCENTILES):
            before, after = zip(*((a[i], b[i]) for a, b in trials))
            changes = [100 * (b / a - 1) for a, b in zip(before, after)]
            blocks = [changes[i:i + BLOCK_SIZE] for i in range(0, len(changes), BLOCK_SIZE)]
            # Keep all four paired deltas together in each bootstrap draw.
            boot = sorted(median(x for block in rng.choices(blocks, k=len(blocks)) for x in block)
                          for _ in range(10_000))
            writer.writerow((*case, len(trials), f"p{p}", median(before), median(after),
                             *(f"{v:+.2f}" for v in (median(changes), boot[249], boot[9749]))))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path, help="gzip CSV archive")
    parser.add_argument("--collect", nargs=2, type=Path, metavar=("OLD", "NEW"))
    parser.add_argument("--pairs", type=int, help="number of process pairs to collect or require")
    args = parser.parse_args()
    if args.collect and args.pairs is None:
        parser.error("--collect requires --pairs")
    try:
        if args.collect:
            results = collect(args.collect, args.archive, args.pairs)
        else:
            with gzip.open(args.archive, "rt", encoding="utf-8", newline="") as stream:
                results = load(stream, args.pairs)
        report(results, sys.stdout)
    except (OSError, EOFError, ValueError, csv.Error) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
