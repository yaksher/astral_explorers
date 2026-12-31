"""Join already captured copy-pilot requests to the clock-free four-worker screen."""
import argparse
import csv
import gzip
import hashlib
from collections import Counter, defaultdict
from pathlib import Path
from statistics import median

from reduce import KEYS, rows, write


HERE = Path(__file__).resolve().parent
ORDER = "378108b7d8cbe5eb68423bbc1518956f9adb374f8dd2b9fd3a3ca669a1584dd8"
PINS = {
    "stock-release": "060dfbf652dc35a22ed59d2cdba883d987869caa9e5966bafa68801059c5ef5c",
    "paged-release": "140c69c1e9b18a252de0ad85b8c72df087fad38ea609751c9cb3f636682028d2",
}


def join(reference, readings, timed):
    """Keep call alignment until all clocks, work and available states match."""
    totals = defaultdict(Counter)
    for i, (query, row) in enumerate(zip(reference, readings, strict=True)):
        fields = KEYS[:-1] if timed and i + 1 < len(reference) else KEYS
        assert all(query[k] == row[k] for k in fields), (i, fields)
        if timed and i + 1 < len(reference):
            assert row["state"] == "0" * 16
        entry = totals[int(row["tick"])]
        assert int(row["call"]) == entry["calls"]
        entry["calls"] += 1
        for k in ("visits", "dense_visits", "groups", "avoid", "serial_avoid", "last_avoid"):
            entry[k] += int(query[k])
        for k in ("step_ns", "publish_ns"):
            value = int(row[k])
            assert value >= 0 and (timed or value == 0)
            entry[k] += value
    assert sorted(totals) == list(range(1800))
    assert not timed or any(t["step_ns"] > 0 for t in totals.values())
    return totals


def rank(info, queries, runs, key, limit):
    def charge(row):
        return row["step_ns"] + (row["publish_ns"] if key == "combined" else 0)

    costs = {i: [charge(run[i]) for run in runs] for i in range(limit)}
    typical = {i: median(values) for i, values in costs.items()}
    order = sorted(typical, key=typical.get, reverse=True)
    tail = order[:(limit + 99) // 100]
    top_skip = max(range(limit), key=lambda i: queries[i]["avoid"])
    heavy = [i for i in range(limit) if queries[i]["avoid"] >= 1_000_000]
    dense = [i for i in range(limit) if queries[i]["dense_visits"] > 0]
    ordinary = [i for i in range(limit) if queries[i]["dense_visits"] == 0]
    out = []
    for group, ids in [("all", range(limit)), ("ordinary", ordinary), ("dense", dense),
                       ("million", heavy), ("slowest_1pct", tail), ("peak_cost", [order[0]]),
                       ("peak_skip", [top_skip])]:
        if not ids:
            continue
        slowest = max(ids, key=typical.get)
        values = [t for i in ids for t in costs[i]]
        work = Counter()
        for i in ids:
            work.update(queries[i])
        out.append(dict(**info, clock=key, targets=limit, group=group, count=len(ids),
                        calls=work["calls"], visits=work["visits"], dense_visits=work["dense_visits"],
                        avoid=work["avoid"], groups=work["groups"],
                        serial_plus_last_skip=work["serial_avoid"] + work["last_avoid"],
                        slowest_tick=slowest, rank=order.index(slowest) + 1,
                        median_ns=median(typical[i] for i in ids), slowest_median_ns=typical[slowest],
                        worst_ns=max(values), samples_over_60hz=sum(t * 60 > 10**9 for t in values),
                        samples_over_30hz=sum(t * 30 > 10**9 for t in values),
                        sum_ns=sum(values), all_targets_ns=sum(sum(v) for v in costs.values())))
    return out


def mask_bounds(buckets, copied_bytes):
    """At most seven ungrouped runs per copied bucket, 48 bytes per run."""
    runs, rem = divmod(copied_bytes, 48)
    assert rem == 0
    lower = max(0, (runs - 7 * buckets + 7) // 8)
    return lower * 768, (runs // 8) * 768


def storage(tools, dest):
    index = {}
    for r in rows(tools / "totals.csv"):
        if r["arm"] == "paged1" and r["workers"] == "4" and r["schedule"] != "hold":
            index[r["schedule"], r["case"], r["targets"]] = r
    result = []
    for r in rows(HERE / "copies.csv"):
        if r["workers"] != "4":
            continue
        other = index[r["grid"], r["case"], r["targets"]]
        assert (other["last_edits"], other["calls"]) == (r["edits"], r["calls"])
        n = int(other["bucket"])
        payload = int(other["bounds_bytes"])
        lo, hi = mask_bounds(n, payload)
        result.append(dict(grid=r["grid"], case=r["case"], targets=r["targets"],
                           stock_min=r["mask_copy_floor"], stock_max=r["mask_copy_ceiling"],
                           paged_buckets=n, paged_bounds=payload, paged_min=lo, paged_max=hi))
    write(dest / "storage.csv", result)


def compare(owner, dest, released):
    tools = owner / "benchmarks/encounters/skid-copy"
    root = owner / "dist/23-skid-copy"
    assert hashlib.sha256((tools / "order.csv").read_bytes()).hexdigest() == ORDER
    schedule = rows(tools / "order.csv")
    assert len(schedule) == 72
    inputs = defaultdict(list)
    with gzip.open(HERE / "calls.csv.gz", "rt") as f:
        for r in csv.DictReader(f):
            inputs[r["grid"] + "-" + r["case"]].append(r)
    checks, result = [], []
    for arm, pin in PINS.items():
        assert (root / arm / "pin.sha256").read_text().split()[0] == pin
        for case, reference in inputs.items():
            path = root / arm / "check/4" / case / "calls.csv"
            query = join(reference, rows(path), False)
            info = dict(scenario=case, arm=arm)
            checks.append(dict(**info, targets=len(query), calls=len(reference),
                               check_sha256=hashlib.sha256(path.read_bytes()).hexdigest()))
            if not released or case == "common-fly":
                continue
            runs = []
            for item in schedule:
                if case == item["scenario"] and arm == item["arm"]:
                    assert len(runs) == int(item["block"])
                    f = released / item["launch"] / "calls.csv"
                    runs.append(join(reference, rows(f), True))
            assert len(runs) == 6
            for clock in ("step", "combined"):
                for limit in (1200 if case == "natural-fly" else 181, 1800):
                    result.extend(rank(info, query, runs, clock, limit))
    dest.mkdir()
    storage(tools, dest)
    write(dest / "release-check.csv", checks)
    if released:
        write(dest / "exposure.csv", result)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("owner", type=Path)
    parser.add_argument("dest", type=Path)
    parser.add_argument("--released", type=Path, help="qualified 72-launch runs directory")
    args = parser.parse_args()
    compare(args.owner, args.dest, args.released)
