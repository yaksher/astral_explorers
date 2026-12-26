#!/usr/bin/env python3
"""Capture or summarize paired retained-hull workload timings."""
import argparse
import csv
import gzip
import math
from pathlib import Path
import random
from statistics import median
import subprocess
import sys

RETAINED = "spatial::hull_workload::retained_hull_workload"
LIVE = "spatial::hull_workload::live_hull_workload"
RAW = ("hulls", "frame", "rebuild", "draws", "vertices", "indices", "cpu_ns", "wall_ns")
HEADER = ("pair", "first", "side", *RAW)
SIDES = ("before", "after")
HULLS = (10, 1000)
FRAMES = 368
WARM = 16
PAIRS = 30
SEED = 235000


def validate(rows):
    if len(rows) != len(HULLS) * FRAMES:
        raise ValueError(f"expected 736 rows, got {len(rows)}")
    sizes = {}
    for i, row in enumerate(rows):
        hulls, frame = HULLS[i // FRAMES], i % FRAMES
        n = hulls - frame // 8 % 2
        draws = (n + 1) // 2 if frame % 8 < 4 else n // 2
        if (row["hulls"], row["frame"], row["rebuild"], row["draws"]) != (
                hulls, frame, int(frame % 8 == 0), draws):
            raise ValueError(f"hulls {hulls}, frame {frame}: invalid draw or rebuild counts")
        if min(row["vertices"], row["indices"]) <= 0:
            raise ValueError(f"hulls {hulls}, frame {frame}: empty mesh")
        if min(row["cpu_ns"], row["wall_ns"]) < 0:
            raise ValueError(f"hulls {hulls}, frame {frame}: negative timing")
        size = (row["vertices"], row["indices"])
        if sizes.setdefault((hulls, n), size) != size:
            raise ValueError(f"hulls {hulls}, frame {frame}: inconsistent mesh size")
    return rows


def numbers(values):
    if len(values) != len(RAW) or any(not v.isascii() or not v.isdecimal() for v in values):
        raise ValueError("invalid hull row")
    return dict(zip(RAW, map(int, values)))


def parse_output(output):
    lines = output.splitlines()
    header = ",".join(RAW)
    if sum(line.count(header) for line in lines) != 1:
        raise ValueError("expected one hull CSV header")
    start = next(i for i, line in enumerate(lines) if header in line)
    rows = []
    count = len(HULLS) * FRAMES
    for line in lines[start + 1:start + 1 + count]:
        rows.append(numbers(next(csv.reader([line], strict=True), [])))
    for line in lines[start + 1 + count:]:
        if ("," in line or "FAILED" in line or
                line.startswith("test result:") and not line.startswith("test result: ok.")):
            raise ValueError("workload test failed")
    return validate(rows)


def same_work(before, after):
    for a, b in zip(before, after):
        if any(a[k] != b[k] for k in RAW[:4]):
            raise ValueError(f"draw work differs at hulls {a['hulls']}, frame {a['frame']}")


def check_side(canonical, rows, side):
    if side in canonical:
        for a, b in zip(canonical[side], rows):
            if any(a[k] != b[k] for k in RAW[:6]):
                raise ValueError(f"{side} mesh differs at hulls {a['hulls']}, frame {a['frame']}")
    else:
        canonical[side] = rows
    if len(canonical) == 2:
        same_work(canonical["before"], canonical["after"])


def capture(before, after, path, test):
    firsts = list(SIDES) * (PAIRS // 2)
    random.Random(SEED).shuffle(firsts)
    executables = dict(zip(SIDES, (before.resolve(), after.resolve())))
    canonical = {}
    with gzip.open(path, "xt", newline="", encoding="utf-8") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(HEADER)
        for pair, first in enumerate(firsts, 1):
            print(f"pair {pair}/{PAIRS}: {first} first", file=sys.stderr, flush=True)
            for side in (first, SIDES[1 - SIDES.index(first)]):
                result = subprocess.run([str(executables[side]), "--ignored", "--exact",
                                         "--nocapture", test], capture_output=True,
                                        text=True, check=True)
                rows = parse_output(result.stdout)
                check_side(canonical, rows, side)
                for row in rows:
                    writer.writerow((pair, first, side, *(row[k] for k in RAW)))
            stream.flush()


def read(path):
    runs = {}
    firsts = []
    canonical = {}
    with gzip.open(path, "rt", newline="", encoding="utf-8") as stream:
        reader = csv.DictReader(stream, strict=True)
        if tuple(reader.fieldnames or ()) != HEADER:
            raise ValueError("invalid archive header")
        row = next(reader, None)
        for pair in range(1, PAIRS + 1):
            if row is None or row["first"] not in SIDES:
                raise ValueError("missing pair or invalid first side")
            first = row["first"]
            firsts.append(first)
            for side in (first, SIDES[1 - SIDES.index(first)]):
                rows = []
                for _ in range(len(HULLS) * FRAMES):
                    if (row is None or None in row or
                            (row["pair"], row["first"], row["side"]) != (str(pair), first, side)):
                        raise ValueError(f"invalid archive order in pair {pair} {side}")
                    rows.append(numbers([row[k] or "" for k in RAW]))
                    row = next(reader, None)
                validate(rows)
                check_side(canonical, rows, side)
                runs[pair, side] = rows
        if row is not None or any(firsts.count(s) != PAIRS // 2 for s in SIDES):
            raise ValueError("extra rows or unbalanced pair order")
    return runs


def quantile(values, p):
    values = sorted(values)
    return values[math.ceil(len(values) * p) - 1]


def report(runs, stream):
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(("hulls", "phase", "clock", "percentile", "before_ns", "after_ns",
                     "paired_change_pct", "ci_low_pct", "ci_high_pct", "before_peak_vertices",
                     "after_peak_vertices", "before_peak_indices", "after_peak_indices"))
    rng = random.Random(733)
    for hulls in HULLS:
        for phase in ("all", "rebuild", "stable"):
            def select(rows):
                return [r for r in rows if r["hulls"] == hulls and r["frame"] >= WARM
                        and (phase == "all" or r["rebuild"] == (phase == "rebuild"))]
            blocks = {s: [select(runs[pair, s]) for pair in range(1, PAIRS + 1)]
                      for s in SIDES}
            mesh = [max(r[key] for block in blocks[side] for r in block)
                    for key in ("vertices", "indices") for side in SIDES]
            for clock in RAW[-2:]:
                for p in (.95, .99):
                    pooled = [quantile([r[clock] for block in blocks[s] for r in block], p)
                              for s in SIDES]
                    per_pair = [[quantile([r[clock] for r in block], p)
                                 for block in blocks[s]] for s in SIDES]
                    change = ("", "", "")
                    if all(per_pair[0]):
                        changes = [100 * (b / a - 1) for a, b in zip(*per_pair)]
                        boot = [median(rng.choices(changes, k=PAIRS)) for _ in range(10000)]
                        change = tuple(f"{x:+.2f}" for x in (
                            median(changes), quantile(boot, .025), quantile(boot, .975)))
                    writer.writerow((hulls, phase, clock, int(p * 100), *pooled, *change, *mesh))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", action="store_true", help="include live companion extraction")
    parser.add_argument("paths", nargs="+", type=Path, metavar="PATH",
                        help="archive to report, or before executable, after executable, new archive")
    args = parser.parse_args()
    if len(args.paths) not in (1, 3):
        parser.error("provide an archive or two executables and a new archive")
    try:
        if len(args.paths) == 3:
            capture(*args.paths, LIVE if args.live else RETAINED)
        report(read(args.paths[-1]), sys.stdout)
    except (OSError, ValueError, csv.Error, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
