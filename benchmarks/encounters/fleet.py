#!/usr/bin/env python3
"""Validate and summarize one fleet workload log, or compare two runs."""
import argparse
import csv
import gzip
import math
import re
import sys

HEADER = ("scene", "distant", "frame", "cpu_us", "wall_us", "ship_parts",
          "released_parts", "starts", "hits", "trials", "casts", "digest")
SCENES = ("Transfer", "Launch", "Low", "Approach")
GROUPS = [(scene, distant) for distant in (0, 1000) for scene in SCENES]
TIMINGS = ("cpu_us", "wall_us")
FIELDS = tuple(k for k in HEADER if k not in TIMINGS)
RECOVERY_GROUPS = [("Approach", distant) for distant in (0, 1000)]


def groups(recovery=False):
    return RECOVERY_GROUPS if recovery else GROUPS


def first_frame(recovery=False):
    return 114 if recovery else 1


def load(stream, recovery=False):
    workload = groups(recovery)
    first = first_frame(recovery)
    lines = stream.read().splitlines()
    headers = [i for i, line in enumerate(lines) if line.strip() == ",".join(HEADER)]
    if len(headers) != 1:
        raise ValueError("expected exactly one fleet CSV header")
    rows = []
    for line in lines[headers[0] + 1:]:
        if not line.strip():
            continue
        if line.startswith("test ") and len(rows) == len(workload) * 120:
            if line.endswith(" ... FAILED") or (
                    line.startswith("test result:") and not line.startswith("test result: ok.")):
                raise ValueError("cargo test failed")
            continue
        if len(rows) >= len(workload) * 120:
            raise ValueError("unexpected data after final frame")
        values = next(csv.reader([line], strict=True))
        if len(values) != len(HEADER):
            raise ValueError(f"malformed row {len(rows) + 1}")
        row = dict(zip(HEADER, values))
        scene, distant = workload[len(rows) // 120]
        frame = len(rows) % 120 + first
        for key in ("distant", "frame", "ship_parts", "released_parts", "starts",
                    "hits", "trials", "casts"):
            if not re.fullmatch(r"[0-9]+", row[key]):
                raise ValueError(f"{scene}/{distant}/{frame}: invalid {key}")
            row[key] = int(row[key])
        if (row["scene"], row["distant"], row["frame"]) != (scene, distant, frame):
            raise ValueError(f"expected {scene}/{distant}/{frame}, got "
                             f"{row['scene']}/{row['distant']}/{row['frame']}")
        for key in TIMINGS:
            try:
                row[key] = float(row[key])
            except ValueError as error:
                raise ValueError(f"{scene}/{distant}/{frame}: invalid {key}") from error
            if not math.isfinite(row[key]) or row[key] < 0:
                raise ValueError(f"{scene}/{distant}/{frame}: invalid {key}")
        if not re.fullmatch(r"[0-9a-f]{16}", row["digest"]):
            raise ValueError(f"{scene}/{distant}/{frame}: invalid digest")
        released = 4 if scene == "Launch" and frame >= 110 else 0
        if (row["ship_parts"], row["released_parts"]) != (1000 + distant - released, released):
            raise ValueError(f"{scene}/{distant}/{frame}: invalid part counts")
        previous_hits = rows[-1]["hits"] if frame > first else 0
        if row["hits"] != previous_hits + row["starts"]:
            raise ValueError(f"{scene}/{distant}/{frame}: invalid contact counts")
        if recovery and row["starts"] != int(frame == first):
            raise ValueError(f"{scene}/{distant}/{frame}: unexpected recovery contact")
        if frame == first + 119:
            hits = row["hits"]
            if (scene in ("Transfer", "Low") and hits != 0 or
                    scene == "Approach" and hits != 1 or scene == "Launch" and not hits):
                raise ValueError(f"{scene}/{distant}: unexpected contact count {hits}")
        rows.append(row)
    if len(rows) != len(workload) * 120:
        raise ValueError(f"incomplete workload: {len(rows)} of {len(workload) * 120} frames")
    return rows


def read(path, recovery=False):
    opener = gzip.open if str(path).endswith(".gz") else open
    with opener(path, "rt", encoding="utf-8", newline="") as stream:
        return load(stream, recovery)


def difference(a, b, fields=FIELDS):
    for left, right in zip(a, b):
        for key in fields:
            if left[key] != right[key]:
                return (f"{left['scene']}/{left['distant']}/{left['frame']}: "
                        f"{key} differs: {left[key]} != {right[key]}")
    if len(a) != len(b):
        return "different frame counts"
    return None


def percentile(values, p):
    ordered = sorted(values)
    return ordered[math.ceil(p * len(ordered)) - 1]


def summarize(rows, stream, recovery=False):
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(("scene", "distant", "clock", "p50_us", "p95_us", "p99_us",
                     "max_us", "peak_frame", "peak_starts", "peak_hits", "total_starts"))
    for i, (scene, distant) in enumerate(groups(recovery)):
        group = rows[i * 120:(i + 1) * 120]
        for clock in TIMINGS:
            values = [r[clock] for r in group]
            peak = max(group, key=lambda r: r[clock])
            writer.writerow((scene, distant, clock, *(f"{percentile(values, p):.3f}"
                              for p in (.50, .95, .99, 1.)),
                             peak["frame"], peak["starts"], peak["hits"],
                             sum(r["starts"] for r in group)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--recovery", action="store_true", help="validate the Approach recovery workload")
    parser.add_argument("files", nargs="+", help="cargo log or CSV, optionally .gz")
    args = parser.parse_args()
    if len(args.files) not in (1, 2):
        parser.error("provide one or two files")
    try:
        runs = [read(path, args.recovery) for path in args.files]
        if len(runs) == 2:
            change = difference(*runs)
            if change:
                raise ValueError(change)
        summarize(runs[-1], sys.stdout, args.recovery)
    except (OSError, EOFError, ValueError, csv.Error) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
