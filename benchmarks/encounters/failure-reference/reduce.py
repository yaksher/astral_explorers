"""Run the independent reference or reduce both sets of recorded observations."""
import csv
import json
import math
from itertools import islice
from pathlib import Path
import sys

from reference import calibrate, observations, shots


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2] / "dist/14-failure-reference"
REF = (100000, 200000, 400000)
ARMS = [("bridge", 38400), ("bridge", 96000), ("pulse", 960), ("pulse", 15360), ("spent", 960)]
EVENTS = ("yield_s", "jam_s", "break_s")
if not __debug__:
    raise RuntimeError("Verification needs assertions")


def csv_file(path, rows):
    with path.open("w", newline="") as f:
        writer = csv.DictWriter(f, rows[0].keys(), lineterminator="\n")
        writer.writeheader()
        for row in rows:
            assert row.keys() == rows[0].keys()
            writer.writerow({k:format(v, ".10g") if type(v) == float else v for k, v in row.items()})


def read_pair(out, name, mode, hz, differences):
    base = out/f"{name}-{mode}-{hz}"
    with open(f"{base}-0.csv") as f, open(f"{base}-1.csv") as g:
        for a, b in zip(csv.DictReader(f), csv.DictReader(g), strict=True):
            row = {k:float(x) for k, x in a.items()}
            for k, x in row.items():
                y = float(b[k])
                if k in ("step", "jammed", "broken"):
                    assert x == y
                assert abs(x-y) < 1e-9*max(1., abs(x)), (name, mode, hz, k, x, y)
                differences[k] = max(differences.get(k, 0.), abs(x-y))
            yield row


