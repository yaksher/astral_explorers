"""Verify the common-clock 500 m/s replay and report contacts by pair."""
import argparse
import csv
import math
from collections import Counter
from pathlib import Path


def rows(path):
    with path.open() as source:
        return list(csv.DictReader(source))


def follow(primary, repeat):
    original = rows(primary / "windows.csv")
    checked = rows(repeat / "accepted.csv")
    assert len(original) == len(checked) and int(original[-1]["tick"]) == 7199
    for a, b in zip(original, checked):
        assert a["limited"] == "false"
        assert all(a[k] == value for k, value in b.items()), (a, b)
    assert (primary / "last.ter").read_bytes() == (repeat / "last.ter").read_bytes()
    events = rows(repeat / "events.csv")
    samples = rows(repeat / "gaps.csv")
    bounds = {(r["tick"], r["call"]): r for r in checked if int(r["tick"]) >= 600}
    counts = Counter()
    for event in events:
        key = event["tick"], event["call"]
        r = bounds[key]
        assert float(r["start"]) <= float(event["time"]) <= float(r["end"])
        counts[key] += 1
    assert all(counts[key] == int(r["starts"]) for key, r in bounds.items())
    pairs = sorted({(r["a"], r["b"]) for r in events})
    for lo, hi in [(600, 1800), (1800, 7200)]:
        for a, b in pairs:
            def select(data):
                return [r for r in data if (r["a"], r["b"]) == (a, b)
                        and lo <= int(r["tick"]) < hi]
            starts = select(events)
            gaps = select(samples)
            if not gaps:
                continue
            closing = sorted(float(r["closing"]) for r in starts)
            observed = [float(r["gap"]) for r in gaps]
            assert all(not math.isnan(d) for d in observed)
            worst = gaps[observed.index(min(observed))]
            yield dict(a=a, b=b, first_tick=lo, last_tick=hi - 1, samples=len(gaps),
                       starts=len(starts), min_closing=min(closing, default=""),
                       max_closing=max(closing, default=""),
                       impulse_sum=sum(float(r["impulse"]) for r in starts),
                       dissipation_sum=sum(float(r["joules"]) for r in starts),
                       min_gap=min(observed), worst_tick=worst["tick"],
                       outside_slop=sum(d < -5e-5 for d in observed),
                       near=sum(math.isfinite(d) for d in observed))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("primary", type=Path)
    parser.add_argument("repeat", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    summary = list(follow(args.primary, args.repeat))
    with args.output.open("x") as out:
        writer = csv.DictWriter(out, fieldnames=summary[0], lineterminator="\n")
        writer.writeheader()
        writer.writerows(summary)
