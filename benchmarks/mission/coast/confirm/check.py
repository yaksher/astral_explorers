"""Verify saved process estimates and print paired results by launch order."""
import csv
import gzip
from pathlib import Path
import random
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from paired import ARMS, CRASH, SEED, WINDOWS, order, require

MISSION = {"lune": 123469, "formation": 145, "closing": 91, "impact": 68, "avoid": 234}
MISSION.update({f"{lo}-{hi}": hi - lo + 1 for lo, hi in WINDOWS})
METRICS = ("total_ns", "p50_ns", "p95_ns", "p99_ns", "max_ns")


def rows(name):
    with gzip.open(HERE / (name + ".csv.gz"), "rt") as source:
        return list(csv.DictReader(source))


def first_arms():
    with (HERE.parent / "pilot/order.csv").open() as source:
        pins = {(r["arm"], r["case"] == "mission"): r["sha256"] for r in csv.DictReader(source)}
    first = {}
    for row, plan in zip(rows("order"), order(30, 68), strict=True):
        block, case, arm = int(row["block"]), row["case"], row["arm"]
        require((block, case, arm) == plan, row)
        require(row["sha256"] == pins[arm, case == "mission"], row)
        first.setdefault((block, case), arm)
    return first


def load():
    tails = {}
    for r in rows("tails"):
        key = int(r["block"]), r["case"], r["arm"]
        require(key not in tails, key)
        tails[key] = int(r["tick32_ns"]), int(r["tick33_ns"])
    require(len(tails) == 408, "missing tick observations")
    data = {}
    for r in rows("blocks"):
        n, case, clock, arm = int(r["block"]), r["case"], r["clock"], r["arm"]
        if case in MISSION:
            require(clock in ("elapsed_ns", "thread_ns") and 0 <= n <= 30, r)
            ticks = MISSION[case]
        else:
            require(clock == "elapsed_ns" and 0 <= n <= 68, r)
            speed = case.removesuffix("-warm")
            ticks = int(CRASH[speed][-1]) - (0 if case == speed else 30)
            if n:
                times = tails[n, speed, arm]
                for limit, column in ((16670000, "over_16_67"), (33330000, "over_33_33")):
                    require(sum(x > limit for x in times) == int(r[column]), r)
                require(max(times) <= int(r["max_ns"]), r)
                if speed == "500":
                    require(r["worst_tick"] == "32" and int(r["max_ns"]) == times[0], r)
        key = case, clock, n, arm
        require(key not in data and arm in ARMS and ticks == int(r["ticks"]), r)
        data[key] = r
    require(len(data) == 2192, "missing process rows")
    return data


def resamples(sizes):
    rng = random.Random(SEED)
    return {n: [[int(rng.random() * n) for _ in range(n)] for _ in range(10000)] for n in sizes}


def interval(values, draws):
    boot = sorted(median(map(values.__getitem__, draw)) for draw in draws[len(values)])
    return median(values), boot[249], boot[9749]


def main():
    first, data = first_arms(), load()
    full, split = resamples((30, 68)), resamples((15, 34))
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow("case clock metric first pairs saving_pct lo95_pct hi95_pct".split())
    pending = {(case, clock, m) for case, clock, _, _ in data for m in METRICS}
    with (HERE / "effects.csv").open() as source:
        for row in csv.DictReader(source):
            case, clock, metric = row["case"], row["clock"], row["metric"]
            pending.remove((case, clock, metric))
            group = "mission" if case in MISSION else case.removesuffix("-warm")
            count = 30 if group == "mission" else 68
            require(int(row["pairs"]) == count, row)
            indices = range(1, count + 1)
            a, b = ([int(data[case, clock, n, arm][metric]) for n in indices] for arm in ARMS)
            require([median(a), median(b)] == [float(row[arm + "_ns"]) for arm in ARMS], row)
            savings = [100 * (x - y) / x for x, y in zip(a, b)]
            for field, v in zip(("saving_pct", "lo95_pct", "hi95_pct"), interval(savings, full)):
                require(abs(float(row[field]) - v) < 0.000501, row)
            if metric in ("total_ns", "p95_ns", "p99_ns"):
                for arm in ARMS:
                    part = [v for n, v in enumerate(savings, 1) if first[n, group] == arm]
                    require(2 * len(part) == count, (group, arm))
                    out.writerow([case, clock, metric, arm, len(part),
                                  *(f"{v:.3f}" for v in interval(part, split))])
    require(not pending, pending)


if __name__ == "__main__":
    main()
