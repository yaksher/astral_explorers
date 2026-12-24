"""Summarize Vulkan window host timing CSV (not display/GPU frame time)."""
import argparse
import csv
import math
from pathlib import Path

STAGES = ("acquire_ns", "callback_ns", "encode_ns", "submit_ns")
FIELDS = ("run", "i", "width", "height", "scene", "total_ns", *STAGES)


def load(path):
    runs = {}
    with path.open(newline="") as f:
        reader = csv.DictReader(f)
        if tuple(reader.fieldnames or ()) != FIELDS:
            raise ValueError("Incorrect window timing header")
        for row in reader:
            try:
                d = {key: int(row[key]) for key in FIELDS}
            except (TypeError, ValueError) as exc:
                raise ValueError(f"Invalid window row {reader.line_num}") from exc
            label = f"run {d['run']} frame {d['i']}"
            rows = runs.setdefault(d["run"], [])
            if d["run"] < 1 or d["i"] != len(rows):
                raise ValueError(f"{label}: expected contiguous frame {len(rows)}")
            if min(d["width"], d["height"]) <= 0 or min(d[f] for f in ("total_ns", *STAGES)) < 0:
                raise ValueError(f"{label}: invalid dimensions or negative host time")
            if sum(d[f] for f in STAGES) > d["total_ns"]:
                raise ValueError(f"{label}: stage sum exceeds total_ns")
            if None in row:
                raise ValueError(f"{label}: unexpected column")
            rows.append(d)
    if not runs:
        raise ValueError("No window timing rows")
    return runs


def report(path):
    for run, rows in sorted(load(path).items()):
        print(f"run {run} ({len(rows)} frames), host wall ms")
        print("scope first p50_later p95_later max_later")
        for scope in ("total_ns", *STAGES):
            values = sorted(r[scope] / 1e6 for r in rows[1:])
            later = [values[math.ceil(q * len(values)) - 1] for q in (.5, .95, 1)] if values else []
            print(scope, f"{rows[0][scope] / 1e6:.4f}",
                  *(f"{v:.4f}" for v in later) if later else ("n/a",) * 3)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", type=Path)
    args = parser.parse_args()
    report(args.csv)
