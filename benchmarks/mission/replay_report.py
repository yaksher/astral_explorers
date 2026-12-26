"""Validate and summarize paired solo mission replay timings."""
import csv
import random
import re
from statistics import median

HEADER = ("pair", "build", "case", "ticks", "total_ns", "p50_ns", "p95_ns", "p99_ns")
BUILDS = ("base", "candidate")
CASES = ("lune", "first_12000", "formation", "closing", "impact", "avoid")
METRICS = ("ns_per_tick", "p50_ns", "p95_ns", "p99_ns")


def count(text, context):
    if not re.fullmatch(r"[0-9]{1,20}", text) or int(text) >= 1 << 64:
        raise ValueError(f"{context}: expected an unsigned count, got {text!r}")
    return int(text)


def read(source):
    reader = csv.reader(source, strict=True)
    if tuple(next(reader, ())) != HEADER:
        raise ValueError("unexpected replay CSV header")
    rows = list(reader)
    block = len(BUILDS) * len(CASES)
    if len(rows) < 2 * block or len(rows) % block:
        raise ValueError("need at least two complete paired blocks")
    runs, firsts, lengths = {}, [], {}
    for offset in range(0, len(rows), block):
        pair = offset // block + 1
        if len(rows[offset]) != len(HEADER) or rows[offset][1] not in BUILDS:
            raise ValueError(f"pair {pair}: invalid first build")
        first = rows[offset][1]
        firsts.append(first)
        order = (first, BUILDS[1 - BUILDS.index(first)])
        for i, (build, case) in enumerate((b, c) for b in order for c in CASES):
            row = rows[offset + i]
            context = f"pair {pair}/{build}/{case}"
            if len(row) != len(HEADER) or row[:3] != [str(pair), build, case]:
                raise ValueError(f"{context}: unexpected row {row[:3]}")
            ticks, total, p50, p95, p99 = (count(v, context) for v in row[3:])
            if not 1 <= ticks <= 5_184_000:
                raise ValueError(f"{context}: ticks outside the KMR limits")
            if (case == "first_12000" and ticks != 12000) or (case == "lune" and ticks < 12000):
                raise ValueError(f"{context}: invalid 12000-tick prefix length")
            if lengths.setdefault((build, case), ticks) != ticks:
                raise ValueError(f"{context}: tick count changed")
            ranks = [(ticks * p + 99) // 100 for p in (50, 95, 99)]
            values = (p50, p95, p99)
            if any(a > b or (r == s and a != b) for a, b, r, s in
                   zip(values, values[1:], ranks, ranks[1:])):
                raise ValueError(f"{context}: invalid nearest-rank percentiles")
            minimum = (ranks[1] - ranks[0]) * p50 + (ranks[2] - ranks[1]) * p95 + (ticks - ranks[2] + 1) * p99
            if total < minimum:
                raise ValueError(f"{context}: total below percentile lower bound")
            if case == "lune":
                whole = total
            elif case == "first_12000" and total > whole:
                raise ValueError(f"{context}: prefix longer than full flight in CPU time")
            runs[pair, build, case] = (total / ticks, p50, p95, p99)
    if len(firsts) % 2 or any(firsts.count(b) != len(firsts) // 2 for b in BUILDS):
        raise ValueError("expected a positive even number of balanced pairs")
    return runs, len(firsts)


def summarize(source, output):
    runs, pairs = read(source)
    rng = random.Random(5073)
    draws = [rng.choices(range(pairs), k=pairs) for _ in range(10_000)]
    writer = csv.writer(output, lineterminator="\n")
    writer.writerow(("case", "metric", "pairs", "base", "candidate", "change_pct", "low95_pct", "high95_pct"))
    for case in CASES:
        for i, metric in enumerate(METRICS):
            base, candidate = ([runs[pair, build, case][i] for pair in range(1, pairs + 1)]
                               for build in BUILDS)
            row = (case, metric, pairs, f"{median(base):.3f}", f"{median(candidate):.3f}")
            # A coarse thread clock can return a zero percentile even
            # for a whole process. Retain the readings and omit ratios.
            if 0 in base or 0 in candidate:
                writer.writerow((*row, "", "", ""))
                continue
            changes = [100 * (b / a - 1) for a, b in zip(base, candidate)]
            samples = sorted(median(changes[i] for i in draw) for draw in draws)
            writer.writerow((*row, f"{median(changes):+.1f}", f"{samples[249]:+.1f}", f"{samples[9749]:+.1f}"))
