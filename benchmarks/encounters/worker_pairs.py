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


TEST = "flight::fleet::workload::fleet_live::fleet_worker_live"
COMMAND = ("--ignored", "--nocapture", "--exact", TEST)
SCENES = (("Transfer", 120), ("Launch", 120), ("Low", 120), ("Approach", 233))
KEYS = [(scene, frame) for scene, count in SCENES for frame in range(1, count + 1)]
SIDES = ("before", "after")
FIELDS = ("scene", "frame", "ships", "debris", "starts", "hits", "cpu_us", "work_us",
          "start_lag_us", "finish_lag_us", "deadline_lag_us", "rebased")
HEADER = ("pair", "first", "side", *FIELDS)
PERIOD_US = 1e6 / 60
ROUNDING_US = .003


def validate(rows):
    if len(rows) != len(KEYS):
        raise ValueError(f"expected {len(KEYS)} frames, found {len(rows)}")
    groups = {scene: [] for scene, _ in SCENES}
    for row, (scene, frame) in zip(rows, KEYS):
        if len(row) != len(FIELDS) or row[:2] != [scene, str(frame)]:
            raise ValueError(f"expected {scene}/{frame}, got {row}")
        ships, debris, starts, hits = map(int, row[2:6])
        cpu, work, start, finish, deadline = map(float, row[6:11])
        rebased = int(row[11])
        label = f"{scene}/{frame}"
        previous = groups[scene][-1] if groups[scene] else None
        staged = scene == "Launch" and frame >= 110
        if ships != 1011 or debris != int(staged):
            raise ValueError(f"{label}: unexpected ship or debris count")
        if starts < 0 or hits != (previous["hits"] if previous else 0) + starts:
            raise ValueError(f"{label}: inconsistent impact counts")
        if scene == "Approach":
            valid_hits = hits == int(frame >= 114)
        elif staged:
            valid_hits = hits == frame - 109
        else:
            valid_hits = hits == 0
        if not valid_hits:
            raise ValueError(f"{label}: unexpected impacts")
        if any(not math.isfinite(us) or us < 0 for us in (cpu, work, start, finish, deadline)):
            raise ValueError(f"{label}: invalid timing")
        if abs(finish - start - work) > ROUNDING_US:
            raise ValueError(f"{label}: inconsistent start and finish lag")
        if abs(deadline - max(0, finish - PERIOD_US)) > ROUNDING_US:
            raise ValueError(f"{label}: inconsistent next-deadline lag")
        if rebased not in (0, 1) or previous and previous["rebased"] > rebased:
            raise ValueError(f"{label}: invalid rebase flag")
        groups[scene].append(dict(cpu=cpu, wall=work, start=start, deadline=deadline, rebased=rebased, hits=hits))
    return groups


def parse_log(text):
    lines = text.splitlines()
    header = ",".join(FIELDS)
    starts = [i + 1 for i, line in enumerate(lines) if line.endswith(header)]
    if len(starts) != 1:
        raise ValueError("expected one live-worker CSV header")
    footer = f"test {TEST} ... ok"
    if footer not in lines or not any(line.startswith("test result: ok. 1 passed;") for line in lines):
        raise ValueError("expected exactly one successful live-worker test")
    rows = [row for row in csv.reader(lines[starts[0]: lines.index(footer)], strict=True) if row]
    validate(rows)
    return rows


def series(path, mode):
    opener = gzip.open if path.suffix == ".gz" else open
    return opener(path, mode, encoding="utf-8", newline="")


def order(first):
    return SIDES if first == "before" else SIDES[::-1]


def capture(path, executables, pairs, seed):
    firsts = list(SIDES) * (pairs // 2)
    random.Random(seed).shuffle(firsts)
    commands = {side: [str(Path(binary).resolve()), *COMMAND] for side, binary in zip(SIDES, executables)}
    with series(path, "xt") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(HEADER)
        for pair, first in enumerate(firsts, 1):
            print(f"worker pair {pair}/{pairs}, {first} first", file=sys.stderr, flush=True)
            matched = {}
            for side in order(first):
                result = subprocess.run(commands[side], stdout=subprocess.PIPE, text=True, check=True)
                try:
                    matched[side] = parse_log(result.stdout)
                except ValueError as error:
                    raise ValueError(f"pair {pair} {side}: {error}") from error
            for side, rows in matched.items():
                writer.writerows((pair, first, side, *row) for row in rows)
            stream.flush()


def load(stream):
    reader = csv.reader(stream, strict=True)
    if next(reader, None) != list(HEADER):
        raise ValueError("unexpected paired worker CSV header")
    runs = {side: [] for side in SIDES}
    firsts = Counter()
    while (row := next(reader, None)) is not None:
        pair = len(runs["before"]) + 1
        first = row[1] if len(row) > 1 else None
        if first not in SIDES:
            raise ValueError(f"pair {pair}: invalid first side")
        firsts[first] += 1
        for side in order(first):
            expected = [str(pair), first, side]
            block = [row, *islice(reader, len(KEYS) - 1)]
            if len(block) != len(KEYS) or any(line[:3] != expected for line in block):
                raise ValueError(f"pair {pair} {side}: incomplete or unordered run")
            runs[side].append(validate([line[3:] for line in block]))
            if side == first:
                row = next(reader, [])
    if not firsts["before"] or firsts["before"] != firsts["after"]:
        raise ValueError("expected a positive even number of balanced pairs")
    return runs


def clock_stats(values):
    ordered = sorted(values)
    quantiles = [f"{ordered[math.ceil(p * len(ordered)) - 1]:.3f}" for p in (.95, .99)]
    return (*quantiles, *(sum(us > period for us in ordered) for period in (PERIOD_US, 2 * PERIOD_US)))


def report(runs, out):
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(("side", "scene", "runs", "warm_frames", "cpu_p95_us", "cpu_p99_us",
                     "cpu_over_1_60s", "cpu_over_1_30s", "wall_p95_us", "wall_p99_us",
                     "wall_over_1_60s", "wall_over_1_30s", "start_p95_us", "start_p99_us",
                     "deadline_misses", "max_lateness_us", "rebased_runs"))
    # Also show Approach from first contact (114) through frame 233.
    # Drop the first frame of each window, as in fleet_compare.
    for scene in [name for name, _ in SCENES] + ["Recovery"]:
        for side in SIDES:
            blocks = [run["Approach"][113:] if scene == "Recovery" else run[scene]
                      for run in runs[side]]
            warm = [sample for block in blocks for sample in block[1:]]
            cpu, wall = (clock_stats(row[field] for row in warm) for field in ("cpu", "wall"))
            start = clock_stats(row["start"] for row in warm)[:2]
            deadlines = [row["deadline"] for row in warm]
            rebased = sum(any(row["rebased"] for row in block) for block in blocks)
            writer.writerow((side, scene, len(blocks), len(warm), *cpu, *wall, *start,
                             sum(us > 0 for us in deadlines), f"{max(deadlines):.3f}", rebased))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path, help="paired worker CSV, optionally gzip")
    parser.add_argument("--compare", nargs=2, metavar=("OLD", "NEW"))
    parser.add_argument("--pairs", type=int, default=86)
    parser.add_argument("--seed", type=int, default=235002)
    args = parser.parse_args()
    if args.compare and (args.pairs < 2 or args.pairs % 2):
        parser.error("--pairs must be positive and even")
    try:
        if args.compare:
            capture(args.archive, args.compare, args.pairs, args.seed)
        with series(args.archive, "rt") as stream:
            report(load(stream), sys.stdout)
    except (OSError, EOFError, ValueError, csv.Error, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
