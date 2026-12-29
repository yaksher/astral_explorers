"""Verify the raw runs against the allocation observer and publish compact evidence."""
import csv
import gzip
import io
import math
from pathlib import Path
import random
from statistics import median
import sys

from run import ARMS, PRIMARY, SEED, cases, equal, records, schedule


def save(path, rows):
    buf = io.StringIO()
    writer = csv.DictWriter(buf, list(rows[0]), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    data = buf.getvalue().encode()
    path.write_bytes(gzip.compress(data, mtime=0) if path.suffix == ".gz" else data)


def check_state(row, expected, case):
    if "step_ms" in row:
        mapping = {"tick": "step", "parts_lost": "lost", "coupled_steps": "coupled"}
        for key in ("tick", "trials", "refinements", "casts", "coupled_steps", "debris",
                    "edits", "hits", "parts_lost", "status"):
            equal(row[key], expected[mapping.get(key, key)], (case, key))
        for k, ref, digits in (("time_s", "end_s", 9), ("altitude_m", "altitude_m", 3),
                                ("surface_m_s", "surface_mps", 3)):
            equal(row[k], f"{float(expected[ref]):.{digits}f}", (case, k))
    else:
        for k in row.keys() - {"wall_ns", "cpu_ns"}:
            equal(row[k], expected[k], (case, k))


def export(obs, clocks, out):
    out.mkdir()
    for name in ("streams", *ARMS):
        (out / f"{name}.csv").write_bytes((obs / f"{name}.csv").read_bytes())
    checks, observed, totals = {}, [], []
    for name, n, hz in cases():
        for arm in ARMS:
            rows = records(obs / f"{arm}-{name}-{hz}.csv", n)
            checks[name, hz, arm] = rows
            keys = dict(case=name, hz=hz, arm=arm)
            observed.extend(dict(**keys, **r) for r in rows)
            sums = {k: sum(int(r[k]) for r in rows)
                    for k in rows[0] if k.endswith(("_bytes", "_calls"))}
            summary = {k: rows[-1][k] for k in ("end_s", "hits", "lost", "debris", "edits")}
            totals.append(dict(**keys, steps=n, **summary, **sums))
    save(out / "observed.csv.gz", observed)
    save(out / "allocations.csv", totals)
    data, fixed = [], {}
    for block, name, n, hz, order in schedule():
        for arm in order:
            key = f"{block:02}-{name}-{hz}-{arm}"
            rows = records(clocks / f"{key}.csv", n)
            for row, ref in zip(rows, checks[name, hz, arm], strict=True):
                check_state(row, ref, key)
                work = {k: v for k, v in row.items() if k not in ("step_ms", "wall_ns", "cpu_ns")}
                idx = name, hz, ref["step"]
                equal(work, fixed.setdefault(idx, work), idx)
                ns = (round(float(row["step_ms"]) * 1e6) if "step_ms" in row
                      else int(row["wall_ns"]))
                data.append(dict(block=block, case=name, hz=hz, arm=arm,
                                 step=ref["step"], wall_ns=ns, cpu_ns=row.get("cpu_ns", "")))
    save(out / "timings.csv.gz", data)
    save(out / "primary.csv.gz", [dict(case=name, **values)
         for (name, _, _), values in fixed.items() if name in PRIMARY])


def percentile(values, rank):
    return sorted(values)[math.ceil(rank * len(values) / 100) - 1]


def report(out):
    # One series per process. Keep the clock order and every first step.
    with gzip.open(out / "timings.csv.gz", "rt") as src:
        rows = iter(csv.DictReader(src))
        results, paired = [], {}
        for block, name, n, hz, order in schedule():
            for arm in order:
                ms = []
                for step in range(n):
                    row = next(rows)
                    equal((int(row["block"]), row["case"], int(row["hz"]), row["arm"],
                           int(row["step"])), (block, name, hz, arm, step), "clock order")
                    value = int(row["wall_ns"])
                    if value <= 0:
                        raise ValueError("nonpositive duration")
                    ms.append(value / 1e6)
                peak = max(ms)
                metrics = dict(total=sum(ms), p95=percentile(ms[1:], 95),
                               p99=percentile(ms[1:], 99), peak=peak)
                paired.setdefault((name, hz, block), {})[arm] = metrics
                results.append(dict(case=name, hz=hz, block=block, arm=arm, first=order[0],
                                    **{k: round(v, 6) for k, v in metrics.items()},
                                    worst_tick=ms.index(peak),
                                    over16=sum(x > 16.67 for x in ms),
                                    over33=sum(x > 33.33 for x in ms),
                                    t32=ms[32] if name == "500" else "",
                                    t33=ms[33] if name == "500" else ""))
        equal(next(rows, None), None, "unexpected clock row")
    save(out / "blocks.csv", results)
    rng = random.Random(SEED)
    intervals = []
    for name in PRIMARY:
        pairs = [paired[name, 60, block] for block in range(12)]
        resamples = [rng.choices(range(12), k=12) for _ in range(10000)]
        for metric in ("total", "p95", "p99", "peak"):
            changes = [100 * (p["reuse"][metric] / p["stock"][metric] - 1) for p in pairs]
            boot = [median(changes[i] for i in indexes) for indexes in resamples]
            intervals.append(dict(case=name, metric=metric,
                stock_ms=round(median(p["stock"][metric] for p in pairs), 4),
                reuse_ms=round(median(p["reuse"][metric] for p in pairs), 4),
                change_pct=round(median(changes), 2),
                lo95=round(percentile(boot, 2.5), 2), hi95=round(percentile(boot, 97.5), 2)))
    save(out / "intervals.csv", intervals)


if __name__ == "__main__":
    if len(sys.argv) == 4:
        export(*map(Path, sys.argv[1:]))
    elif len(sys.argv) != 2:
        raise SystemExit("use reduce.py [observations clocks] destination")
    report(Path(sys.argv[-1]))
