"""Capture and summarize paired 1,011-ship live FLEET worker runs."""

import argparse
from collections import Counter
import csv
import gzip
from itertools import islice
import math
from pathlib import Path
import random
import subprocess
import sys

from fleet_compare import comparison


TEST = "flight::fleet::workload::fleet_live::fleet_worker_live"
COMMAND = ("--ignored", "--nocapture", "--exact", TEST)
STAGING_TEST = "flight::fleet::workload::fleet_live::fleet_worker_staging"
STAGING_COMMAND = (*COMMAND[:-1], STAGING_TEST)
SCENES = (("Transfer", 120), ("Launch", 120), ("Low", 120), ("Approach", 233))
KEYS = [(scene, frame) for scene, count in SCENES for frame in range(1, count + 1)]
STAGING_KEYS = [("Launch", frame) for frame in range(1, 361)]
STAGE_FRAME = 110
SIDES = ("before", "after")
FIELDS = ("scene", "frame", "ships", "debris", "starts", "hits", "cpu_us", "work_us",
          "start_lag_us", "finish_lag_us", "deadline_lag_us", "rebased")
HEADER = ("pair", "first", "side", *FIELDS)
PERIOD_US = 1e6 / 60
ROUNDING_US = .003


def validate(rows, staging=False):
    keys = STAGING_KEYS if staging else KEYS
    if len(rows) != len(keys):
        raise ValueError(f"expected {len(keys)} frames, found {len(rows)}")
    groups = {"Launch": []} if staging else {scene: [] for scene, _ in SCENES}
    for row, (scene, frame) in zip(rows, keys):
        if len(row) != len(FIELDS) or row[:2] != [scene, str(frame)]:
            raise ValueError(f"expected {scene}/{frame}, got {row}")
        ships, debris, starts, hits = map(int, row[2:6])
        cpu, work, start, finish, deadline = map(float, row[6:11])
        rebased = int(row[11])
        label = f"{scene}/{frame}"
        previous = groups[scene][-1] if groups[scene] else None
        staged = scene == "Launch" and frame >= STAGE_FRAME
        if ships != 1011 or debris != int(staged):
            raise ValueError(f"{label}: unexpected ship or debris count")
        if starts < 0 or hits != (previous["hits"] if previous else 0) + starts:
            raise ValueError(f"{label}: inconsistent impact counts")
        if scene == "Approach":
            valid_hits = hits == int(frame >= 114)
        elif staged:
            valid_hits = hits == frame - STAGE_FRAME + 1
        else:
            valid_hits = hits == 0
        if not valid_hits:
            raise ValueError(f"{label}: unexpected impacts")
        if any(not math.isfinite(1000 * us) or us < 0 for us in (cpu, work, start, finish, deadline)):
            raise ValueError(f"{label}: invalid timing")
        if abs(finish - start - work) > ROUNDING_US:
            raise ValueError(f"{label}: inconsistent start and finish lag")
        if abs(deadline - max(0, finish - PERIOD_US)) > ROUNDING_US:
            raise ValueError(f"{label}: inconsistent next-deadline lag")
        # Match Epoch::tick_offset, including the fractional nanosecond carry.
        # A worker that stays late can still publish at regular intervals.
        published = (frame * 1_000_000_000 + 30) // 60 + round(1000 * finish)
        if previous and (published - previous["published"]) / 1000 < work - ROUNDING_US:
            raise ValueError(f"{label}: overlapping worker ticks")
        if rebased not in (0, 1) or previous and previous["rebased"] > rebased:
            raise ValueError(f"{label}: invalid rebase flag")
        groups[scene].append(dict(cpu=cpu, wall=work, start=start, finish=finish, deadline=deadline,
                                  published=published, rebased=rebased, hits=hits))
    return groups


def parse_log(text, staging=False):
    lines = text.splitlines()
    header = ",".join(FIELDS)
    starts = [i + 1 for i, line in enumerate(lines) if line.endswith(header)]
    if len(starts) != 1:
        raise ValueError("expected one live-worker CSV header")
    test = STAGING_TEST if staging else TEST
    footer = f"test {test} ... ok"
    if footer not in lines or not any(line.startswith("test result: ok. 1 passed;") for line in lines):
        raise ValueError("expected exactly one successful live-worker test")
    rows = [row for row in csv.reader(lines[starts[0]: lines.index(footer)], strict=True) if row]
    validate(rows, staging=staging)
    return rows


def series(path, mode):
    opener = gzip.open if path.suffix == ".gz" else open
    return opener(path, mode, encoding="utf-8", newline="")


def order(first):
    return SIDES if first == "before" else SIDES[::-1]


