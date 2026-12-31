"""Recheck all timed rows, sum retries by target and retain process tails."""
import csv
from math import ceil
from pathlib import Path
from statistics import median
import sys
from series import ARMS, CASES, CLOCKS, ROOT, order, read, verify


def windows(scenario):
    if scenario == "natural-slow":
        return [("full", 0, 480)]
    fly = scenario == "natural-fly"
    ranges = [("short", 0, 1200 if fly else 181), ("full", 0, 1800),
              ("opening", 0, 60), ("middle", 60, 600), ("late", 600, 1800)]
    if fly:
        ranges.append(("clean", 0, 600))
    return ranges


def summary(rows, key, lo, hi):
    costs = [0] * (hi - lo)
    for r in rows:
        tick = int(r["tick"])
        if lo <= tick < hi:
            costs[tick - lo] += sum(int(r[k + "_ns"]) for k in key.split("+"))
    ordered = sorted(costs)
    percentile = lambda p: ordered[ceil(p * len(costs) / 100) - 1]
    return {"sum": sum(costs), "p95": percentile(95), "p99": percentile(99),
            "peak": max(costs), "tick": lo + costs.index(max(costs)),
            "over60": sum(c * 60 > 10**9 for c in costs),
            "over30": sum(c * 30 > 10**9 for c in costs)}


def save(path, rows):
    with path.open("x") as f:
        writer = csv.DictWriter(f, fieldnames=rows[0].keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def paired(by_block):
    keys = sorted({key for _, _, key in by_block})
    out = []
    for scenario, window, field in keys:
        key = scenario, window, field
        a, b = ([by_block[block, arm, key] for block in range(6)] for arm in ARMS)
        delta = [100 * (1 - trial / base) if base else None for base, trial in zip(a, b)]

        def savings(pairs):
            return "" if None in pairs else round(median(pairs), 3)

        first = (CASES.index(scenario) % 2)
        out.append(dict(scenario=scenario, window=window, metric=field,
                        stock_ns=median(a), pages_ns=median(b),
                        saving=savings(delta),
                        stock_first=savings(delta[first::2]),
                        pages_first=savings(delta[1-first::2]),
                        worst_stock_ns=max(a), worst_pages_ns=max(b)))
    return out


def reduce(folder, output):
    by_block, processes, snapshots = {}, [], []
    for block, _, scenario, arm, index in order():
        path = folder / str(index)
        verify(path, scenario, True)
        rows = read(path / "calls.csv")
        info = dict(block=block, arm=arm, scenario=scenario, launch=index)
        for scope, lo, hi in windows(scenario):
            for clock in ("step", "publish", "step+publish"):
                stats = summary(rows, clock, lo, hi)
                processes.append(dict(**info, window=scope, clock=clock, **stats))
                for k in ("sum", "p95", "p99", "peak"):
                    key = (scenario, scope, clock + "." + k)
                    by_block[block, arm, key] = stats[k]
        for r in read(path / "reads.csv"):
            snapshots.append(dict(**info, **r))
            for clock in CLOCKS:
                key = (scenario, "read-" + r["tick"], clock)
                by_block[block, arm, key] = int(r[clock])
    output.mkdir()
    save(output / "process.csv", processes)
    save(output / "reads.csv", snapshots)
    save(output / "summary.csv", paired(by_block))


if __name__ == "__main__":
    reduce(ROOT / "series/runs", Path(sys.argv[1]))
