"""Validate paired restart data and resample whole supervisor processes."""
import csv
import math
from pathlib import Path
from random import Random
from statistics import median
import sys

from collect import BLOCKS, FIELDS, LENGTH, LONG_RUN, table


def read_runs(rows):
    if tuple(next(rows, ())) != ("process", *FIELDS):
        raise ValueError("unexpected columns")
    events = {}
    runs = []
    base = None
    for block in range(BLOCKS + 1):
        run = []
        count = LENGTH if block else LONG_RUN
        for edit in range(1, count + 1):
            row = next(rows, ())
            if len(row) != len(FIELDS) + 1 or int(row[0]) != block:
                raise ValueError(f"missing or reordered process {block} edit {edit}")
            s = dict(zip(FIELDS, map(int, row[1:]), strict=True))
            if base is None:
                base = s["edit"] - 1
            if base < 0 or base % 1250 or s["edit"] != edit + (base + block * 1250 if base else 0):
                raise ValueError(f"unexpected generation at {block}/{edit}")
            if not (0 < s["restart_build_ns"] < s["restart_ns"]
                    and 0 < s["swap_build_ns"] < s["swap_ns"]
                    and 0 < s["pause_ns"] < s["swap_ns"] - s["swap_build_ns"]):
                raise ValueError(f"invalid time at {block}/{edit}")
            if min(s["resident_bytes"], s["initial_bytes"]) <= 0 or (
                    run and s["initial_bytes"] != run[0]["initial_bytes"]):
                raise ValueError(f"invalid memory sample at {block}/{edit}")
            if s["frames"] != 21 or not 0 <= s["crossings"] <= 512 or (
                    events.setdefault(edit, s["crossings"]) != s["crossings"]):
                raise ValueError(f"invalid continuation at {block}/{edit}")
            if s["restart_first"] not in (0, 1):
                raise ValueError(f"invalid order at {block}/{edit}")
            run.append(s)
        if sum(s["restart_first"] for s in run) != count // 2:
            raise ValueError(f"unbalanced process {block}")
        runs.append(run)
    if next(rows, None) is not None or not any(events.values()):
        raise ValueError("extra rows or missing threshold events")
    return runs[0], runs[1:]


def rank(values, percentile):
    return sorted(values)[math.ceil(len(values) * percentile / 100) - 1]


def compare(runs, field, percentile):
    def tail(b, kind):
        return rank([s[kind + field] for s in b], percentile)
    pairs = [(tail(b, "restart"), tail(b, "swap")) for b in runs]
    delta = [100 * (swap / restart - 1) for restart, swap in pairs]
    rng = Random(61133)
    boot = sorted(median(rng.choices(delta, k=len(delta))) for _ in range(10_000))
    return (median(a for a, _ in pairs) / 1e6, median(b for _, b in pairs) / 1e6,
            median(delta), boot[249], boot[9749])


def pooled_p95(runs):
    # A busy process contributes more high-latency edits to the pooled
    # tail. Preserve that dependence by resampling entire paired hosts.
    blocks = [([r["restart_ns"] for r in b], [r["swap_ns"] for r in b]) for b in runs]
    def estimate(sample):
        before = rank([t for a, _ in sample for t in a], 95)
        after = rank([t for _, b in sample for t in b], 95)
        return before / 1e6, after / 1e6, 100 * (after / before - 1)
    rng = Random(9112)
    boot = sorted(estimate(rng.choices(blocks, k=len(blocks)))[2] for _ in range(10_000))
    return (*estimate(blocks), boot[249], boot[9749])


def report(long_run, runs):
    samples = [s for b in runs for s in b]
    print("distinct generation IDs" if long_run[0]["edit"] > 1 else "repeated IDs, diagnostic only")
    print(f"{len(runs)} fresh hosts, {len(samples)} paired edits, "
          f"{sum(s['frames'] for s in samples)} frames per method")
    print("metric p restart_ms swap_ms paired_pct lo95 hi95")
    for label, field in [("build", "_build_ns"), ("correct", "_ns")]:
        for p in (50, 95, 99):
            before, after, change, low, high = compare(runs, field, p)
            print(label, p, f"{before:.3f} {after:.3f} {change:+.2f} {low:+.2f} {high:+.2f}")
    before, after, change, low, high = pooled_p95(runs)
    print("pooled", 95, f"{before:.3f} {after:.3f} {change:+.2f} {low:+.2f} {high:+.2f}")
    for name, data in [("blocks", samples), ("consecutive", long_run)]:
        pause = [s["pause_ns"] / 1e6 for s in data]
        print(name, "pause_ms p50 p95 p99 max",
              *(f"{rank(pause, p):.4f}" for p in (50, 95, 99, 100)))
    rss = [s["resident_bytes"] for s in long_run]
    print(f"{len(long_run)} consecutive edits, {sum(s['crossings'] for s in long_run)} crossings")
    print("host_rss_bytes initial first last peak", long_run[0]["initial_bytes"], rss[0], rss[-1], max(rss))


if __name__ == "__main__":
    with table(Path(sys.argv[1]), "rt") as stream:
        report(*read_runs(csv.reader(stream)))
