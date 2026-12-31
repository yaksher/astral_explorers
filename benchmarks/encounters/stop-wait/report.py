"""Compare stock and one shortened wait on the same saved calls. No sampling."""
import argparse
import csv
import hashlib
import io
from collections import Counter
from bisect import bisect_right
from pathlib import Path

from controls import ROOT, load, require
from model import (CHEAP, SECOND, feedback, fifo, offset, patterns, probes,
                   read, schedule)


def delta(a, b):
    return max((t - s for s, t in zip(a, b, strict=True)), default=0)


def gaps(v, start=0):
    return max(y - x for x, y in zip(v.changed[start:], v.changed[start+1:]))


def phases(hz, i, runs):
    result = {offset(k, hz * 12) for k in range(12)}
    for run in runs:
        for tick in run[i:i+2]:
            # Include both equal and 1 ns either side of the first two publications.
            for d in (-1, 0, 1):
                t = tick.end + d
                slot = t * hz // SECOND
                phase = t - offset(slot, hz)
                require(0 <= phase < offset(1, hz), "unrepresentable tie phase")
                result.add(phase)
    return sorted(result)


def writer_row(case, pattern, runs, horizons):
    row = dict(case=case, pattern=pattern, h1_ns=horizons[0], hn_ns=horizons[1])
    for label, run in zip(("stock", "trial"), runs):
        ends = [t.end for t in run]
        require([t.step for t in run] == list(range(1, len(run)+1)), "commit order")
        row.update({
            f"{label}_resets": sum(t.rule != "keep" for t in run),
            f"{label}_burst": sum(a.end == b.start for a, b in zip(run, run[1:])),
            f"{label}_h1": bisect_right(ends, horizons[0]),
            f"{label}_hn": bisect_right(ends, horizons[1]),
            f"{label}_last_ns": ends[-1],
            f"{label}_drift_ns": ends[-1] - horizons[1],
        })
    row["saved_ns"] = runs[0][-1].end - runs[1][-1].end
    return row


def input_row(case, pattern, mode, streams):
    row = dict(case=case, pattern=pattern, fifo=mode, probes=len(streams[0].sent))
    for label, s in zip(("stock", "trial"), streams):
        row.update({
            f"{label}_packets": len(s.packets),
            f"{label}_queued": s.queued, f"{label}_batch": s.max_batch,
            f"{label}_max_dispatch_ns": delta(s.sent, s.dispatch),
            f"{label}_max_publish_ns": delta(s.sent, s.publications),
        })
    a, b = streams
    row["retargeted"] = sum(x != y for x, y in zip(a.targets, b.targets, strict=True))
    row["later_dispatch"] = sum(y > x for x, y in zip(a.dispatch, b.dispatch, strict=True))
    row["worst_dispatch_delta_ns"] = delta(a.dispatch, b.dispatch)
    row["worst_publish_delta_ns"] = delta(a.publications, b.publications)
    return row


def compare(calls, streams, hz, phase, order, horizons):
    a, b = [read(s, hz, phase, order, horizons) for s in streams]
    fa, fb = [feedback(calls, v.steps) for v in (a, b)]
    require(a.steps[-1] == b.steps[-1] == len(calls), "last call missing")
    return dict(phase_ns=phase, order=order,
                stock_h1=a.horizons[0], trial_h1=b.horizons[0],
                stock_hn=a.horizons[1], trial_hn=b.horizons[1],
                stock_drain_ns=a.drain, trial_drain_ns=b.drain,
                stock_over=a.overwrites, trial_over=b.overwrites,
                stock_repeats=a.repeats, trial_repeats=b.repeats,
                stock_gap_ns=gaps(a), trial_gap_ns=gaps(b),
                stock_inner_ns=gaps(a, 1), trial_inner_ns=gaps(b, 1),
                stock_skips=len(calls)+1-len(a.steps), trial_skips=len(calls)+1-len(b.steps),
                lost_views=len(set(a.steps) - set(b.steps)),
                gained_views=len(set(b.steps) - set(a.steps)),
                lost_hashes=len(fb.absent - fa.absent), gained_hashes=len(fa.absent - fb.absent),
                stock_unresolved=len(fa.unknown), trial_unresolved=len(fb.unknown),
                first_omitted=len(fb.skipped - fa.skipped), first_gained=len(fa.skipped - fb.skipped),
                known_carried=len(fb.deferred - fa.skipped), at_risk=len(fb.unknown - fa.skipped),
                stock_ack_ns=delta(streams[0].sent, a.ack_times),
                trial_ack_ns=delta(streams[1].sent, b.ack_times),
                ack_delta_ns=delta(a.ack_times, b.ack_times))


