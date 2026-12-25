"""Pair non-test production callback CPU times, including fixed flight views."""
import argparse
import csv
import math
from pathlib import Path
import subprocess

CASES = ("ground-view", "coast-view", "map-nav", "map-hover", "ascent", "map")


def paired(before, after, out, orders, cases):
    out.mkdir(exist_ok=False, parents=True)
    bins = {"A": before, "B": after}
    rows, ends, frames = [], None, {}
    for block, order in enumerate(orders):
        for case in cases:
            for variant in order:
                result = subprocess.check_output([bins[variant], "--profile-civilian", case],
                                                 text=True)
                (out / f"{case}-{block}-{variant}.log").write_text(result)
                samples, end, frame = [], [], []
                for r in csv.reader(result.splitlines()):
                    if r[:1] == ["sample"] and r[2] == "packet":
                        samples.append((block, variant, r[1], *map(int, r[3:])))
                    if r[:1] == ["end"]:
                        end.append(r[2:])
                    if r[:1] == ["frame"]:
                        frame.append(r[2:])
                if [r[3] for r in samples] != list(range(360)):
                    raise ValueError(f"{case}: incomplete packet series")
                if case in ("ascent", "map"):
                    if not end or ends is not None and end != ends:
                        raise ValueError(f"{case}: changed ascent trajectory")
                    ends = end
                else:
                    if len(frame) != 1 or frame != frames.setdefault(case, frame):
                        raise ValueError(f"{case}: missing or changed final frame length/CRC")
                rows.extend(samples)
    with (out / "rows.csv").open("w") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(("block", "variant", "case", "i", "cpu_ns", "wall_ns"))
        w.writerows(rows)
    for case in ("ground-view", "coast-view", "map-nav", "map-hover", "ascent", "ascent-map"):
        for variant in "AB":
            r = [x for x in rows if x[1:3] == (variant, case)]
            if not r:
                continue
            print(case, variant, len(r), *(
                round(sorted(x[j] for x in r)[math.ceil(len(r) * q) - 1] / 1e6, 4)
                for j in (4, 5) for q in (.5, .95)))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("before", type=Path)
    p.add_argument("after", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("--order", choices=("AB", "BA"), action="append")
    p.add_argument("--case", choices=CASES, action="append")
    a = p.parse_args()
    paired(a.before.resolve(), a.after.resolve(), a.out.resolve(), a.order or ["AB", "BA", "AB"], a.case or CASES)
