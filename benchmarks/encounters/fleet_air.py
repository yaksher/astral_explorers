"""Compare two fleet_air_motion test logs and report maximum physical differences."""

import argparse
import csv
import math
from pathlib import Path
import sys


HEADER = ("sample", "steps", "scene", "frame", "ship", "hits", "debris",
          "x", "y", "z", "vx", "vy", "vz", "nx", "ny", "nz", "lx", "ly", "lz",
          "damage", "stress", "mass_kg", "contact_s", "jx", "jy", "jz", "loss_j")
GROUPS = [(scene, steps) for scene in ("Launch", "Low") for steps in (1, 2, 4)]
EXPECTED = {(scene, steps, frame, ship) for scene, steps in GROUPS
            for frame in range(1, 121) for ship in range(11)}
MEASURES = (
    ("pos_m", slice(0, 3)),
    ("vel_m_s", slice(3, 6)),
    ("nose", slice(6, 9)),
    ("angular_momentum_kg_m2_s", slice(9, 12)),
    ("damage", slice(12, 13)),
    ("stress", slice(13, 14)),
    ("mass_kg", slice(14, 15)),
    ("contact_s", slice(15, 16)),
    ("impulse_n_s", slice(16, 19)),
    ("loss_j", slice(19, 20)),
)


def read(path):
    records = {}
    headers = 0
    with path.open(encoding="utf-8", newline="") as stream:
        for fields in csv.reader(stream, strict=True):
            if not fields:
                continue
            if tuple(fields) == HEADER:
                headers += 1
            if fields[0].endswith(" ... FAILED") or fields[0].startswith("test result: FAILED"):
                raise ValueError(f"{path}: fleet_air_motion test failed")
            if fields[0] != "air":
                continue
            if len(fields) != len(HEADER):
                raise ValueError(f"{path}: malformed air row {fields[:5]}")
            _, steps, scene, frame, ship, hits, debris, *data = fields
            key = (scene, int(steps), int(frame), int(ship))
            if key not in EXPECTED or key in records:
                raise ValueError(f"{path}: unexpected or duplicate key {key}")
            counts = (int(hits), int(debris))
            values = tuple(map(float, data))
            if min(counts) < 0 or not all(map(math.isfinite, values)):
                raise ValueError(f"{path}: invalid counts or nonfinite values at {key}")
            records[key] = counts, values
    if headers != 1:
        raise ValueError(f"{path}: expected one fleet_air_motion header")
    if len(records) != len(EXPECTED):
        first = min(EXPECTED - records.keys())
        raise ValueError(f"{path}: found {len(records)} of {len(EXPECTED)} rows, first missing {first}")
    return records


def report(before, after, stream):
    maxima = {group: [0.] * len(MEASURES) for group in GROUPS}
    for key, (counts, left) in before.items():
        other_counts, right = after[key]
        if counts != other_counts:
            raise ValueError(f"{key}: hits/debris {counts} != {other_counts}")
        values = maxima[key[:2]]
        for i, (_, field) in enumerate(MEASURES):
            change = math.dist(left[field], right[field])
            if not math.isfinite(change):
                raise ValueError(f"{key}: nonfinite difference")
            values[i] = max(values[i], change)
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(("scene", "steps", *(f"max_delta_{name}" for name, _ in MEASURES)))
    for (scene, steps), values in maxima.items():
        writer.writerow((scene, steps, *(f"{value:.6g}" for value in values)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    args = parser.parse_args()
    try:
        report(read(args.before), read(args.after), sys.stdout)
    except (OSError, ValueError, csv.Error) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