def summarize(key, rows):
    def worse(field):
        return sum(r["trial_" + field] > r["stock_" + field] for r in rows)

    def peak(field):
        return max(r[field] for r in rows)

    def count(field):
        return sum(r[field] > 0 for r in rows)

    def difference(r, field):
        return r["trial_" + field] - r["stock_" + field]

    for r in rows:
        require(r["known_carried"] + r["at_risk"] == r["first_omitted"], "lost ID accounting")
    return dict(**key, pairs=len(rows),
                h1_behind=sum(difference(r, "h1") < 0 for r in rows),
                hn_behind=sum(difference(r, "hn") < 0 for r in rows),
                hn_ahead=sum(difference(r, "hn") > 0 for r in rows),
                later_drain=worse("drain_ns"), more_over=worse("over"),
                more_repeats=worse("repeats"), more_skips=worse("skips"),
                lost_views=count("lost_views"), gained_views=count("gained_views"),
                stock_max_gap_ns=peak("stock_gap_ns"), trial_max_gap_ns=peak("trial_gap_ns"),
                worse_gap=worse("gap_ns"),
                worst_gap_delta_ns=max(difference(r, "gap_ns") for r in rows),
                worse_inner=worse("inner_ns"),
                worst_inner_delta_ns=max(difference(r, "inner_ns") for r in rows),
                lost_hashes=count("lost_hashes"), gained_hashes=count("gained_hashes"),
                first_omitted=count("first_omitted"), first_gained=count("first_gained"),
                max_omitted=peak("first_omitted"), max_at_risk=peak("at_risk"),
                max_unresolved_stock=peak("stock_unresolved"),
                max_unresolved_trial=peak("trial_unresolved"),
                later_ack=count("ack_delta_ns"), worse_max_ack=worse("ack_ns"),
                worst_ack_delta_ns=peak("ack_delta_ns"))


def encode(rows):
    out = io.StringIO()
    writer = csv.DictWriter(out, fieldnames=rows[0], lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    return out.getvalue().encode()


def study():
    schedule_rows, fifo_rows, delivery, raw = [], [], [], []
    for case, calls in load().items():
        i = next(k for k, c in enumerate(calls) if c.stop)
        horizons = (offset(i+4) + CHEAP, offset(len(calls)) + CHEAP)
        for pattern, costs in patterns(calls):
            runs = [schedule(calls, costs, trial) for trial in (False, True)]
            schedule_rows.append(writer_row(case, pattern, runs, horizons))
            for mode in ("none", "input", "timeout"):
                sent = [] if mode == "none" else probes(runs[0])
                streams = [fifo(r, sent, mode == "input") for r in runs]
                if sent:
                    fifo_rows.append(input_row(case, pattern, mode, streams))
                for hz in (30, 60, 120):
                    key = dict(case=case, pattern=pattern, fifo=mode, hz=hz)
                    rows = [compare(calls, streams, hz, p, order, horizons)
                            for p in phases(hz, i, runs) for order in range(3)]
                    delivery.append(summarize(key, rows))
                    raw.extend(dict(**key, **r) for r in rows)
    return {"schedule": schedule_rows, "fifo": fifo_rows, "delivery": delivery, "phases": raw}


def decision(tables):
    faults = Counter()
    for s in tables["schedule"]:
        faults["burst"] += s["trial_burst"] > s["stock_burst"]
        faults["later_last"] += s["saved_ns"] < 0
        if s["case"] != "fly" and s["pattern"] == "cluster":
            faults["missed_goal"] += s["saved_ns"] < offset(1)
    for s in tables["fifo"]:
        faults["dispatch"] += s["later_dispatch"] > 0
        faults["publication"] += s["worst_publish_delta_ns"] > 0
    for d in tables["delivery"]:
        for k in ("h1_behind", "hn_behind", "later_drain", "more_over", "more_repeats",
                  "lost_views", "worse_gap", "worse_inner", "lost_hashes", "later_ack"):
            faults[k] += d[k]
    return ("REJECT" if any(faults.values()) else "requires review"), dict(faults)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--export", type=Path, help="write all tables into a new directory")
    args = parser.parse_args()
    tables = study()
    if args.export:
        args.export.mkdir(parents=True)
    for name, rows in tables.items():
        data = encode(rows)
        if args.export:
            (args.export / f"{name}.csv").write_bytes(data)
        elif name == "phases":
            require(hashlib.sha256(data).hexdigest() ==
                    "75bbbe08c3d2791236673c346126edf1fcd223f92cc2a061d43810c5443ddf0b", name)
        else:
            require((ROOT / f"{name}.csv").read_bytes() == data, name)
    print(len(tables["phases"]), "paired rows", *decision(tables))
