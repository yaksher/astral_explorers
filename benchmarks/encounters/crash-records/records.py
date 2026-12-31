"""Compare ordinary, clock-free producer output with the frozen model-457 calls."""
import argparse
import csv
import gzip
import hashlib
import math
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SATURN = {"500": 181, "250": 181, "fly": 1200}
PAIRS = {f"{family}-{shot}": 10 for family in ("pair", "tank")
         for shot in ("head", "glance", "opposed", "clear", "slow")}
PAIRS.update({"pair-preset": 490, "pair-bulk": 10, "pair-mirror": 10, "pair-warp": 10})
GROUND = {f"ground-{name}": 4 for name in ("normal", "oblique", "ridge", "earth", "earth-intact", "slow")}
GROUND.update({"ground-landing": 120, "ground-clear": 3})
CASES = SATURN | PAIRS | GROUND
COUNTS = ("trials", "refinements", "casts", "coupled_steps", "batches", "candidates")
MARKERS = "tick,start_s,end_s,state,without_counts,starts_hash,events_hash,starts,first_s,last_s,first_closing_m_s,reversals,limited"
WORK = "tick,time_s,step_ms,trials,refinements,casts,coupled_steps,batches,debris,edits,hits,parts_lost,altitude_m,surface_m_s,status"
STEPS = "case,step,start_s,requested_s,end_s,status,limited,bodies,starts,total,trials,casts,refinements,candidates,coupled,digest,wall_ns"
TICKS = "case,tick,start_s,requested_s,end_s,interrupt,status,revision,debris,mass_kg,batches,trials,casts,refinements,candidates,limited"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read(path, header=None):
    with path.open(newline="") as stream:
        rdr = csv.DictReader(stream, strict=True)
        if header:
            require(rdr.fieldnames == header.split(","), f"{path}: unexpected header")
        rows = list(rdr)
        require(rows and all(None not in row and None not in row.values() for row in rows),
                f"{path}: empty or malformed rows")
        return rows


def saturn(folder, case, markers):
    work = read(folder / f"{case}-work.csv", WORK)
    states = read(folder / f"{case}-trace.csv", "tick,state")
    logs = read(folder / f"{case}-markers.csv", MARKERS) if markers else [None] * len(work)
    previous = 0. if case == "fly" else 1 / 60
    for i, (row, trace, log) in enumerate(zip(work, states, logs, strict=True)):
        require(row["tick"] == trace["tick"] == str(i), f"{case}: tick {i}")
        require(float(row.pop("step_ms")) == 0., f"{case}: use clock-free traces")
        row.update(case=case, state=trace["state"])
        if log:
            require((log["tick"], log["state"]) == (row["tick"], row["state"]),
                    f"{case}: markers disagree at {i}")
            require(float(log["start_s"]) == previous and
                    f"{float(log['end_s']):.9f}" == row["time_s"], f"{case}: marker clock {i}")
            row.update(log)
        end = float(row.get("end_s", row["time_s"]))
        require(previous < end <= previous + 1 / 60 + 1e-9, f"{case}: bad advance {i}")
        previous = end
        yield row


def natural(folder, case):
    ground = case in GROUND
    path = folder / case
    data = read(path / "ticks.csv", TICKS) if ground else read(path / "steps.csv", STEPS)
    previous = 0.
    for i, row in enumerate(data):
        if ground:
            row["state"] = sha(path / f"tick-{i+1}.bin")
        else:
            require(not row.pop("wall_ns"), f"{case}: use untimed steps")
            row.update(tick=row.pop("step"), state=row.pop("digest"), coupled_steps=row.pop("coupled"))
        require(row["case"] == case and row["tick"] == str(i + int(ground)), f"{case}: row {i}")
        start, end, requested = (float(row[k]) for k in ("start_s", "end_s", "requested_s"))
        length = 10 if case == "pair-warp" and i == 0 else 1
        require(previous == start < end <= requested + 1e-12 and
                abs(start + length/60 - requested) < 1e-12, f"{case}: bad clock {i}")
        previous = end
        yield row


def load(folder, case, markers=True):
    rows = list(saturn(folder, case, markers) if case in SATURN else natural(folder, case))
    require(len(rows) == CASES[case], f"{case}: got {len(rows)} of {CASES[case]} calls")
    for r in rows:
        require(r.get("limited", "false") == "false", f"{case}: limited at {r['tick']}")
        require(re.fullmatch("[0-9a-f]{64}" if case in GROUND else "[0-9a-f]{16}", r["state"]),
                f"{case}: malformed state")
        for field in COUNTS:
            if field in r:
                require(int(r[field]) >= 0, f"{case}: negative {field}")
    return rows


def stock():
    data = {case: [] for case in CASES}
    with gzip.open(HERE / "stock.csv.gz", "rt", newline="") as f:
        for row in csv.DictReader(f):
            data[row["case"]].append(row)
    for case, rows in data.items():
        require(len(rows) == CASES[case], f"{case}: bad stock length")
    return data


def stats(rows, key):
    values = [int(r[key]) for r in rows]
    ordered = sorted(values)
    pct = lambda p: ordered[math.ceil(len(values) * p / 100) - 1]
    return dict(total=sum(values), p95=pct(95), p99=pct(99), peak=ordered[-1],
                first_peak_tick=rows[values.index(ordered[-1])]["tick"])


def differences(ref, rows):
    """Report each first differing field and the total number of differing calls."""
    changed = {}
    for a, b in zip(ref, rows, strict=True):
        for key, value in b.items():
            if a[key] != value:
                changed.setdefault(key, [b["tick"], a[key], value, 0])[3] += 1
    return changed


def compare(case, ref, rows):
    changed = differences(ref, rows)
    scope = "" if case not in SATURN or "without_counts" in rows[0] else " (no marker file checked)"
    label = "different" if changed else "match"
    print(f"{case} {len(rows)} calls {label}{scope}")
    for k, (tick, old, new, count) in changed.items():
        print(f"  {k} first tick {tick}  {old!s} -> {new!s}  ({count} changed)")
    for key in COUNTS:
        if key in changed:
            print(f"  {key} stock {stats(ref, key)} trial {stats(rows, key)}")
    if {"time_s", "start_s", "end_s", "requested_s"} & changed.keys():
        print("  Unequal epochs. Call totals and same-index differences are diagnostic only.")
    return not changed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--saturn", type=Path, help="folder of CASE-{trace,work,markers}.csv")
    parser.add_argument("--natural", type=Path, help="folder of ground-*, pair-* and tank-* directories")
    parser.add_argument("--plain", action="store_true", help="Saturn example trace + work only, omit markers")
    parser.add_argument("--case", action="append", choices=CASES, help="restrict to one or more named cases")
    args = parser.parse_args()
    cases = args.case or [k for k in CASES if (args.saturn if k in SATURN else args.natural)]
    if not cases:
        parser.error("supply --saturn or --natural")
    expected = stock()
    ok = True
    for case in cases:
        folder = args.saturn if case in SATURN else args.natural
        if not folder:
            parser.error(f"missing input folder for {case}")
        try:
            ok &= compare(case, expected[case], load(folder, case, not args.plain))
        except (ValueError, OSError, csv.Error) as e:
            print(f"{case} INVALID {e}", file=sys.stderr)
            ok = False
    return int(not ok)


if __name__ == "__main__":
    sys.exit(main())
