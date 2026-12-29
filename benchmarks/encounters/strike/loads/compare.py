"""Recheck all trajectories, release work and order before computing the paired pilot."""
from collections import Counter, defaultdict
import csv
from datetime import datetime
from statistics import median
from pathlib import Path
import sys
import zipfile

from driver import ARMS, CASES, FAST, SMALL, schedule

sys.path.insert(0, str(FAST / "stencil"))
import analyze
from analyze import check, ranks, read, require, save
from phase import summarize

N = 12
# Use the previous exact comparison rules, plus the grazing ridge.
analyze.SMALL = SMALL
GROUPS = [*CASES, "small"]


def references(root):
    ref = {}
    with zipfile.ZipFile(FAST / "combined/raw.zip") as old:
        for case in GROUPS:
            previous = read(zipfile.Path(old) / f"trace/combined-4-{case}.csv")
            cold = read(root / f"cold/stock-4-{case}.csv")
            require(previous == cold[:len(previous)], case)
            if case == "small":
                require([r["case"] for r in cold[len(previous):]] == ["ground-ridge"] * 4, case)
                require(all(r["limited"] == "false" for r in cold), case)
                ref[case] = [{k: v for k, v in r.items() if k not in ("run", "step_ns", "state")}
                             for r in cold]
            else:
                require(len(previous) == len(cold) == int(CASES[case][-1]), case)
                ref[case] = read(root / f"payload/stock-4-{case}.csv")
            for arm in ARMS:
                for n in (1, 2, 4, 5):
                    key = f"{arm}-{n}-{case}.csv"
                    require(read(root / "cold" / key) == cold, key)
                    if case != "small":
                        require(read(root / "payload" / key) == ref[case], key)
    return ref


def count_storage(root, out):
    # The final line of stderr is the stock example's own timing summary.
    # This is an instrumented run. Read counts only, never those clocks.
    rows = []
    for name, args in CASES.items():
        folder = root / "storage"
        require((folder / f"{name}.trace").read_bytes() ==
                (root / "cold" / f"stock-4-{name}.csv").read_bytes(), name)
        lines = (folder / f"{name}.log").read_text().splitlines()
        require(len(lines) == int(args[-1]) + 2 and "worst_tick" in lines[-1], name)
        for tick, row in enumerate(csv.DictReader(lines[:-1])):
            r = {k: int(v) for k, v in row.items()}
            requested = sum(v for k, v in r.items() if k.startswith("n"))
            require(tick == r["tick"] and requested <= r["calls"] and
                    r["heap_buffers"] <= r["n33_plus"], (name, tick))
            rows.append(dict(case=name, **r, inactive=r["calls"] - requested))
    save(out, "storage.csv", rows)


def compare(root, out):
    out.mkdir(parents=True, exist_ok=True)
    ref = references(root)
    log = (root / "pilot/order.log").read_text().splitlines()
    expected = [f"{b:02}-{case}-{arm}" for b, case, arm in schedule(N)]
    require([r.split()[1] for r in log] == expected, "process order")
    stamps = [datetime.fromisoformat(r.split()[0]) for r in log]
    require(stamps == sorted(stamps), "clock")
    blocks, effects, summaries = [], [], []
    cases = defaultdict(lambda: defaultdict(dict))
    for b, name, arm in schedule(N):
        stem = f"{b:02}-{name}-{arm}"
        for case, v in check(root / "pilot", stem, name, ref[name]):
            blocks.append(dict(case=case, block=b, arm=arm,
                               **{k: round(x, 8) for k, x in v.items()}))
            if b:
                cases[case][b][arm] = v
    require(set(cases) == set(CASES) | set(SMALL), "incomplete cases")
    draws = list(ranks(N))
    for case, pairs in cases.items():
        require(set(pairs) == set(range(1, N + 1)), case)
        order = [next(iter(p)) for p in pairs.values()]
        require(Counter(order) == {a: N // 2 for a in ARMS}, case)
        for arm in ARMS:
            rows = [p[arm] for p in pairs.values()]
            metric = "peak" if case in CASES else "max_step"
            slow = max(pairs, key=lambda i: pairs[i][arm][metric])
            worst = pairs[slow][arm]
            summary = {k: round(median(r[k] for r in rows), 6)
                       for k in ("total", "p95", "p99", "peak")}
            summary.update({k: sum(r[k] for r in rows)
                            for k in ("over16_67", "over33_33", "over_budget")})
            counts = sorted(Counter(r["worst_tick"] for r in rows).items())
            summaries.append(dict(case=case, arm=arm, **summary, maximum=worst[metric],
                                  block=slow, tick=worst["worst_tick"],
                                  worst_tick_counts=" ".join(f"{k}:{n}" for k, n in counts)))
        for k in pairs[1]["stock"]:
            if k == "worst_tick":
                continue
            base, updated = [[p[a][k] for p in pairs.values()] for a in ARMS]
            counts = k.startswith("over")
            delta = [x - y if counts else 100 * (1 - y / x)
                     for x, y in zip(base, updated, strict=True)]
            ordered = sorted(delta)
            boot = sorted((ordered[i] + ordered[j]) / 2 for i, j in draws)
            effects.append(dict(case=case, metric=k, n=len(delta),
                                stock=round(median(base), 6), trial=round(median(updated), 6),
                                units="ticks" if counts else "percent",
                                saving=round(median(delta), 4), low=round(boot[249], 4),
                                high=round(boot[9749], 4), wins=sum(v > 0 for v in delta),
                                **{a + "_first": round(median(v for v, first in zip(delta, order)
                                                            if first == a), 4) for a in ARMS}))
    save(out, "blocks.csv", blocks)
    save(out, "summary.csv", summaries)
    save(out, "effects.csv", effects)
    summarize(root, out)
    count_storage(root, out)


if __name__ == "__main__":
    source, destination = map(Path, sys.argv[1:])
    compare(zipfile.Path(source) if source.is_file() else source, destination)
