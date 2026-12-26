#!/usr/bin/env python3
"""Run or reopen a paired thread-CPU comparison of two solo mission builds."""
import argparse
import csv
import io
import os
from pathlib import Path
import random
import re
import subprocess
import sys
from tempfile import TemporaryDirectory

from checkpoint_images import recording_ticks
from replay_events import observed_events
from replay_report import BUILDS, CASES, HEADER, summarize, window_bounds


STOCK = Path(__file__).resolve().parents[2] / "content" / "parts.toml"
FLIGHTS = tuple(name for name in CASES if name != "first_12000")


def read_ticks(path, expected):
    samples = []
    with path.open(newline="", encoding="utf-8") as stream:
        reader = csv.reader(stream, strict=True)
        if next(reader, None) != ["tick", "elapsed_ns", "thread_ns"]:
            raise ValueError(f"{path}: expected a --cpu trace")
        for tick, row in enumerate(reader, 1):
            if (len(row) != 3 or row[0] != str(tick)
                    or not row[1].isdecimal() or not row[2].isdecimal()):
                raise ValueError(f"{path}: invalid timing at tick {tick}")
            samples.append(int(row[2]))
    if len(samples) != expected or not samples:
        raise ValueError(f"{path}: expected {expected} ticks, found {len(samples)}")
    return samples


def stats(samples):
    ordered = sorted(samples)
    n = len(ordered)
    ranks = (ordered[(n * p - 1) // 100] for p in (50, 95, 99))
    return (n, sum(ordered), *ranks)


def measure(directory, lines, reference=None, windows=()):
    """Ignore only the printed timing summaries when checking repeatability."""
    events = tuple(line for line in lines if not re.match(r"^\w+ (CPU ms |ticks=)", line))
    lunar = observed_events(events)
    if None in lunar:
        raise ValueError(f"missing a lunar milestone: {lunar}")
    contacts = "".join(line + "\n" for line in events if " ContactGroup " in line)
    if not contacts or reference and contacts != (reference / "contacts.txt").read_text():
        raise ValueError("missing or changed contact groups")
    rows, tapes = {}, {}
    for case in FLIGHTS:
        path = directory / (case + ".kmr")
        ticks = recording_ticks(path)
        tape = path.read_bytes()
        if reference and tape != (reference / path.name).read_bytes():
            raise ValueError(f"{case}: recording differs from {reference}")
        if not any(line.startswith(f"{case} {ticks} ") for line in events):
            raise ValueError(f"{case}: missing terminal phase at tick {ticks}")
        samples = read_ticks(path.with_suffix(".csv"), ticks)
        if case == "lune":
            if ticks != lunar[-1] or ticks < 12_000:
                raise ValueError("incomplete lunar flight")
            rows["first_12000"] = stats(samples[:12_000])
            for name in windows:
                start, end = window_bounds(name)
                if end > ticks:
                    raise ValueError(f"{name}: lunar flight ended at tick {ticks}")
                rows[name] = stats(samples[start - 1:end])
        rows[case] = stats(samples)
        tapes[case] = tape
    if len({data[20:28] for data in tapes.values()}) != 1:
        raise ValueError("mixed flight models or catalogues in one run")
    return (tapes, events), rows


def record(binary, reference, windows):
    with TemporaryDirectory(prefix="mission-pair-") as output:
        run = subprocess.run(
            [binary, output, "--cpu", "--record-only"], check=True,
            env={**os.environ, "ASTRAL_STOCK_PARTS": str(STOCK)},
            stdout=subprocess.PIPE, text=True,
        )
        return measure(Path(output), run.stdout.splitlines(), reference, windows)


def capture(binaries, references, pairs, seed, windows=()):
    if pairs < 2 or pairs % 2:
        raise ValueError("the number of pairs must be positive and even")
    if len(set(windows)) != len(windows):
        raise ValueError("duplicate lunar window")
    windows = tuple(sorted(windows, key=window_bounds))
    arms = dict(zip(BUILDS, zip(binaries, references), strict=True))
    warm = {name: record(*args, windows)[0] for name, args in arms.items()}
    if len({tapes["lune"][24:28] for tapes, _ in warm.values()}) != 1:
        raise ValueError("the two builds used different part catalogues")
    firsts = list(BUILDS) * (pairs // 2)
    random.Random(seed).shuffle(firsts)
    series = io.StringIO()
    writer = csv.writer(series, lineterminator="\n")
    writer.writerow(HEADER)
    for pair, first in enumerate(firsts, 1):
        print(f"mission pair {pair}/{pairs}, {first} first", file=sys.stderr, flush=True)
        for name in BUILDS if first == BUILDS[0] else reversed(BUILDS):
            state, rows = record(*arms[name], windows)
            if state != warm[name]:
                raise ValueError(f"pair {pair}, {name}: recording or physical events changed")
            writer.writerows((pair, name, case, *rows[case]) for case in (*CASES, *windows))
    return series.getvalue()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("series", type=Path, help="paired CSV, created only with --compare")
    parser.add_argument("--compare", type=Path, nargs=2, metavar=("BASE", "CANDIDATE"),
                        help="release mission_replay executables")
    parser.add_argument("--reference", type=Path, nargs=2, metavar=("BASE_DIR", "CANDIDATE_DIR"),
                        help="also check each build against its benchmarks/mission directory")
    parser.add_argument("--pairs", type=int)
    parser.add_argument("--seed", type=int)
    parser.add_argument("--window", type=int, nargs=2, action="append", metavar=("START", "END"),
                        help="also measure lunar ticks START through END inclusive (repeatable)")
    args = parser.parse_args()
    try:
        if not args.compare:
            if any(option is not None for option in (args.reference, args.pairs, args.seed, args.window)):
                parser.error("--reference, --pairs, --seed and --window require --compare")
            with args.series.open(newline="", encoding="utf-8") as source:
                summarize(source, sys.stdout)
            return
        if args.series.exists():
            parser.error(f"refusing to overwrite {args.series}")
        data = capture([path.resolve() for path in args.compare], args.reference or (None, None),
                       30 if args.pairs is None else args.pairs,
                       5870 if args.seed is None else args.seed,
                       tuple(f"lune_{a}_{b}" for a, b in args.window or ()))
        report = io.StringIO()
        summarize(io.StringIO(data), report)
        with args.series.open("x", newline="", encoding="utf-8") as output:
            output.write(data)
        sys.stdout.write(report.getvalue())
    except (OSError, subprocess.CalledProcessError, csv.Error, ValueError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
