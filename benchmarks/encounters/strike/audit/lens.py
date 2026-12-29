"""Second conditional deadline test for released, rigid, axially symmetric singletons."""
from dataclasses import replace
from math import dist, hypot, sqrt
from pathlib import Path
import sys

from controls import records
from audit import emit, require
from bounds import cover
from capture import vector, solid
from geometry import add, scale, unit, sub


def lens(a, b, t, speed, duration):
    """Enclose points reached from both ends subject to a component rate bound."""
    d = dist(a, b)
    require(0 <= t <= 1 and speed*duration >= d, 'inconsistent reach')
    center = add(scale(1-t, a), scale(t, b))
    radius = sqrt(t*(1-t)*((speed*duration)**2-d*d))
    return center, radius


def enclosure(row, pair, origin):
    (p, f), (q, g) = pair
    start, end = solid(p), solid(q)
    dt = float(q["end_s"]) - float(p["end_s"])
    goal = float(row["deadline_s"])
    t = (goal - float(p["end_s"])) / dt
    for r, frame, shape in ((p,f,start), (q,g,end)):
        require(r["end_s"] == frame["time_s"] and r["part"] == "2-Aft"
                and r["mass"] == frame["mass"] == "125"
                and all(frame[k] == row[k] for k in ("full","substrate"))
                and dist(shape.center, sub(vector(frame), origin)) < 1e-8
                and all(hypot(*vector(frame, k)) < 1e-10 for k in ("drift_", "turn_")),
                "not a rigid singleton")
    require(all(abs(float(p[k]) - float(q[k])) < 1e-12 for k in ("length", "radius", "top"))
            and abs(float(q["start_s"])-float(p["end_s"])) < 2e-12
            and q["stage"] in ("motion","arrival") and g["frozen"] == "true",
            "invalid singleton span")
    # Two separate hypotheses. Their sum, weighted by radius, can differ
    # from the scalar speed hypothesis used in the general deadline check.
    def speed(prefix, u, v):
        return 1.25 * max(hypot(*vector(f,prefix)), hypot(*vector(g,prefix)), dist(u,v)/dt)
    linear = speed("v", start.center, end.center)
    spin = speed("w", start.axis, end.axis)
    c, dc = lens(start.center, end.center, t, linear, dt)
    a, da = lens(start.axis, end.axis, t, spin, dt)
    normal = unit(a)
    # For circular sections a minimum rotation from one axis to the other
    # moves any point by at most arm * axis chord. Ignore axial roll.
    rotate = (da + dist(a, normal)) * start.bound
    return dict(case=row["case"], step=row["lo_step"], end=row["hi_step"], bed=row["bed"],
                time_s=goal, prior=row["status"], fraction=t,
                speed_mps=linear, spin_radps=spin, center_m=dc, rotation_m=rotate,
                reach_m=dc+rotate+2e-6, threshold_m=.005, shape=replace(start, center=c, axis=normal))


def evaluate(reader, folder, rows):
    info, = records(folder/"frame.csv")
    origin = vector(info, "origin_")
    steps = {row[k] for row in rows for k in ("lo_step", "hi_step")}
    frames = {}
    for p, f in zip(records(folder/"path.csv"), records(folder/"frames.csv"), strict=True):
        if p["step"] in steps:
            key = ("step", "owner", "index")
            index = tuple(p[k] for k in key)
            require(index == tuple(f[k] for k in key) and index not in frames, "bad frame")
            frames[index] = p, f
    jobs = []
    for row in rows:
        pair = [frames[row[k], row["owner"], row["index"]] for k in ("lo_step", "hi_step")]
        jobs.append(enclosure(row, pair, origin))
    cover(reader, folder, jobs)
    for result in jobs:
        result["status"] = "conditional" if result["lower_m"] is not None else "open"
    return jobs


if __name__ == "__main__":
    reader, raw, out = map(Path, sys.argv[1:4])
    for arm in sys.argv[4:] or ("stock", "refit", "extras", "refit-extras"):
        groups = {}
        for row in records(out / arm / "reports/recovery.csv"):
            if row["tick"] == "2" and row.get("part") == "2-Aft":
                groups.setdefault(row["case"], []).append(row)
        results = []
        for case, rows in groups.items():
            folder = raw / arm / case
            if arm.endswith("extras"):
                folder /= "ground-normal"
            results.extend(evaluate(reader, folder, rows))
        emit(out / arm / "reports/lens.csv", results)
