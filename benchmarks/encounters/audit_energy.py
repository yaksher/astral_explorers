#!/usr/bin/env python3
"""Audit each existing civilian simulation energy ledger row, then aggregate."""
import argparse
import collections
import math
import sys
from compare_energy import KEY, ENERGY, load


def audit(rows):
    totals = collections.defaultdict(list)
    for key in sorted(rows):
        released, kinetic, structural, heat, sink = rows[key]
        tolerance = 1e-9 * released
        imbalance = math.fsum((released, -kinetic, -structural, -heat, -sink))
        if released < 0 or abs(imbalance) > tolerance or sink < -tolerance:
            raise ValueError(f"release {key}: imbalance={imbalance:.17g} J, sink={sink:.17g} J, tolerance={tolerance:.17g} J")
        totals[key[:-1]].append(rows[key])
    return {key: tuple(math.fsum(field) for field in zip(*values))
            for key, values in sorted(totals.items())}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv")
    args = parser.parse_args()
    try:
        with open(args.csv, newline="", encoding="utf-8") as file:
            rows = load(file)
        totals = audit(rows)
        print(",".join(KEY[:-1] + ENERGY))
        for scenario, values in totals.items():
            print(",".join(str(x).lower() for x in scenario + values))
        print(f"{len(rows)} releases checked", file=sys.stderr)
    except (OSError, ValueError, OverflowError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
