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
from typing import NamedTuple


SPEEDS = ((100, 1), (300, 4), (500, 8), (1000, 16), (1800, 30))
TEST_ARGS = ("--ignored", "--nocapture", "--test-threads=1")
SIDES = ("before", "after")
PERCENTILES = (95, 99)
BLOCK_SIZE = 4


class Suite(NamedTuple):
    prefix: str
    test: str
    cases: tuple[tuple[int, ...], ...]
    coordinates: tuple[str, ...]

    @property
    def header(self):
        return ("block", "pair", "first", "side", *self.coordinates,
                "trials", "casts", "first_ns", "kick", "samples_ns")


DRAG = Suite(
    "drag", "drag_pass_timing",
    tuple((speed, depth) for speed, _ in SPEEDS for depth in (4, -4)),
    ("speed", "depth"),
)
OBLIQUE = Suite(
    "oblique", "oblique_pass_timing",
    tuple((speed, cross, depth) for speed, cross in SPEEDS for depth in (4, -4)),
    ("speed", "cross", "depth"),
)
FAST = Suite(
    "fast", "fast_pass_timing",
    tuple((speed, closing, depth) for speed, closing in ((3000, 20), (4000, 18), (4000, 34), (4000, 88))
          for depth in (4, -4)),
    ("speed", "closing", "depth"),
)


def check_pair_count(pairs):
    if pairs < BLOCK_SIZE or pairs % BLOCK_SIZE:
        raise ValueError("pairs must be a positive multiple of four")


def process_rows(executables, pairs, suite=DRAG):
    schedule = Random(20261226)
    env = {key: value for key, value in os.environ.items() if not key.startswith("ASTRAL_")}
    for block in range(pairs // BLOCK_SIZE):
        firsts = [0, 1, 0, 1]
        schedule.shuffle(firsts)
        for within_block, first in enumerate(firsts, 1):
            pair = block * BLOCK_SIZE + within_block
            for build in (first, 1 - first):
                result = subprocess.run([executables[build], suite.test, *TEST_ARGS], env=env,
                                        capture_output=True, text=True)
                if result.returncode:
                    raise ValueError(f"pair {pair} {SIDES[build]} failed\n{result.stdout}{result.stderr}")
                rows = [line.split(",")[1:] for line in result.stderr.splitlines()
                        if line.startswith(suite.prefix + ",")]
                if len(rows) != len(suite.cases):
                    raise ValueError(
                        f"pair {pair} {SIDES[build]}: expected {len(suite.cases)} {suite.prefix} rows, got {len(rows)}"
                    )
                for row in rows:
                    yield [str(block + 1), str(pair), SIDES[first], SIDES[build], *row]


def validate(rows, expected_pairs=None, suite=DRAG):
    if expected_pairs is not None:
        check_pair_count(expected_pairs)
    physical = {}
    results = {case: [] for case in suite.cases}
    row_size = len(suite.header)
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
                for case in suite.cases:
                    prefix = [str(block), str(pair), first, side, *map(str, case)]
                    context = f"block {block}, pair {pair} {side} {case}"
                    if row is None or len(row) != row_size or row[:len(prefix)] != prefix:
                        raise ValueError(f"{context}: missing or out-of-order {suite.prefix} row")
                    try:
                        trials, casts, first_ns = map(int, row[-5:-2])
                        kick = float(row[-2])
                        times = sorted(map(int, row[-1].split()))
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


def load(stream, pairs=None, suite=DRAG):
    rows = csv.reader(stream, strict=True)
    if tuple(next(rows, ())) != suite.header:
        raise ValueError(f"unexpected {suite.prefix} archive header")
    return validate(rows, pairs, suite)


def collect(executables, output, pairs, suite=DRAG):
    check_pair_count(pairs)
    before, after = (exe.resolve(strict=True) for exe in executables)
    if filecmp.cmp(before, after, shallow=False):
        raise ValueError("identical executables")
    with gzip.open(output, "xt", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(suite.header)

        def archive_rows():
            for row in process_rows((before, after), pairs, suite):
                yield row
                writer.writerow(row)

        return validate(archive_rows(), pairs, suite)


def report(results, stream, suite=DRAG):
    rng = Random(733)
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow((*suite.coordinates, "pairs", "stat", "before_ns", "after_ns",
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
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--oblique", dest="suite", action="store_const", const=OBLIQUE,
                      help="use the oblique pass timing suite")
    mode.add_argument("--fast", dest="suite", action="store_const", const=FAST,
                      help="use the fast pass timing suite")
    parser.set_defaults(suite=DRAG)
    args = parser.parse_args()
    if args.collect and args.pairs is None:
        parser.error("--collect requires --pairs")
    suite = args.suite
    try:
        if args.collect:
            results = collect(args.collect, args.archive, args.pairs, suite)
        else:
            with gzip.open(args.archive, "rt", encoding="utf-8", newline="") as stream:
                results = load(stream, args.pairs, suite)
        report(results, sys.stdout, suite)
    except (OSError, EOFError, ValueError, csv.Error) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
