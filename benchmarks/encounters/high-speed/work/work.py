"""Decode the separate instrumented trial records into per-step counters."""
from collections import Counter
from zipfile import ZipFile
import ast
import csv
from pathlib import Path
import sys

from report import CASES, save

src, dst = map(Path, sys.argv[1:])
trial_rows, work_rows = [], []
with ZipFile(src) as z:
    for case in CASES:
        tick = None
        last = None
        ticks = []
        for line in z.read(f"repeat-stock/{case}.log").decode().splitlines():
            tag, _, rest = line.partition(",")
            if tag == "tick":
                tick = int(rest)
                ticks.append(Counter())
                last = None
            elif tag == "slots":
                slots, quiet = map(int, rest.split(","))
            elif tag == "trial":
                t, dt, reason, span, bodies, pairs, close, built, visits, casts, narrow, advances, *_ = rest.split(",")
                t, dt = float(t), float(dt)
                c = ticks[tick]
                c[reason] += 1
                c["visits"] += slots.bit_count()
                c["internal_replays"] += int(advances) - 1
                if last and last[0] == t and dt < last[1]:
                    c["shorter"] += 1
                    c["repeat_slots"] += (slots & last[2]).bit_count()
                last = (t, dt, slots) if reason in ("floor", "onset", "unresolved", "support") else None
            elif tag == "patch":
                for key, v in zip(("location_miss", "location_hit", "plane_miss", "plane_hit"),
                                  ast.literal_eval(rest), strict=True):
                    ticks[tick][key] = v
        for i, c in enumerate(ticks):
            cols = "full prefix zero floor onset unresolved support internal_replays visits shorter repeat_slots location_miss location_hit plane_miss plane_hit"
            trial_rows.append(dict(case=case, tick=i, **{k: c[k] for k in cols.split()}))

    labels = [(c, k) for c, args in CASES.items() for k in range(int(args[-1]))]
    with (dst / "small.csv").open() as f:
        labels.extend((r["case"], int(r["tick"])) for r in csv.DictReader(f))
    for arm in ("base", "cache", "patch", "both"):
        samples = []
        for case in (*CASES, "small"):
            lines = z.read(f"demand-{arm}/{case}.log").decode().splitlines()
            samples.extend(ast.literal_eval(s.split(",", 1)[1]) for s in lines if s.startswith("work,"))
        for (case, tick), sample in zip(labels, samples, strict=True):
            keys = "depth_queries relief_evals depth_weak planes plane_hits plane_replacements"
            work_rows.append(dict(arm=arm, case=case, tick=tick, **dict(zip(keys.split(), sample, strict=True))))

save(dst, "trials.csv", trial_rows)
save(dst, "queries.csv", work_rows)
