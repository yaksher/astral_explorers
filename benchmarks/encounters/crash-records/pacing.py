"""Offline replay of service durations. No host timers or rendering."""
import argparse
import csv
import json
import math
from pathlib import Path

from records import SATURN, read, require, stock

HEADER = "tick,slice,elapsed_ns,committed,epoch_s"
# Exact grids in thirds of a nanosecond. 1/60 s and 1/120 s are integers here.
FRAME = 50_000_000
GRANT = FRAME // 2
MS = 3_000_000


def ceil_div(a, b):
    return -(-a // b)


def tails(values):
    items = sorted(values)
    return {name: items[math.ceil(len(items) * p / 100) - 1] / MS
            for name, p in (("p95", 95), ("p99", 99), ("max", 100))}


def replay(rows, epochs, sliced, timeline=None):
    """One initial epoch and exactly one end epoch per released call."""
    require(all(a < b for a, b in zip(epochs, epochs[1:])), "non-advancing reference")
    now = part = tick = 0
    durations, starts, ends = [], [], []
    for line, r in enumerate(rows, 2):
        require(tick + 1 < len(epochs) and
                (int(r["tick"]), int(r["slice"])) == (tick, part),
                f"line {line}: missing, duplicated or out-of-order service")
        ns = int(r["elapsed_ns"])
        require(ns > 0 and r["committed"] in ("true", "false"), f"line {line}: invalid service")
        done = r["committed"] == "true"
        require(done or sliced, f"line {line}: unfinished stock request")
        require(float(r["epoch_s"]) == epochs[tick + int(done)],
                f"line {line}: exposed private progress or wrong committed epoch")
        now = max(now, tick * FRAME)
        if sliced:
            now = ceil_div(now, GRANT) * GRANT
        if not part:
            starts.append(now)
        durations.append(ns * 3)
        now += durations[-1]
        part += 1
        if done:
            ends.append(now)
            tick += 1
            part = 0

    require(tick > 0 and tick == len(epochs) - 1 and not part, "incomplete run")
    # A sample sees all publications at that exact boundary. Only the latest
    # is displayed. A request due at the boundary starts a new period.
    sampled = {}
    for i, t in enumerate(ends, 1):
        sampled[ceil_div(t, FRAME)] = i
    shown = last_change = max_debt = debt_begin = longest_debt = 0
    gaps, hitches = [], []
    max_sim_debt = 0.
    late_frames = 0
    final_frame = max(sampled)
    if timeline:
        timeline.writerow(("read", "wall_ms", "released", "completed", "visible_tick",
                           "epoch_s", "repeat", "skipped_views", "debt_calls", "sim_debt_s"))
    for frame in range(1, final_frame + 1):
        old = shown
        if frame in sampled:
            gaps.append((frame - last_change) * FRAME)
            shown = sampled[frame]
            last_change = frame
            if gaps[-1] > 33.33 * MS:
                hitches.append(dict(read=frame, tick=shown-1, gap_ms=gaps[-1]/MS))
        released = min(frame, tick)
        debt = released - shown
        sim_debt = epochs[released] - epochs[shown]
        max_sim_debt = max(max_sim_debt, sim_debt)
        if timeline:
            timeline.writerow((frame, frame * FRAME / MS, released, shown, shown-1, epochs[shown],
                               shown == old, max(shown-old-1, 0), debt, sim_debt))
        if debt:
            late_frames += 1
            max_debt = max(max_debt, debt)
            debt_begin = debt_begin or frame
        elif debt_begin:
            longest_debt = max(longest_debt, frame - debt_begin)
            debt_begin = 0

    dispatch = [t - i * FRAME for i, t in enumerate(starts)]
    visible = [(ceil_div(t, FRAME) - i) * FRAME for i, t in enumerate(ends)]
    commit_gaps = [b - a for a, b in zip([0] + ends[:-1], ends)]
    return dict(calls=tick, services=len(rows), simulated_s=epochs[-1] - epochs[0],
                busy_ms=sum(durations) / MS, completed_ms=now / MS, final_view_ms=final_frame * FRAME / MS,
                service_ms=tails(durations), over_8_ms=sum(d > 8 * MS for d in durations),
                call_busy_ms=tails(per_tick(rows)),
                commit_gap_ms=tails(commit_gaps), view_gap_ms=tails(gaps),
                views_over_33_33_ms=len(hitches), hitches=hitches,
                distinct_views=len(gaps), repeated_views=final_frame - len(gaps),
                max_consecutive_repeats=max(gaps) // FRAME - 1, unseen_commits=tick - len(gaps),
                dispatch_wait_ms=tails(dispatch), input_to_view_proxy_ms=tails(visible),
                late_frames=late_frames, peak_debt_calls=max_debt, peak_sim_debt_s=max_sim_debt,
                longest_debt_frames=longest_debt, drain_frames=final_frame - tick)


def per_tick(rows):
    spent = 0
    for r in rows:
        spent += int(r["elapsed_ns"]) * 3
        if r["committed"] == "true":
            yield spent
            spent = 0


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("case", choices=SATURN)
    cli.add_argument("mode", choices=("stock", "sliced"))
    cli.add_argument("path", type=Path)
    cli.add_argument("--timeline", type=Path, help="new per-view output CSV")
    args = cli.parse_args()
    reference = stock()[args.case]
    epochs = [float(reference[0]["start_s"])] + [float(r["end_s"]) for r in reference]
    rows = read(args.path, HEADER)
    if args.timeline:
        with args.timeline.open("x", newline="") as f:
            report = replay(rows, epochs, args.mode == "sliced", csv.writer(f))
    else:
        report = replay(rows, epochs, args.mode == "sliced")
    print(json.dumps(dict(case=args.case, mode=args.mode, **report), indent=2))
