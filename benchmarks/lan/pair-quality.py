#!/usr/bin/env python3
"""Compare per-poll prediction quality traces for one steering profile."""
import argparse
import csv
import math
from pathlib import Path
import sys

STEPS = (2, 3, 4, 5, 6, 8, 12, 24, 36, 64)
KEYS = {(direct, step) for direct in ("false", "true") for step in STEPS}


def p95(values):
    return sorted(values)[(95 * len(values) + 99) // 100 - 1]


def read_log(path):
    lines = path.read_text().splitlines()
    nonempty = [line.strip() for line in lines if line.strip()]
    if not nonempty or not nonempty[-1].startswith("test result: ok. 1 passed; 0 failed;"):
        raise ValueError(f"{path}: missing passing test result")
    quality, views = {}, {}
    for line in lines:
        if "QUALITY," in line:
            row = next(csv.reader([line.split("QUALITY,", 1)[1]]))
            if len(row) != 16:
                raise ValueError(f"{path}: malformed QUALITY")
            key = row[0], int(row[1])
            if key not in KEYS or key in quality:
                raise ValueError(f"{path}: duplicate or invalid QUALITY {key}")
            numbers = [float(v) for v in row[2:]]
            if any(not math.isfinite(v) or v < 0 for v in numbers):
                raise ValueError(f"{path}: invalid QUALITY {key}")
            if (numbers[7] > numbers[9] or any(numbers[i] > numbers[i + 1]
                                               for i in (8, 10, 12))):
                raise ValueError(f"{path}: incoherent QUALITY errors for {key}")
            if key[1] == 64 and (numbers[1] or numbers[2] or numbers[5]
                                 or numbers[8:10] != numbers[10:12]
                                 or numbers[12] or numbers[13]):
                raise ValueError(f"{path}: full-work QUALITY is stale for {key}")
            quality[key] = row
        if "VIEW," in line:
            row = next(csv.reader([line.split("VIEW,", 1)[1]]))
            if len(row) != 7:
                raise ValueError(f"{path}: malformed VIEW")
            key = row[0], int(row[1])
            poll, target, shown, digest = map(int, row[2:6])
            error = float(row[6])
            if (key not in KEYS or min(poll, target, shown, digest, error) < 0
                    or not math.isfinite(error)):
                raise ValueError(f"{path}: invalid VIEW {key}")
            group = views.setdefault(key, [])
            if poll != len(group):
                raise ValueError(f"{path}: out-of-sequence VIEW {key} poll {poll}")
            group.append((target, shown, digest, error))
    if set(quality) != KEYS or set(views) != KEYS:
        raise ValueError(f"{path}: missing QUALITY or VIEW groups")
    result = {}
    for key in KEYS:
        row, group = quality[key], views[key]
        polls, held, lag, backwards = map(int, row[2:6])
        if polls <= 0 or len(group) != polls or max(int(row[7]), int(row[8])) > polls:
            raise ValueError(f"{path}: incomplete polls for {key}")
        previous = group[0][0] - 1
        holds, run, longest, lags = 0, 0, 0, []
        for i, (target, shown, _, _) in enumerate(group):
            if target != group[0][0] + i or not previous <= shown <= target:
                raise ValueError(f"{path}: invalid display progress for {key}")
            holds += shown == previous
            run = run + 1 if shown == previous else 0
            longest = max(longest, run)
            lags.append(target - shown)
            previous = shown
        errors = [r[3] for r in group]
        # QUALITY prints six decimals and VIEW prints nine.
        if (holds != held or backwards or max(lags) != lag
                or abs(p95(errors) - float(row[10])) > 0.000001
                or abs(max(errors) - float(row[11])) > 0.000001):
            raise ValueError(f"{path}: VIEW disagrees with QUALITY for {key}")
        result[key] = group, lags, longest
    if len({len(group[0]) for group in result.values()}) != 1:
        raise ValueError(f"{path}: inconsistent poll counts")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    args = parser.parse_args()
    before, after = read_log(args.before), read_log(args.after)
    output = []
    for direct in ("false", "true"):
        for step in STEPS:
            a, alag, ahold = before[direct, step]
            b, blag, bhold = after[direct, step]
            if len(a) != len(b) or any((x[0], x[2]) != (y[0], y[2]) for x, y in zip(a, b)):
                raise ValueError(f"Targets or authoritative digests differ for {direct}/{step}")
            common = [(x[3], y[3]) for x, y in zip(a, b) if x[1] == y[1]]
            errors = ([x for x, _ in common], [y for _, y in common])
            stats = [f(errors[i]) if common else "" for f in (p95, max) for i in range(2)]
            output.append((direct, step, len(a), sum(alag) / len(a), sum(blag) / len(b),
                           p95(alag), p95(blag), ahold, bhold, alag.count(0), blag.count(0),
                           len(common), *stats))
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(("direct", "steps", "polls", "before_mean_lag", "after_mean_lag",
                     "before_p95_lag", "after_p95_lag", "before_max_holds", "after_max_holds",
                     "before_exact", "after_exact", "same_display_ticks", "before_common_p95_m",
                     "after_common_p95_m", "before_common_peak_m", "after_common_peak_m"))
    writer.writerows(output)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, csv.Error) as error:
        sys.exit(str(error))
