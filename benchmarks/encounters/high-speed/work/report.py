"""Recompute the paired summaries and verify the archived work and trace rows."""
import csv
from collections import defaultdict
import io
from math import ceil, isfinite
from pathlib import Path
from statistics import median
import sys
from zipfile import ZipFile

from paired import CASES
from secondary import CASES as SMALL

ARMS = ("stock", "cache", "patch", "both")
FIXED = {"500": (32, 33), "250": (45, 101, 102), "fly": (760,)}
REPEATS = {"first": 5, "four": 2}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def save(folder, name, rows):
    header = dict.fromkeys(k for row in rows for k in row)
    with (folder / name).open("w") as f:
        w = csv.DictWriter(f, fieldnames=header, lineterminator="\n")
        w.writeheader()
        w.writerows(rows)


def metrics(case, series):
    ordered = sorted(series)
    rank = lambda p: ordered[ceil(p * len(series)) - 1]
    peak = max(series)
    return dict(total=sum(series), p95=rank(.95), p99=rank(.99),
                peak=peak, worst_tick=series.index(peak),
                over16_67=sum(t > 16.67 for t in series),
                over33_33=sum(t > 33.33 for t in series),
                over_budget=sum(t > 1000 / 60 for t in series),
                **{f"t{i}": series[i] for i in FIXED[case]})


def main(archive, out):
    out.mkdir(parents=True, exist_ok=True)
    blocks, summaries = [], []
    work, ref, small = {}, {}, {}
    cells = defaultdict(lambda: defaultdict(list))
    with ZipFile(archive) as z:
        def rows(key):
            return list(csv.DictReader(io.StringIO(z.read(key).decode())))

        for case, args in CASES.items():
            trace = z.read(f"base-trace/{case}.trace")
            digest = rows(f"base-trace/{case}.trace")
            require([int(r["tick"]) for r in digest] == list(range(int(args[-1]))), case)
            for name in ("base", *ARMS[1:]):
                for suffix in ("trace", "one"):
                    key = f"{name}-{suffix}/{case}.trace"
                    require(trace == z.read(key), key)
            work[case] = digest
        small_trace = rows("base-small-4.csv")
        for arm in ("base", *ARMS[1:]):
            for workers in (1, 4):
                key = f"{arm}-small-{workers}.csv"
                require(rows(key) == small_trace, key)

        for cohort, n in REPEATS.items():
            arms = ARMS[:2] if cohort == "first" else ARMS
            for b in range(13):
                for arm in arms:
                    def record(case, values):
                        blocks.append(dict(cohort=cohort, case=case, block=b, arm=arm,
                                           **{k: round(v, 8) for k, v in values.items()}))
                        if b:
                            for k, v in values.items():
                                cells[cohort, case, k][arm].append(v)

                    for case in CASES:
                        key = f"{cohort}/{b:02}-{case}-{arm}.csv"
                        data = rows(key)
                        series = [float(r.pop("step_ms")) for r in data]
                        require(all(isfinite(v) and v >= 0 for v in series), key)
                        require([r["tick"] for r in data] == [r["tick"] for r in work[case]], key)
                        require(ref.setdefault(case, data) == data, key)
                        record(case, metrics(case, series))

                    key = f"{cohort}/{b:02}-small-{arm}.csv"
                    runs = defaultdict(list)
                    data = rows(key)
                    require(len(data) == len(small_trace) * n, key)
                    for r in data:
                        case, run, tick = r["case"], int(r["run"]), int(r["tick"])
                        v = int(r["step_ns"]) * 1e-6
                        require(0 <= run < n and tick == len(runs[case, run]) and v > 0, key)
                        runs[case, run].append(v)
                        reference = small.setdefault((case, tick), next(
                            s for s in small_trace if s["case"] == case and int(s["tick"]) == tick
                        ))
                        require(all(r[k] == val for k, val in reference.items()
                                    if k not in ("run", "step_ns", "state")), key)
                        require(r["limited"] == "false", key)
                    for case in SMALL:
                        x = [runs[case, i] for i in range(n)]
                        length = 3 if case == "ground-clear" else 4 if case.startswith("ground-") else 5
                        require(all(len(row) == length for row in x), key)
                        record(case, dict(total=median(map(sum, x)), peak=median(map(max, x)),
                                          **{f"t{i}": median(t) for i, t in enumerate(zip(*x))}))

    for (cohort, case, metric), values in cells.items():
        if metric == "worst_tick":
            continue
        pairs = [("stock", arm) for arm in values if arm != "stock"]
        if cohort == "four":
            pairs += [("cache", "both"), ("patch", "both")]
        for a, b in pairs:
            x, y = values[a], values[b]
            require(len(x) == len(y) == 12, (case, a, b))
            pct = not metric.startswith("over")
            delta = sorted(100 * (1 - v / u) if pct else u - v for u, v in zip(x, y))
            summaries.append(dict(cohort=cohort, case=case, metric=metric, reference=a, arm=b,
                                  ref_median=round(median(x), 6), arm_median=round(median(y), 6),
                                  units="percent" if pct else "ticks",
                                  paired_saving=round(median(delta), 4), low=round(delta[2], 4),
                                  high=round(delta[9], 4), wins=sum(v > 0 for v in delta)))

    save(out, "blocks.csv", blocks)
    save(out, "changes.csv", summaries)
    save(out, "ticks.csv", [dict(case=c, **row, state=t["state"]) for c in CASES
                            for row, t in zip(ref[c], work[c], strict=True)])
    save(out, "small.csv", small_trace)


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
