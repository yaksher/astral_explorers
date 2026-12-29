"""Emit a deterministic input matrix, or audit a completed Metal CSV capture."""
import csv
from dataclasses import replace
from math import fsum, isfinite
from pathlib import Path
import sys

from reference import CASES, SUBDIVISIONS, continuous, endpoint

# These dispatches must fail closed. No partial state is a usable endpoint.
INVALID = {
    "mass": (replace(CASES["compress"], ma=0), 16, 8, 1),
    "step": (CASES["compress"], 4, 8, 1),
    "budget": (CASES["compress"], 16, 1, 2),
    "overlap": (replace(CASES["recontact"], diameter=.91), 16, 8, 3),
}


def matrix():
    for name, p in CASES.items():
        for n in SUBDIVISIONS:
            for method in ("BE", "split"):
                yield (name, method, n), p, 8, 0
    for name, (p, n, budget, status) in INVALID.items():
        yield (name, "split", n), p, budget, status


def inputs():
    for (name, method, n), p, budget, _ in matrix():
        print(name, p.ma, p.mb, p.k, p.damping, p.onset, p.cap, p.failure, p.diameter,
              p.speed, p.mode, p.ticks, n, int(method == "split"), int(p.reverse), budget)


def ledger(p, s):
    recoverable = 0. if s["break_s"] >= 0 else p.k*s["q"]**2/2
    sinks = ("plastic", "projection", "viscous", "numerical", "fracture", "contact")
    return p.energy-p.mu*s["v"]**2/2-recoverable-fsum(s[k] for k in sinks)


def check(key, p, budget, status, s):
    name, method, n = key
    if not all(map(isfinite, s.values())) or s["status"] != status:
        raise ValueError(f"{key} nonfinite or unexpected status {s['status']}")
    if status:
        if s["elapsed"] >= p.ticks/60:
            raise ValueError(f"{key} accepted incomplete state")
        return
    if not p.ticks*n <= s["segments"] <= p.ticks*n*budget:
        raise ValueError(f"{key} segment count")
    if not 0 <= s["set"] <= p.cap+1e-7 or s["hits"] != int(s["hit_s"] >= 0):
        raise ValueError(f"{key} shortening or contact count")
    if min(s[k] for k in ("projection", "plastic", "viscous", "numerical", "fracture", "contact")) < 0:
        raise ValueError(f"{key} negative payment")
    if method == "split" and (s["numerical"] or s["projection"]):
        raise ValueError(f"{key} unexpected numerical sink")
    if abs(s["elapsed"]-p.ticks/60) > 1e-7:
        raise ValueError(f"{key} did not cover interval")
    if s["hit_s"] >= 0 and not 0 <= s["break_s"] < s["hit_s"] <= s["elapsed"]:
        raise ValueError(f"{key} invalid contact clock")
    scale = max(1., p.energy)
    if abs(ledger(p, s)) > .001*scale:
        raise ValueError(f"{key} energy residual {ledger(p,s)}")
    oracle = continuous(p) if method == "split" else endpoint(p, n)
    for k, target in oracle.items():
        if k.endswith("_s"):
            tol = 1e-6
        elif k == "set":
            tol = 1e-6
        elif k in ("peak", "q"):
            tol = 1e-4
        elif k in ("v", "hit_impulse"):
            tol = .005
        else:
            tol = .001*max(1., abs(target))
        if abs(s[k]-target) > tol:
            raise ValueError(f"{key} {k} {s[k]} vs {target}, tolerance {tol}")


def audit(path):
    with Path(path).open() as f:
        rows = list(csv.DictReader(f))
    if not rows or len({r["device"] for r in rows}) != 1 or not rows[0]["device"].strip():
        raise ValueError("absent or inconsistent GPU")
    expected = list(matrix())
    if len(rows) != len(expected):
        raise ValueError("missing or extra result")
    worst = {m: {} for m in ("BE", "split")}
    failures = []
    missed = []
    for (key, p, budget, status), row in zip(expected, rows):
        if key != (row["case"], row["method"], int(row["n"])):
            raise ValueError("matrix mismatch")
        s = {k: float(v) for k, v in row.items() if k not in ("device", "case", "method")}
        try:
            check(key, p, budget, status, s)
        except ValueError as err:
            failures.append(str(err))
        if status:
            continue
        r = continuous(p)
        metrics = dict(set_um=1e6*abs(s["set"]-r["set"]),
                       ledger_ppm=1e6*abs(ledger(p,s))/max(1., p.energy),
                       fracture_J=abs(s["fracture"]-r["fracture"]))
        for event in ("break", "hit", "yield", "cap"):
            a, b = s[event+"_s"], r[event+"_s"]
            if (a >= 0) != (b >= 0):
                missed.append((key, event))
            elif a >= 0:
                metrics[event+"_us"] = 1e6*abs(a-b)
        for field, value in metrics.items():
            record = worst[key[1]]
            record[field] = max((value, key), record.get(field, (-1., key)))
    print(rows[0]["device"], len(rows), "dispatch lanes,", len(failures), "failures")
    for method, measures in worst.items():
        for field, (value, key) in measures.items():
            print(method, field, f"{value:.8g}", key[0], key[2])
    print("Event presence differences vs continuum", missed)
    if failures:
        raise ValueError("\n".join(failures))


if __name__ == "__main__":
    if sys.argv[1:] == ["--cases"]:
        inputs()
    elif len(sys.argv) == 2:
        audit(sys.argv[1])
    else:
        sys.exit("audit.py --cases | CAPTURE.csv")
