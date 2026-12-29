"""Recheck cold traces and every timing payload before computing paired savings."""
import csv
from collections import defaultdict
from itertools import combinations
from math import isfinite
from pathlib import Path
import random
from statistics import median
import sys
import zipfile

from run import BLOCKS, CASES, PILOT, SEED, schedule
from report import SMALL, metrics, require, save

WORK = Path(__file__).resolve().parent.parent / "work"


def read(p):
    return list(csv.DictReader(p.read_text().splitlines()))


def cold(folder):
    ref = {}
    ticks = read(WORK / "ticks.csv")
    small = read(WORK / "small.csv")
    for case in [*CASES, "small"]:
        rows = (small if case == "small" else
                [dict(tick=r["tick"], state=r["state"]) for r in ticks if r["case"] == case])
        for arm in PILOT:
            for threads in (1, 4):
                key = f"{arm}-{threads}-{case}.csv"
                require(read(folder / key) == rows, key)
        ref[case] = ([{k: v for k, v in r.items() if k not in ("run", "step_ns", "state")}
                      for r in small] if case == "small" else
                     [{k: v for k, v in r.items() if k not in ("case", "state")}
                      for r in ticks if r["case"] == case])
    return ref


def check(folder, stem, case, ref):
    rows = read(folder / (stem + ".csv"))
    if case != "small":
        values = [float(r.pop("step_ms")) for r in rows]
        require(rows == ref and all(isfinite(t) and t >= 0 for t in values), stem)
        yield case, metrics(case, values)
        return
    series = defaultdict(list)
    seen = [[], []]
    for row in rows:
        run, ns = int(row.pop("run")), int(row.pop("step_ns"))
        require(run in (0, 1) and ns > 0 and row.pop("state") == "0" * 16, stem)
        seen[run].append(row)
        series[row["case"], run].append(ns / 1e6)
    require(seen == [ref, ref], stem)
    for case in SMALL:
        runs = [series[case, i] for i in range(2)]
        values = [v for ticks in runs for v in ticks]
        peak = median(map(max, runs))
        # Each trajectory has only 3 to 5 steps. Both nearest ranks select
        # the maximum. Retain the raw worst step and sum misses across runs.
        yield case, dict(total=median(map(sum, runs)), peak=peak, p95=peak, p99=peak,
                         worst_tick=values.index(max(values)) % len(runs[0]), max_step=max(values),
                         over16_67=sum(t > 16.67 for t in values),
                         over33_33=sum(t > 33.33 for t in values),
                         over_budget=sum(t > 1000 / 60 for t in values),
                         **{f"t{i}": median(t) for i, t in enumerate(zip(*runs, strict=True))})


def ranks(n):
    # A bootstrap draw of the median of an even number of paired differences
    # only needs the middle two indices of a sorted resample. Reuse the
    # random ranks for each marginal interval. No individual tick resampling.
    rng = random.Random(SEED + n)
    for _ in range(10_000):
        s = sorted(rng.choices(range(n), k=n))
        yield s[n // 2 - 1], s[n // 2]


def analyze(root, out, arms, ref):
    n = BLOCKS[len(arms)]
    blocks, effects = [], []
    cells = defaultdict(lambda: defaultdict(list))
    folder = root / ("pilot" if n == 12 else "confirm")
    log = (root / (folder.name + ".log")).read_text().splitlines()
    stems = [f"{b:02}-{case}-{a}" for b, case, a in schedule(arms)]
    require([r.split()[1] for r in log] == stems, folder)
    for b, name, arm in schedule(arms):
        stem = f"{b:02}-{name}-{arm}"
        for case, values in check(folder, stem, name, ref[name]):
            blocks.append(dict(case=case, block=b, arm=arm,
                               **{k: round(v, 8) for k, v in values.items()}))
            if b:
                for k, v in values.items():
                    cells[case, k][arm].append(v)
    draw = list(ranks(n))
    for (case, metric), paired in cells.items():
        if metric == "worst_tick":
            continue
        for a, b in combinations(arms, 2):
            x, y = paired[a], paired[b]
            require(len(x) == len(y) == n, (case, metric))
            pct = not metric.startswith("over")
            delta = sorted(100 * (1 - v / u) if pct else u - v for u, v in zip(x, y))
            boot = sorted((delta[i] + delta[j]) * .5 for i, j in draw)
            effects.append(dict(case=case, metric=metric, ref=a, arm=b, n=n,
                                reference=round(median(x), 6), updated=round(median(y), 6),
                                units="percent" if pct else "ticks",
                                saving=round(median(delta), 4), low=round(boot[249], 4),
                                high=round(boot[9749], 4), wins=sum(d > 0 for d in delta)))
    save(out, folder.name + "-blocks.csv", blocks)
    save(out, folder.name + "-effects.csv", effects)


def main(root, out, best=None):
    out.mkdir(exist_ok=True, parents=True)
    ref = cold(root / "cold")
    analyze(root, out, PILOT, ref)
    if best:
        require(best in PILOT[1:], best)
        analyze(root, out, ("stock", best), ref)


if __name__ == "__main__":
    source = Path(sys.argv[1])
    main(zipfile.Path(source) if source.is_file() else source, Path(sys.argv[2]), *sys.argv[3:])
