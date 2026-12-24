#!/usr/bin/env python3
"""Rank passive drop-survey rebound ratios; ignore the surrounding test log."""
import argparse
import csv
from dataclasses import dataclass
from collections import Counter
import math
import sys

HEADER = ("drop", "layout", "nose_deg", "speed_m_s", "bodies", "wall_tears",
          "axial_m", "up_m_s", "release_j", "peak_ms")


@dataclass(frozen=True)
class Drop:
    layout: str
    angle: float
    speed: float
    bodies: int
    tears: int
    axial: float
    up: float
    release: float
    peak: float

    @property
    def ratio(self):
        return self.up / self.speed


def load(lines):
    rows = {}
    for lineno, line in enumerate(lines, 1):
        if not line.startswith("drop,"):
            continue
        fields = tuple(next(csv.reader([line], strict=True)))
        if fields == HEADER:
            continue
        try:
            _, layout, angle, speed, bodies, tears, axial, up, release, peak = fields
            d = Drop(layout, float(angle), float(speed), int(bodies), int(tears),
                     float(axial), float(up), float(release), float(peak))
            if (not layout or not all(math.isfinite(x) for x in
                (d.angle, d.speed, d.axial, d.up, d.release, d.peak))
                or not 0 <= d.angle <= 180 or d.speed <= 0 or d.bodies < 1
                or min(d.tears, d.axial, d.up, d.release, d.peak) < 0):
                raise ValueError("invalid drop values")
        except (ValueError, TypeError) as error:
            raise ValueError(f"malformed drop at line {lineno}: {error}") from error
        key = d.layout, d.angle, d.speed
        if key in rows:
            raise ValueError(f"duplicate drop {key}")
        rows[key] = d
    return rows


def rank(rows):
    return sorted(rows.values(), key=lambda d: (-d.ratio, d.layout, d.angle, d.speed))


def counts(rows):
    total = Counter((d.layout, d.angle) for d in rows.values())
    above = Counter((d.layout, d.angle) for d in rows.values() if d.ratio > 0.5)
    return [(k, above[k], total[k]) for k in sorted(total)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log")
    parser.add_argument("--expect", type=int, help="fail if this many rows were not present")
    args = parser.parse_args()
    try:
        with open(args.log, encoding="utf-8", newline="") as f:
            rows = load(f)
        if not rows or (args.expect is not None and len(rows) != args.expect):
            raise ValueError(f"read {len(rows)} rows; expected {args.expect or 'at least one'}")
        print("layout,angle,speed_m_s,up_m_s,rebound_percent,bodies,wall_tears")
        for d in rank(rows):
            print(f"{d.layout},{d.angle:g},{d.speed:g},{d.up:g},{100*d.ratio:.6f}%,{d.bodies},{d.tears}")
        print("layout,angle,above_50_percent,total")
        for (layout, angle), above, total in counts(rows):
            print(f"{layout},{angle:g},{above},{total}")
    except (ValueError, OSError, csv.Error) as error:
        print(error, file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
