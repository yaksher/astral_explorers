#!/usr/bin/env python3
"""Validate and summarize a BURST workload log, or compare two runs."""
import argparse
import csv
import gzip
import math
import re
import sys

HEADER = ("frame", "tick", "cpu_us", "wall_us", "ship_parts", "released_parts",
          "starts", "hits", "trials", "candidates", "commands", "supported",
          "stage", "digest")
TIMINGS = ("cpu_us", "wall_us")
FIELDS = tuple(key for key in HEADER if key not in TIMINGS)
COUNTS = tuple(key for key in FIELDS if key != "digest")
FRAMES = 120
LAUNCH = 6
DROP = 95


def load(stream):
    lines = stream.read().splitlines()
    headers = [i for i, line in enumerate(lines) if line.strip() == ",".join(HEADER)]
    if len(headers) != 1:
        raise ValueError("expected exactly one BURST CSV header")
    rows = []
    previous_hits = 0
    for line in lines[headers[0] + 1:]:
        if not line.strip():
            continue
        if len(rows) == FRAMES:
            if line.startswith("test ") and (line.endswith(" ... ok")
                                             or line.startswith("test result: ok.")):
                continue
            raise ValueError("unexpected data or failed test after final frame")
        values = next(csv.reader([line], strict=True))
        if len(values) != len(HEADER):
            raise ValueError(f"malformed row {len(rows) + 1}")
        row = dict(zip(HEADER, values))
        for key in COUNTS:
            if not re.fullmatch(r"[0-9]+", row[key]):
                raise ValueError(f"row {len(rows) + 1}: invalid {key}")
            row[key] = int(row[key])
        frame = len(rows) + 1
        if row["frame"] != frame or row["tick"] != 2 * frame:
            raise ValueError(f"expected frame {frame}, tick {2 * frame}")
        for key in TIMINGS:
            try:
                row[key] = float(row[key])
            except ValueError as error:
                raise ValueError(f"frame {frame}: invalid {key}") from error
            if not math.isfinite(row[key]) or row[key] < 0:
                raise ValueError(f"frame {frame}: invalid {key}")
        if not re.fullmatch(r"[0-9a-f]{16}", row["digest"]):
            raise ValueError(f"frame {frame}: invalid digest")
        released = 4 if frame >= DROP else 0
        if (row["ship_parts"], row["released_parts"]) != (2000 - released, released):
            raise ValueError(f"frame {frame}: incorrect active or released parts")
        if row["stage"] != int(frame == DROP) or row["supported"] != (frame < LAUNCH) + (frame < DROP):
            raise ValueError(f"frame {frame}: unexpected support or separation")
        if row["commands"] != 29 + (frame == LAUNCH) + 2 * (frame == DROP):
            raise ValueError(f"frame {frame}: unexpected command count")
        if row["trials"] < 2 or row["candidates"] < 300:
            raise ValueError(f"frame {frame}: insufficient encounter work")
        if row["hits"] != previous_hits + row["starts"] or (frame <= DROP and row["hits"]):
            raise ValueError(f"frame {frame}: invalid collision history")
        previous_hits = row["hits"]
        rows.append(row)
    if len(rows) != FRAMES:
        raise ValueError(f"incomplete workload: {len(rows)} of {FRAMES} frames")
    if not previous_hits:
        raise ValueError("no contact starts")
    return rows


def read(path):
    opener = gzip.open if str(path).endswith(".gz") else open
    with opener(path, "rt", encoding="utf-8", newline="") as stream:
        return load(stream)


def difference(a, b):
    for left, right in zip(a, b):
        for key in FIELDS:
            if left[key] != right[key]:
                return f"frame {left['frame']}: {key} differs: {left[key]} != {right[key]}"
    if len(a) != len(b):
        return "different frame counts"
    return None


def recovery(rows, budget):
    """Model the outstanding work of one serial simulation thread in microseconds."""
    debt = peak = 0.0
    last = None
    for row in rows:
        debt = max(0.0, debt + row["wall_us"] - budget)
        peak = max(peak, debt)
        if row["frame"] >= DROP and debt:
            last = row["frame"]
    # Require a five-frame debt-free tail. A later stall revokes a recovery.
    frame = DROP if last is None else last + 1 if len(rows) - last >= 5 else None
    return peak, debt, frame


def summarize(rows, stream):
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(("metric", "value", "frames"))
    for key in TIMINGS:
        peak = max(row[key] for row in rows)
        frames = " ".join(str(row["frame"]) for row in rows if row[key] == peak)
        writer.writerow((f"worst_{key}", f"{peak:.3f}", frames))
    for label, budget in (("60hz", 1e6 / 60), ("5ms", 5000.0)):
        peak, debt, frame = recovery(rows, budget)
        writer.writerow((f"{label}_peak_debt_us", f"{peak:.3f}", ""))
        writer.writerow((f"{label}_final_debt_us", f"{debt:.3f}", ""))
        elapsed = "unconfirmed" if frame is None else f"{(frame - DROP) * 1000 / 60:.3f}"
        writer.writerow((f"{label}_recovery_sim_ms", elapsed, frame or ""))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="+", help="cargo log or CSV, optionally .gz")
    args = parser.parse_args()
    if len(args.files) not in (1, 2):
        parser.error("provide one or two files")
    try:
        runs = [read(path) for path in args.files]
        if len(runs) == 2:
            change = difference(*runs)
            if change:
                raise ValueError(change)
        summarize(runs[-1], sys.stdout)
    except (OSError, EOFError, ValueError, csv.Error) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
