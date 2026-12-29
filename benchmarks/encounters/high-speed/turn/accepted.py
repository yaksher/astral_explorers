"""Summarize the last motion evaluation per accepted step, excluding rejected trials."""
import csv
from statistics import median

from record import FIELDS


def summarize(case, data):
    def stats(tick, group):
        steps = list(group)
        turn = [s for s in steps if s["turn"] == "1" and s["end"] == s["limit"]]
        times = [float(r["end"]) - float(r["start"]) for r in steps]
        assert times and min(times) >= 0
        return dict(
            case=case, tick=tick, steps=len(steps),
            near=sum(r["near"] == "1" for r in steps),
            turn=len(turn), turn_debris=sum(r["kind"] == "debris" for r in turn),
            turn_one=sum(r["one"] == "1" for r in turn),
            turn_clear=sum(min(float(r["a"]), float(r["b"])) > 0.01 for r in turn),
            max_omega=max(float(r["omega"]) for r in steps),
            min_dt=min(times), median_dt=median(times), max_dt=max(times),
            requested=sum(r["end"] == r["request"] for r in steps),
            shorter=sum(r["end"] != r["limit"] for r in steps),
            ground_boundary=sum(r["ground"] == "1" for r in steps),
            retry=sum(r["retry"] == "1" for r in steps),
            repeated=sum(r["retry"] == "2" for r in steps),
            interior=sum(int(r["mids"]) for r in steps),
        )
    with data.open() as f:
        rows = list(csv.DictReader((line for line in f if line[0].isdigit()), FIELDS.split(",")))
    yield stats("all", rows)
    for t in range(4) if case in ("normal", "oblique", "ridge") else [32, 33]:
        yield stats(t, (r for r in rows if int(r["tick"]) == t))
