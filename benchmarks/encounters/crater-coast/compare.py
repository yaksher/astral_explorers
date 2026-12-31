"""Summarize paired clock-free accepted-boundary CSVs from windows.rs."""
import argparse
import csv
from pathlib import Path

METRICS = ("trials", "refinements", "casts", "batches", "candidates", "starts")
FINAL = ("edits", "manual", "bowls", "skids", "bytes", "debris", "parked", "hits", "lost", "status")


def rows(path):
    with path.open() as source:
        return list(csv.DictReader(source))


def read(arm, case, mode):
    path = arm / "windows" / f"{mode}-{case}"
    data = rows(path / "windows.csv")
    assert (path / "exit").read_text().strip() == "0"
    previous = 0.0 if case == "fly" else 1 / 60
    target = previous
    counts = tick = call = 0
    for r in data:
        if call == 0:
            target = (target if mode == "common" else previous) + 1 / 60
        assert (tick, call) == (int(r["tick"]), int(r["call"]))
        assert float(r["start"]) == previous < float(r["end"]) <= float(r["request"]) == target
        assert r["limited"] == "false"
        assert counts <= int(r["edits"]) <= 16_384
        r["added"] = int(r["edits"]) - counts
        counts = int(r["edits"])
        assert counts == int(r["manual"]) + int(r["bowls"]) + int(r["skids"])
        if mode == "common" and r["request"] != r["end"]:
            call += 1
        else:
            tick += 1
            call = 0
        previous = float(r["end"])
    assert tick == 1800 and call == 0
    if mode == "natural":
        trace = rows(arm / "saturn-4" / f"{case}-trace.csv")
        assert len(trace) == (1200 if case == "fly" else 181)
        assert all(a["state"] == b["state"] for a, b in zip(data, trace))
    return data


def summarize(data, case, mode, arm, lo, hi):
    block = [r for r in data if lo <= int(r["tick"]) < hi]
    first, last = block[0], block[-1]
    out = dict(case=case, schedule=mode, arm=arm, first_tick=lo, last_tick=hi - 1,
               start=first["start"], end=last["end"], requests=len(block),
               short=sum(r["end"] != r["request"] for r in block))
    for key in (*METRICS, "added"):
        m = max(block, key=lambda r: int(r[key]))
        out[key] = sum(int(r[key]) for r in block)
        out["max_" + key] = m[key]
        out["at_" + key] = m["tick"] + "/" + m["call"]
    growing = [r for r in block if r["added"]]
    out["growing"] = len(growing)
    out["prior_records"] = sum(int(r["edits"]) - r["added"] for r in growing)
    out["last_growth_tick"] = growing[-1]["tick"] if growing else ""
    for key in FINAL:
        out[key] = last[key]
    out["max_reach_m"] = max(float(r["reach_m"]) for r in block)
    out["max_wet"] = max(int(r["wet"]) for r in block)
    return out


def compare(before, after):
    for case in ("500", "250", "fly"):
        for mode in ("natural", "common"):
            a, b = [read(arm, case, mode) for arm in (before, after)]
            if mode == "common":
                assert [r["end"] for r in a if r["end"] == r["request"]] == [
                    r["end"] for r in b if r["end"] == r["request"]]
            for lo, hi in [(0, 1), (0, 1200 if case == "fly" else 181),
                           (0, 180), (180, 600), (600, 1800), (0, 1800)]:
                for name, data in [("before", a), ("after", b)]:
                    yield summarize(data, case, mode, name, lo, hi)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("before", type=Path)
    cli.add_argument("after", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    summary = list(compare(args.before, args.after))
    with args.output.open("x") as dest:
        writer = csv.DictWriter(dest, fieldnames=summary[0], lineterminator="\n")
        writer.writeheader()
        writer.writerows(summary)
