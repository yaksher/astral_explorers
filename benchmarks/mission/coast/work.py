"""Compare historical and live work counters. Give the two current lune-work.csv files."""
import csv
import gzip
from pathlib import Path
import sys

from paired import MISSION, WINDOWS, require


def load(path):
    with (gzip.open(path, "rt") if path.suffix == ".gz" else path.open()) as f:
        rows = list(csv.DictReader(f))
    require(all(int(r["tick"]) == i for i, r in enumerate(rows, 1)), path)
    return rows


def report(old, new):
    names = ("snapshots", "copied_pieces", "parked", "forward", "searches", "one_debris_pair",
             "earlier", "recopies", "rejected", "piece_steps", "air_singletons")
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(("arm", "from_tick", "to_tick", *names))
    for arm in ("base", "candidate"):
        rows = load(MISSION / f"frame-coasts-{arm}.csv.gz")
        for lo, hi in (WINDOWS[0], WINDOWS[2]):
            out.writerow((f"historical-{arm}", lo, hi, *(sum(int(r[k]) for r in rows[lo-1:hi])
                         if k in rows[0] else "" for k in names)))
    a, b = map(load, (old, new))
    require(len(a) == len(b) == 123469, "unexpected landing")
    for left, right in zip(a, b):
        for k, v in left.items():
            if k not in ("copied_pieces", "parked"):
                require(right[k] == v, (left, right))
        saved = int(left["copied_pieces"]) - int(right["copied_pieces"])
        require(saved == int(left["parked"]) - int(right["parked"]) >= 0, (left, right))
    for lo, hi in (*WINDOWS, (1, len(a))):
        for arm, rows in (("base", a), ("candidate", b)):
            out.writerow((arm, lo, hi, *(sum(int(r[k]) for r in rows[lo-1:hi]) for k in names)))


if __name__ == "__main__":
    report(*map(Path, sys.argv[1:]))
