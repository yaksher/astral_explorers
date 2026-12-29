"""Verify pilot records and publish exact per-tick costs and paired statistics."""
import argparse
import csv
import hashlib
import math
from pathlib import Path
import random
import statistics

from compare import ARMS, CASES
from accepted import summarize

GROUND = ("normal", "oblique", "ridge")


def records(path):
    with path.open() as stream:
        return list(csv.DictReader(stream))


def write(path, rows):
    with path.open("w") as stream:
        writer = csv.DictWriter(stream, rows[0], lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def observed(root, out):
    """Recheck the hashes, including all probes, before summarizing counts."""
    accepted, traces = [], []
    for case, command in CASES.items():
        ticks = int(command.split()[-1])
        probe = root / "probe/all"
        payload = (probe / f"{case}.trace").read_bytes()
        assert len(payload.splitlines()) == ticks + 1
        other = "spin" if case in GROUND else "baseline"
        for name in (other, "audit"):
            assert payload == (root / name / f"{case}.trace").read_bytes()
        for block in range(2):
            for arm in ARMS:
                assert payload == (root / "check" / f"{case}-{block}-{arm}.csv").read_bytes()
        with (root / "audit" / f"{case}.log").open() as f:
            calls = [line.strip().split(",") for line in f if line.startswith("bound,")]
        assert [int(t) for _, t, n in calls] == list(range(ticks))
        starts = [int(n) for _, t, n in calls]
        for row in summarize(case, probe / f"{case}.log"):
            t = row["tick"]
            row["audit_all_attempts"] = sum(starts) if t == "all" else starts[int(t)]
            accepted.append(row)
        traces.append(dict(case=case, ticks=ticks, sha256=hashlib.sha256(payload).hexdigest(),
                           cross_check=other))
    write(out / "accepted.csv", accepted)
    write(out / "traces.csv", traces)
    eligibility = []
    for case in GROUND:
        with (root / "spin" / f"{case}.log").open() as f:
            rows = [r for r in csv.reader(f) if r[0].isdigit() and r[8] == "1"
                    and r[4] == r[6] and r[15] == "1"]
        assert len(rows) == next(r["turn_one"] for r in accepted
                                 if r["case"] == case and r["tick"] == "all")
        free = [r for r in rows if r[16:18] == ["1", "1"]]
        eligibility.append(dict(case=case, singleton_turns=len(rows), coast_zero_torque=len(free),
                                also_axial=sum(r[18] == "1" for r in free)))
    write(out / "eligibility.csv", eligibility)


def clocks(root, out):
    src = root / "clock"
    builds = records(src / "builds.csv")
    assert builds == records(root / "check/builds.csv")
    assert len(set(row["sha256"] for row in builds)) == len(ARMS)
    for row in builds:
        binary = (root / row["arm"] / "saturn_crash").read_bytes()
        assert hashlib.sha256(binary).hexdigest() == row["sha256"]
    write(out / "builds.csv", builds)
    order = records(src / "order.csv")
    write(out / "order.csv", order)
    series, state = [], []
    for case, command in CASES.items():
        ticks = int(command.split()[-1])
        rows = [dict(case=case, tick=t) for t in range(ticks)]
        previous = None
        for item in order:
            if item["case"] != case:
                continue
            for name in ARMS:
                block = item["block"]
                trace = records(src / f"{case}-{block}-{name}.csv")
                assert len(trace) == ticks
                for i, r in enumerate(trace):
                    assert int(r["tick"]) == i
                    rows[i][f"{name}_{block}"] = r.pop("step_ms")
                assert previous is None or previous == trace
                previous = trace
        assert all(float(p["time_s"]) < float(q["time_s"]) for p, q in zip(previous, previous[1:]))
        state.append(dict(case=case, **previous[-1]))
        series.extend(rows)
    write(out / "series.csv", series)
    write(out / "final.csv", state)


def quantile(values, p):
    return sorted(values)[math.ceil(p * len(values)) - 1]


def measure(values):
    return dict(total=sum(values), p95=quantile(values, .95), p99=quantile(values, .99),
                peak=max(values), worst_tick=values.index(max(values)),
                over1=sum(t > 1000 / 60 for t in values),
                over2=sum(t > 2000 / 60 for t in values),
                **({"t32": values[32], "t33": values[33]} if len(values) > 33 else {}))


def paired(out):
    """Can also be run directly on the published order and series."""
    order, raw = records(out / "order.csv"), records(out / "series.csv")
    rng = random.Random(230868)
    median = statistics.median
    blocks, summary, drift = [], [], []
    for case, command in CASES.items():
        first = [r["first"] for r in order if r["case"] == case]
        n = len(first)
        assert n and all(first.count(arm) == n / 2 for arm in ARMS)
        rows = [r for r in raw if r["case"] == case]
        assert [int(r["tick"]) for r in rows] == list(range(int(command.split()[-1])))
        pairs = []
        for i in range(n):
            pair = {}
            for arm in ARMS:
                stats = measure([float(r[f"{arm}_{i}"]) for r in rows])
                pair[arm] = stats
                blocks.append(dict(case=case, block=i, arm=arm, first=first[i],
                                   **{k: round(v, 6) for k, v in stats.items()}))
            pairs.append(pair)
        for arm in ARMS:
            total = [p[arm]["total"] for p in pairs]
            drift.append(dict(case=case, arm=arm, early=round(median(total[:n//2]), 6),
                              late=round(median(total[n//2:]), 6),
                              first=round(median(v for i, v in enumerate(total) if first[i] == arm), 6),
                              second=round(median(v for i, v in enumerate(total) if first[i] != arm), 6)))
        for key in pairs[0]["stock"]:
            if key == "worst_tick":
                continue
            a, b = ([p[arm][key] for p in pairs] for arm in ARMS)
            count = key in ("over1", "over2")
            change = [x - y if count else (1 - y / x) * 100 for x, y in zip(a, b)]
            boot = [median(rng.choices(change, k=n)) for _ in range(5000)]
            summary.append(dict(case=case, metric=key, stock=round(median(a), 6),
                                trial=round(median(b), 6), gain=round(median(change), 4),
                                lo=round(quantile(boot, .025), 4), hi=round(quantile(boot, .975), 4)))
    write(out / "blocks.csv", blocks)
    write(out / "summary.csv", summary)
    write(out / "drift.csv", drift)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("out", type=Path)
    p.add_argument("--root", type=Path, help="regenerate from local captures")
    opt = p.parse_args()
    if opt.root:
        opt.out.mkdir(parents=True)
        observed(opt.root, opt.out)
        clocks(opt.root, opt.out)
    paired(opt.out)
