#!/usr/bin/env python3
"""Capture or report balanced paired fleet workload timings."""
import argparse
import csv
import gzip
import io
import math
from pathlib import Path
import random
from statistics import median
import subprocess
import sys

import fleet

HEADER = ("pair", "first", "side", "scene", "distant", "frame", "cpu_us", "wall_us")
SIDES = ("before", "after")
COMMAND = ("--ignored", "--nocapture", "--exact", "flight::fleet::workload::fleet_workload")
RECOVERY_COMMAND = (*COMMAND[:-1], "flight::fleet::workload::fleet_recovery_workload")
WARP_COMMAND = (*COMMAND[:-1], "flight::intercept::fixture::warp_ship_workload")
ASSEMBLY_WARP_COMMAND = (*COMMAND[:-1], "flight::intercept::fixture::warp_assembly_workload")
WRITER_COMMAND = (*COMMAND[:-1], "flight::fleet::workload::fleet_writer_recovery")


def order(first):
    return SIDES if first == "before" else SIDES[::-1]


def series(path, mode):
    opener = gzip.open if path.suffix == ".gz" else open
    return opener(path, mode, encoding="utf-8", newline="")


def capture(path, executables, pairs, seed, reference=None, recovery=False, after_reference=None,
            publication=False, warp=False, writer=False, assembly_warp=False):
    if assembly_warp and (recovery or publication or warp or writer):
        raise ValueError("--assembly-warp excludes --recovery, --publication, --warp and --writer")
    if warp and (recovery or publication):
        raise ValueError("--warp excludes --recovery and --publication")
    if writer and (recovery or publication or warp):
        raise ValueError("--writer excludes --recovery, --publication and --warp")
    recovery = recovery or writer
    if pairs < 2 or pairs % 2:
        raise ValueError("pairs must be positive and even")
    firsts = list(SIDES) * (pairs // 2)
    random.Random(seed).shuffle(firsts)
    expected = fleet.read(reference, recovery, warp, assembly_warp) if reference else None
    after = None
    if after_reference:
        if expected is None:
            raise ValueError("--after-reference requires --reference")
        after = fleet.read(after_reference, recovery, warp, assembly_warp)
        # An intentional change of integrator can change both the state
        # digest and the search work. Keep every trial tied to a full
        # reference and require the same roster and contact history.
        same = ("scene", "distant", "frame", "ship_parts", "released_parts", "starts", "hits")
        change = fleet.difference(expected, after, same)
        if change:
            raise ValueError(f"reference mismatch: {change}")
    command = RECOVERY_COMMAND if recovery else COMMAND
    if assembly_warp:
        command = ASSEMBLY_WARP_COMMAND
    elif warp:
        command = WARP_COMMAND
    elif writer:
        command = WRITER_COMMAND
    elif publication:
        name = "fleet_recovery_publication" if recovery else "fleet_publication"
        command = (*COMMAND[:-1], "flight::fleet::workload::" + name)
    commands = {side: [str(Path(exe).resolve()), *command] for side, exe in zip(SIDES, executables)}
    with series(path, "xt") as stream:
        output = csv.writer(stream, lineterminator="\n")
        output.writerow(HEADER)
        for pair, first in enumerate(firsts, 1):
            print(f"fleet pair {pair}/{pairs}, {first} first", file=sys.stderr, flush=True)
            for side in order(first):
                result = subprocess.run(commands[side], stdout=subprocess.PIPE, text=True, check=True)
                rows = fleet.load(io.StringIO(result.stdout), recovery, warp, assembly_warp)
                if expected is None:
                    expected = rows
                baseline = after if side == "after" and after is not None else expected
                change = fleet.difference(baseline, rows)
                if change:
                    raise ValueError(f"pair {pair} {side}: {change}")
                for row in rows:
                    output.writerow((pair, first, side, row["scene"], row["distant"], row["frame"],
                                     row["cpu_us"], row["wall_us"]))
            stream.flush()


def load(stream, recovery=False, warp=False, assembly_warp=False):
    groups = fleet.groups(recovery, warp, assembly_warp)
    reader = csv.DictReader(stream, strict=True)
    if tuple(reader.fieldnames or ()) != HEADER:
        raise ValueError("unexpected paired CSV header")
    runs = {}
    firsts = []
    pair = 1
    row = next(reader, None)
    while row is not None:
        first = row.get("first")
        if first not in SIDES:
            raise ValueError(f"pair {pair}: invalid first side")
        firsts.append(first)
        for side in order(first):
            for scene, distant in groups:
                times = {clock: [] for clock in fleet.TIMINGS}
                first_frame = fleet.first_frame(recovery)
                for frame in range(first_frame, first_frame + 120):
                    if row is None:
                        raise ValueError(f"pair {pair}: incomplete {side} run")
                    expected = (str(pair), first, side, scene, str(distant), str(frame))
                    actual = tuple(row.get(k) for k in HEADER[:6])
                    if actual != expected or None in row or any(v is None for v in row.values()):
                        raise ValueError(f"line {reader.line_num}: expected {expected}, got {actual}")
                    for clock in fleet.TIMINGS:
                        try:
                            value = float(row[clock])
                        except ValueError as error:
                            raise ValueError(f"line {reader.line_num}: invalid {clock}") from error
                        if not math.isfinite(value) or value < 0:
                            raise ValueError(f"line {reader.line_num}: invalid {clock}")
                        if frame > first_frame:
                            times[clock].append(value)
                    row = next(reader, None)
                runs[pair, side, scene, distant] = times
        pair += 1
    if not firsts or len(firsts) % 2 or any(firsts.count(s) != len(firsts) // 2 for s in SIDES):
        raise ValueError("expected a positive even number of balanced pairs")
    return runs, len(firsts)


def interval(changes):
    # Sample whole process pairs. Consecutive frames share ship and contact state.
    rng = random.Random(733)
    boot = sorted(median(rng.choices(changes, k=len(changes))) for _ in range(10_000))
    return fleet.percentile(boot, .025), fleet.percentile(boot, .975)


def report(runs, pairs, stream, recovery=False, warp=False, assembly_warp=False):
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(("scene", "distant", "clock", "pairs", "stat", "before_us", "after_us",
                     "paired_change_pct", "ci_low_pct", "ci_high_pct"))
    for scene, distant in fleet.groups(recovery, warp, assembly_warp):
        for clock in fleet.TIMINGS:
            values = {side: [runs[pair, side, scene, distant][clock]
                             for pair in range(1, pairs + 1)] for side in SIDES}
            pooled = {side: [v for block in values[side] for v in block] for side in SIDES}
            for name, p in (("p50", .5), ("p95", .95), ("p99", .99), ("max", 1.)):
                a, b = (fleet.percentile(pooled[side], p) for side in SIDES)
                change = low = high = ""
                if name in ("p95", "p99"):
                    # A coarse thread clock may not resolve short frames. Keep
                    # absolute times but omit the ratio if any baseline is zero.
                    before, after = ([fleet.percentile(block, p) for block in values[side]]
                                     for side in SIDES)
                    if all(before):
                        changes = [100 * (y / x - 1) for x, y in zip(before, after)]
                        lo, hi = interval(changes)
                        change, low, high = (f"{v:+.2f}" for v in (median(changes), lo, hi))
                writer.writerow((scene, distant, clock, pairs, name, f"{a:.3f}", f"{b:.3f}",
                                 change, low, high))


def report_budget(runs, pairs, stream, recovery=False, warp=False, assembly_warp=False):
    limits_us = (5_000, 7_000, 1e6 / 60, 1e6 / 30)
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(("side", "scene", "distant", "clock", "warm_frames", "p95_us", "p99_us",
                     "over_5ms", "over_7ms", "over_1_60s", "over_1_30s"))
    for scene, distant in fleet.groups(recovery, warp, assembly_warp):
        for side in SIDES:
            for clock in fleet.TIMINGS:
                values = [value for pair in range(1, pairs + 1)
                          for value in runs[pair, side, scene, distant][clock]]
                p95, p99 = (f"{fleet.percentile(values, p):.3f}" for p in (.95, .99))
                misses = [sum(value > limit for value in values) for limit in limits_us]
                writer.writerow((side, scene, distant, clock, len(values), p95, p99, *misses))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("series", type=Path, help="paired CSV, optionally gzip")
    parser.add_argument("--compare", nargs=2, metavar=("BEFORE", "AFTER"),
                        help="capture from two test executables into a new file")
    parser.add_argument("--budget", action="store_true",
                        help="report warm frame budget misses and p95/p99 for each side")
    parser.add_argument("--pairs", type=int, default=86)
    parser.add_argument("--seed", type=int, default=235000)
    parser.add_argument("--reference", help="fleet log or CSV for non-timing validation")
    parser.add_argument("--after-reference", help="separate full reference for a changed physics model")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--recovery", action="store_true", help="compare the Approach recovery workload")
    mode.add_argument("--warp", action="store_true", help="compare the live-ship WARP workload")
    mode.add_argument("--writer", action="store_true", help="compare recovery with the real-time writer")
    mode.add_argument("--assembly-warp", action="store_true", help="compare the stack WARP workload")
    parser.add_argument("--publication", action="store_true",
                        help="include publishing the fleet once per frame in both captures")
    args = parser.parse_args()
    if (args.reference or args.after_reference) and not args.compare:
        parser.error("references require --compare")
    if args.warp and args.publication:
        parser.error("--warp excludes --publication")
    if args.assembly_warp and args.publication:
        parser.error("--assembly-warp excludes --publication")
    if args.writer and args.publication:
        parser.error("--writer excludes --publication")
    if args.publication and not args.compare:
        parser.error("--publication requires --compare")
    recovery = args.recovery or args.writer
    try:
        if args.compare:
            capture(args.series, args.compare, args.pairs, args.seed, args.reference, args.recovery,
                    args.after_reference, args.publication, args.warp, writer=args.writer,
                    assembly_warp=args.assembly_warp)
        with series(args.series, "rt") as stream:
            runs, pairs = load(stream, recovery, args.warp, args.assembly_warp)
        summarize = report_budget if args.budget else report
        summarize(runs, pairs, sys.stdout, recovery, args.warp, args.assembly_warp)
    except (OSError, EOFError, ValueError, csv.Error, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
