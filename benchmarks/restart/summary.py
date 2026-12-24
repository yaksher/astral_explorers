"""Summarize qualified track_restart CSV only; no renderer required."""
import argparse
import csv
import math
from pathlib import Path

FIELDS = ("restart", "first_correct_us", "exit_us", "resident_bytes", "exact_pixels", "exact_png")


def load(path):
    rows = []
    with path.open(newline="") as f:
        reader = csv.DictReader(f)
        if tuple(reader.fieldnames or ()) != FIELDS:
            raise ValueError("Incorrect restart CSV header")
        for index, row in enumerate(reader, 1):
            try:
                restart, ready, exit_time, rss = (int(row[k]) for k in FIELDS[:4])
            except (ValueError, TypeError) as e:
                raise ValueError(f"Invalid restart row {index}") from e
            if restart != index:
                raise ValueError(f"Expected restart {index}, got {restart}")
            if not 0 <= ready <= exit_time or rss <= 0:
                raise ValueError(f"restart {restart}: invalid readiness/exit/resident bytes")
            if None in row or any(row[k] not in ("true", "false") for k in FIELDS[4:]):
                raise ValueError(f"restart {restart}: invalid exact flags")
            rows.append((ready, exit_time, rss, row["exact_pixels"] == "true", row["exact_png"] == "true"))
    if not rows:
        raise ValueError("No restart rows")
    return rows


def summary(path):
    rows = load(path)
    times = sorted(r[0] for r in rows)
    p50, p95, p99 = [times[math.ceil(q * len(times)) - 1] for q in (.5, .95, .99)]
    return (len(rows), p50, p95, p99, max(r[2] for r in rows),
            sum(r[3] for r in rows), sum(r[4] for r in rows))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("csv", type=Path)
    n, p50, p95, p99, rss, pixels, png = summary(p.parse_args().csv)
    print(f"{n} restarts; first correct frame (us) p50={p50} p95={p95} p99={p99}")
    print(f"Peak sampled resident bytes={rss}; exact pixels={pixels}/{n}; exact PNG={png}/{n}")