def capture(path, executables, pairs, seed, staging=False):
    firsts = list(SIDES) * (pairs // 2)
    random.Random(seed).shuffle(firsts)
    command = STAGING_COMMAND if staging else COMMAND
    commands = {side: [str(Path(binary).resolve()), *command] for side, binary in zip(SIDES, executables)}
    with series(path, "xt") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(HEADER)
        for pair, first in enumerate(firsts, 1):
            print(f"worker pair {pair}/{pairs}, {first} first", file=sys.stderr, flush=True)
            matched = {}
            for side in order(first):
                result = subprocess.run(commands[side], stdout=subprocess.PIPE, text=True, check=True)
                try:
                    matched[side] = parse_log(result.stdout, staging=staging)
                except ValueError as error:
                    raise ValueError(f"pair {pair} {side}: {error}") from error
            for side, rows in matched.items():
                writer.writerows((pair, first, side, *row) for row in rows)
            stream.flush()


def load(stream, staging=False):
    reader = csv.reader(stream, strict=True)
    if next(reader, None) != list(HEADER):
        raise ValueError("unexpected paired worker CSV header")
    runs = {side: [] for side in SIDES}
    firsts = Counter()
    frames = len(STAGING_KEYS if staging else KEYS)
    while (row := next(reader, None)) is not None:
        pair = len(runs["before"]) + 1
        first = row[1] if len(row) > 1 else None
        if first not in SIDES:
            raise ValueError(f"pair {pair}: invalid first side")
        firsts[first] += 1
        for side in order(first):
            expected = [str(pair), first, side]
            block = [row, *islice(reader, frames - 1)]
            if len(block) != frames or any(line[:3] != expected for line in block):
                raise ValueError(f"pair {pair} {side}: incomplete or unordered run")
            runs[side].append(validate([line[3:] for line in block], staging=staging))
            if side == first:
                row = next(reader, [])
    if not firsts["before"] or firsts["before"] != firsts["after"]:
        raise ValueError("expected a positive even number of balanced pairs")
    return runs


def clock_stats(values):
    ordered = sorted(values)
    quantiles = [f"{ordered[math.ceil(p * len(ordered)) - 1]:.3f}" for p in (.95, .99)]
    return (*quantiles, *(sum(us > period for us in ordered) for period in (PERIOD_US, 2 * PERIOD_US)))


def windows(runs):
    if runs["before"][0].keys() == {"Launch"}:
        yield "Staging", {side: [run["Launch"][STAGE_FRAME - 1:] for run in runs[side]]
                          for side in SIDES}
        return
    # Recovery repeats Approach from first contact (frame 114).
    for scene in [name for name, _ in SCENES] + ["Recovery"]:
        yield scene, {side: [run["Approach"][113:] if scene == "Recovery" else run[scene]
                             for run in runs[side]] for side in SIDES}


def report_paired(runs, out):
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(("scene", "clock", "pairs", "stat", "before_us", "after_us",
                     "paired_change_pct", "ci_low_pct", "ci_high_pct"))
    for scene, blocks in windows(runs):
        for clock in ("cpu", "wall", "finish"):
            values = {side: [[row[clock] for row in block[1:]] for block in blocks[side]]
                      for side in SIDES}
            for name, p in (("p95", .95), ("p99", .99)):
                writer.writerow((scene, clock, len(blocks["before"]), name, *comparison(values, p)))


def report(runs, out):
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(("side", "scene", "runs", "warm_frames", "cpu_p95_us", "cpu_p99_us",
                     "cpu_over_1_60s", "cpu_over_1_30s", "wall_p95_us", "wall_p99_us",
                     "wall_over_1_60s", "wall_over_1_30s", "start_p95_us", "start_p99_us",
                     "deadline_misses", "max_lateness_us", "rebased_runs",
                     "finish_p95_us", "finish_p99_us", "finish_over_1_30s",
                     "max_wall_us", "max_finish_us", "first_wall_max_us",
                     "gaps_over_1_30s", "max_gap_us"))
    for scene, sides in windows(runs):
        for side, blocks in sides.items():
            warm = [sample for block in blocks for sample in block[1:]]
            cpu, wall = (clock_stats(row[field] for row in warm) for field in ("cpu", "wall"))
            start = clock_stats(row["start"] for row in warm)[:2]
            finish95, finish99, _, late = clock_stats(row["finish"] for row in warm)
            deadlines = [row["deadline"] for row in warm]
            rebased = sum(any(row["rebased"] for row in block) for block in blocks)
            peaks = [max(row[field] for block in blocks for row in block) for field in ("wall", "finish")]
            first = max(block[0]["wall"] for block in blocks)
            gaps = [b["published"] - a["published"] for block in blocks for a, b in zip(block, block[1:])]
            writer.writerow((side, scene, len(blocks), len(warm), *cpu, *wall, *start,
                             sum(us > 0 for us in deadlines), f"{max(deadlines):.3f}", rebased,
                             finish95, finish99, late, *(f"{v:.3f}" for v in (*peaks, first)),
                             sum(ns * 30 > 1_000_000_000 for ns in gaps), f"{max(gaps) / 1000:.3f}"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path, help="paired worker CSV, optionally gzip")
    parser.add_argument("--compare", nargs=2, metavar=("OLD", "NEW"))
    parser.add_argument("--pairs", type=int, default=86)
    parser.add_argument("--seed", type=int, default=235002)
    parser.add_argument("--paired", action="store_true",
                        help="compare warm percentiles with paired process intervals")
    parser.add_argument("--staging", action="store_true",
                        help="capture 360 Launch frames and report the post-stage window")
    args = parser.parse_args()
    if args.compare and (args.pairs < 2 or args.pairs % 2):
        parser.error("--pairs must be positive and even")
    summarize = report_paired if args.paired else report
    try:
        if args.compare:
            capture(args.archive, args.compare, args.pairs, args.seed, staging=args.staging)
        with series(args.archive, "rt") as stream:
            summarize(load(stream, staging=args.staging), sys.stdout)
    except (OSError, EOFError, ValueError, csv.Error, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
