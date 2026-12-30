"""Recompute the four-pair pilot from its published process summaries."""
import csv
from itertools import product
from pathlib import Path
from statistics import median
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from paired import ARMS, order, require


def rows(name):
    with (HERE / name).open() as source:
        return list(csv.DictReader(source))


def main():
    pins = {}
    for row, plan in zip(rows("order.csv"), order(4, 4), strict=True):
        require((int(row["block"]), row["case"], row["arm"]) == plan, row)
        key = row["arm"], row["case"] == "mission"
        require(pins.setdefault(key, row["sha256"]) == row["sha256"], row)
    require(len(set(pins.values())) == 4, "executable identities")

    data = {}
    for row in rows("blocks.csv"):
        key = row["case"], row["clock"], int(row["block"]), row["arm"]
        require(key not in data, key)
        data[key] = row
    cases = {(case, clock) for case, clock, _, _ in data}
    require(len(cases) == 28 and len(data) == 280, "incomplete blocks")
    metrics = ("total_ns", "p50_ns", "p95_ns", "p99_ns", "max_ns")
    pending = set(product(cases, metrics))
    for row in rows("effects.csv"):
        case, clock, metric = row["case"], row["clock"], row["metric"]
        pending.remove(((case, clock), metric))
        require(row["pairs"] == "4", row)
        a, b = ([int(data[case, clock, i, arm][metric]) for i in range(1, 5)] for arm in ARMS)
        require([median(a), median(b)] == [float(row[arm + "_ns"]) for arm in ARMS], row)
        savings = [100 * (x - y) / x for x, y in zip(a, b)]
        # All 256 ordered draws give an independent check on the sampled endpoints.
        boot = sorted(map(median, product(savings, repeat=4)))
        for field, value in zip(("saving_pct", "lo95_pct", "hi95_pct"),
                                (median(savings), boot[6], boot[-7])):
            require(abs(float(row[field]) - value) <= 0.000501, row)
    require(not pending, pending)
    print("Checked 40 launches and 140 paired estimates with exact bootstrap intervals.")


if __name__ == "__main__":
    main()
