#!/usr/bin/env python3
"""Compare civilian simulation energy-ledger CSV records independently of row order."""
import argparse
import csv
import math
import sys

KEY = ("stage_tick", "powered", "steer", "boosters", "tick")
ENERGY = ("released_j", "kinetic_j", "structural_j", "heat_j", "sink_j")


def load(stream):
    reader = csv.DictReader(stream)
    if tuple(reader.fieldnames or ()) != KEY + ENERGY:
        raise ValueError("unexpected CSV header")
    rows = {}
    for row in reader:
        if None in row or any(v is None for v in row.values()):
            raise ValueError(f"malformed row at line {reader.line_num}")
        def flag(k):
            value = row[k]
            if value not in ("false", "true"):
                raise ValueError(f"invalid {k}: {value}")
            return value == "true"

        key = (int(row["stage_tick"]), flag("powered"), flag("steer"),
               int(row["boosters"]), int(row["tick"]))
        if key in rows:
            raise ValueError(f"duplicate release {key}")
        values = tuple(float(row[k]) for k in ENERGY)
        if not all(math.isfinite(v) for v in values):
            raise ValueError(f"nonfinite energy at release {key}")
        rows[key] = values
    return rows


def difference(before, after):
    for key in sorted(before.keys() | after.keys()):
        if key not in before:
            return f"unexpected release {key}"
        if key not in after:
            return f"missing release {key}"
        a, b = before[key], after[key]
        if a != b:
            deltas = ", ".join(f"{k}={y-x:+.17g} J" for k, x, y in zip(ENERGY, a, b))
            return f"changed release {key}: {deltas}"
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before")
    parser.add_argument("after")
    args = parser.parse_args()
    try:
        with open(args.before, newline="", encoding="utf-8") as a, open(
            args.after, newline="", encoding="utf-8"
        ) as b:
            old, new = load(a), load(b)
        change = difference(old, new)
    except (OSError, ValueError) as error:
        print(error, file=sys.stderr)
        return 2
    if change:
        print(change)
        return 1
    print(f"{len(old)} releases match")
    return 0


if __name__ == "__main__":
    sys.exit(main())