def summarize(name, case, mode, hz, stream):
    contact = mode in ("contact", "bridge")
    key = dict(shot=name, mode=mode, hz=hz)
    e0 = case.speed**2/8
    event = dict.fromkeys(EVENTS, None)
    peak = dict(load_N=0., travel_m=0., set_m=0., ratio=0.)
    reactions = {}
    for i in range(1, 5):
        reactions[f"F{i}_N"] = reactions[f"M{i}_Nm"] = 0.
    errors = dict(p_Ns=0., l_Nms=0., energy_rel=0.)
    checkpoints, history = [], {}
    release = None
    count = 0
    latched = False
    for count, r in enumerate(stream, 1):
        assert r["step"] == count and all(map(math.isfinite, r.values()))
        t = count/hz
        if contact:
            if r["gap"] >= 0. and not release:
                release = t
            if release:
                assert r["gap"] >= 0.
        j = r["j"]
        moving = .5*case.bulk*j*j
        projectile = (case.speed-4*j)**2/8
        pad = .5*case.k*min(0., r["gap"])**2
        energy = moving+projectile+pad+sum(r[k] for k in ("vibration", "elastic", "plastic", "damping", "loss", "remaining"))
        errors["energy_rel"] = max(errors["energy_rel"], abs(energy/e0-1))
        errors["p_Ns"] = max(errors["p_Ns"], r["internal_p"])
        errors["l_Nms"] = max(errors["l_Nms"], r["internal_l"])
        peak["load_N"] = max(peak["load_N"], r["load"])
        peak["travel_m"] = max(peak["travel_m"], r["travel"])
        peak["set_m"] = max(peak["set_m"], r["set"])
        peak["ratio"] = max(peak["ratio"], r["ratio"])
        vector = []
        for i in range(1, 5):
            fx, fy, m = r[f"f{i}x"], r[f"f{i}y"], r[f"m{i}"]
            vector += [fx, fy, m]
            reactions[f"F{i}_N"] = max(reactions[f"F{i}_N"], math.hypot(fx, fy))
            reactions[f"M{i}_Nm"] = max(reactions[f"M{i}_Nm"], abs(m))
        if (count*320)%hz == 0:
            history[count*320//hz] = vector + [r["set"], r["travel"], r["overload"]]
        assert r["overload"] < 1 and bool(r["broken"]) == (r["travel"] >= .02)
        latched |= r["set"] >= .004
        if mode in ("contact", "exp"):
            r["jammed"]=latched
        assert bool(r["jammed"]) == latched
        fired = []
        for typ, condition in zip(EVENTS, [r["overload"] > 0, latched, r["broken"]]):
            if condition and event[typ] is None:
                event[typ]=t
                fired.append(typ[:-2])
        if count == 1 or fired or t == .125:
            tag = "+".join(fired) if fired else ("start" if count == 1 else "end")
            checkpoints.append(dict(
                **key, event=tag, t_s=t, slider_J=projectile, bulk_J=moving, pad_J=pad,
                angular_Nms=-case.y*j, energy_error_J=energy-e0,
                **{k:float(v) for k, v in r.items() if k != "step"},
            ))
    assert count and (count == hz//8 or event["break_s"] == count/hz)
    assert not contact or release
    assert errors["p_Ns"] < 1e-7 and errors["l_Nms"] < 1e-7
    assert errors["energy_rel"] < 1e-3, (key, errors)
    assert abs(j-case.j) < 1e-3*case.j, (key, j, case.j)
    if mode == "pulse":
        assert r["remaining"] > 0. and abs(case.credit-r["work"]-r["loss"]-r["remaining"]) < 1e-9
    if mode == "spent":
        assert not any(event.values()) and peak["travel_m"] == peak["set_m"] == r["work"] == 0
    summary = dict(**key, release_s=release, **event, end_s=t, **peak, overload=r["overload"],
                   retained_set_m=r["set"], impulse_Ns=j, angular_Nms=-case.y*j,
                   vx_m_s=j/case.mass, spin_rad_s=case.lever*j/case.inertia,
                   dx_m=r["integral"]/case.mass, theta_rad=case.lever*r["integral"]/case.inertia,
                   initial_J=e0, slider_J=projectile, bulk_J=moving, pad_J=pad,
                   vibration_J=r["vibration"], elastic_J=r["elastic"], plastic_J=r["plastic"],
                   damping_J=r["damping"], work_J=r["work"], loss_J=r["loss"], remaining_J=r["remaining"],
                   **errors)
    return dict(summary=summary, peaks=dict(**key, **reactions), snapshots=checkpoints, history=history)


def calculate(out):
    calibrate(out/"shots.csv")
    with (out/"reference.jsonl").open("w") as f:
        for name, case in shots(out/"shots.csv"):
            for mode in ("contact", "exp"):
                for hz in REF:
                    result = summarize(name, case, mode, hz, observations(case, hz, mode == "exp"))
                    print(json.dumps(result, allow_nan=False), file=f, flush=True)
            print(name, flush=True)


def signature(summary):
    return "-".join(k[:-2] for k in EVENTS if summary[k] is not None) or "elastic"


def difference(actual, oracle):
    """Peak differences include the stop. Field differences use common epochs."""
    a, b = actual["summary"], oracle["summary"]
    assert a["shot"] == b["shot"]
    history = {int(k):v for k, v in actual["history"].items()}
    base = {int(k):v for k, v in oracle["history"].items()}
    common = sorted(history.keys() & base.keys())
    stride = 320 // math.gcd(320, a["hz"], b["hz"])
    assert common and common == list(range(stride, 1+int(min(a["end_s"], b["end_s"])*320+1e-8), stride))
    field = [0.]*15
    for k in common:
        field = [max(m, abs(x-y)) for m, x, y in zip(field, history[k], base[k], strict=True)]
    peak_force, peak_moment = [
        max(abs(actual["peaks"][f"{key}{i}_{unit}"]-oracle["peaks"][f"{key}{i}_{unit}"])
            for i in range(1, 5))
        for key, unit in [("F", "N"), ("M", "Nm")]]
    dt = {}
    for key in (*EVENTS, "release_s"):
        dt[key] = abs(a[key]-b[key]) if a[key] and b[key] else None
    return dict(shot=a["shot"], mode=a["mode"], hz=a["hz"], vs=b["mode"], vs_hz=b["hz"],
                events=signature(a), expected=signature(b), **dt,
                load_rel=abs(a["load_N"]/b["load_N"]-1), j_rel=abs(a["impulse_Ns"]/b["impulse_Ns"]-1),
                peak_force_N=peak_force, peak_moment_Nm=peak_moment,
                peak_set_m=abs(a["set_m"]-b["set_m"]), peak_travel_m=abs(a["travel_m"]-b["travel_m"]),
                through_s=common[-1]/320, force_N=max(field[0:12:3]+field[1:12:3]),
                moment_Nm=max(field[2:12:3]), set_m=field[12], travel_m=field[13], overload=field[14])


def check_refinement(d):
    assert d["events"] == d["expected"], d
    assert max(d[k] or 0. for k in (*EVENTS, "release_s")) < 20e-6, d
    assert max(d["load_rel"], d["j_rel"]) < .001, d
    assert max(d["peak_travel_m"], d["peak_set_m"], d["set_m"], d["travel_m"]) < 5e-6, d
    assert max(d["force_N"], d["peak_force_N"]) < .01 and max(d["moment_Nm"], d["peak_moment_Nm"]) < .005, d


def check_solver(d):
    """Regression ceilings for this fixture only, fitted after measurement."""
    assert d["events"] == d["expected"], d
    max_dt = max(d[k] or 0. for k in EVENTS)
    if d["mode"] == "bridge":
        assert max(d["load_rel"], d["j_rel"]) < .001, d
        assert max_dt < 35e-6 and d["peak_travel_m"] < .00004, d
        assert d["force_N"] < .008 and d["moment_Nm"] < .001, d
    else:
        assert max_dt <= 1/d["hz"] and d["peak_travel_m"] < .0001, d
        assert d["force_N"] < .14 and d["moment_Nm"] < .017, d
        assert d["peak_set_m"] < (.00028 if d["hz"] == 960 else .000015), d


def initial_response(out, name, case):
    """Compare the first 1/960 s. No fitted material parameters or prior state."""
    for mode, hz in [("contact", 480000), ("bridge", 96000), ("exp", 480000), ("pulse", 960)]:
        if mode in ("contact", "exp"):
            stream = observations(case, hz, mode == "exp")
        else:
            stream = read_pair(out, name, mode, hz, {})
        r = next(islice(stream, hz//960 - 1, None))
        assert r["step"] == hz//960 and r["overload"] == 0.
        if mode == "exp":
            local = -case.j*math.expm1(-1/(960*.025))
        elif mode == "pulse":
            local = r["load"]/960
        else:
            local = r["j"]
        yield dict(shot=name, mode=mode, hz=hz, bulk_Ns=r["j"], local_Ns=local,
                   f1x_N=r["f1x"], f2x_N=r["f2x"], m2_Nm=r["m2"],
                   travel_m=r["travel"], overload=r["overload"])


def report(out):
    results = out/"results"
    results.mkdir(exist_ok=True)
    with (out/"reference.jsonl").open() as f:
        data = [json.loads(line) for line in f]
    ordered, first = [], []
    for name, case in shots(out/"shots.csv"):
        first.extend(initial_response(out, name, case))
        for mode, hz in ARMS:
            diffs = {}
            result = summarize(name, case, mode, hz, read_pair(out, name, mode, hz, diffs))
            ordered.append(dict(shot=name, mode=mode, hz=hz, **diffs))
            data.append(result)
    seen = {}
    for result in data:
        s = result["summary"]
        key = (s["shot"], s["mode"], s["hz"])
        assert key not in seen
        seen[key] = result
    assert len(seen) == 12*(6+len(ARMS))
    bounds = []
    for name, case in shots(out/"shots.csv"):
        for mode in ["contact", "exp"]:
            for lo, hi in zip(REF, REF[1:]):
                d = difference(seen[name, mode, lo], seen[name, mode, hi])
                if hi == REF[-1]:
                    check_refinement(d)
                bounds.append(d)
        for mode, hz in ARMS:
            if mode == "spent":
                continue
            reference = "contact" if mode == "bridge" else "exp"
            d = difference(seen[name, mode, hz], seen[name, reference, REF[-1]])
            check_solver(d)
            bounds.append(d)
            if mode == "pulse" and hz == 960:
                split = difference(seen[name, mode, hz], seen[name, "contact", REF[-1]])
                split["load_rel"] = None  # internal envelope versus actual contact
                bounds.append(split)
    # Lock both the positive controls and observed negative result. A move
    # in either direction calls for inspecting the traces again.
    pairs = [d for d in bounds if d["mode"] == "pulse" and d["vs"] == "contact"]
    assert sum(d["events"] != d["expected"] for d in pairs) == 9
    for label, events in [("short", "yield-jam-break"), ("long", "yield-jam")]:
        [d] = [row for row in pairs if row["shot"] == "seam-"+label]
        assert d["events"] == "yield" and d["expected"] == events
    for filename, entries in [
            ("summary", [r["summary"] for r in data]),
            ("peaks", [r["peaks"] for r in data]),
            ("events", [row for r in data for row in r["snapshots"] if r["summary"]["hz"] in (400000, 960, 96000)]),
            ("errors", bounds), ("order", ordered), ("first", first)]:
        csv_file(results/f"{filename}.csv", entries)
    (results/"shots.csv").write_bytes((out/"shots.csv").read_bytes())


if __name__ == "__main__":
    action, name = sys.argv[1:]
    folder = (ROOT/name).resolve()
    assert folder.parent == ROOT
    {"reference": calculate, "report": report}[action](folder)
