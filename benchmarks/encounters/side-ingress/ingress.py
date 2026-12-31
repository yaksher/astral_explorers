"""Follow one wall label and fixed ground sites in the original 457 recording."""
import csv
import gzip
import hashlib
import itertools
import json
import math
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "floor-feasible"))
from geometry import (INPUT, Bed, R, add, cross, direct, dot, fixed, floor,
                      magnitude, mul, point, report, solid, sub, unit, vec, wall)
from bed import rotate

POSE_SHA = "ce82068c3fd8f5b29b23a4aad63234e215889165687c70925fb990e3d7374ab1"
JOURNAL_SHA = "2ccbd1d05578c5a252a02265d84322958b28c996ae378e7a5a2167b8d76f43ef"
GRID = tuple(itertools.product((-1, 0, 1), repeat=2))


def one(rows):
    row, = rows
    return row


def load():
    raw = (INPUT / "cut-depth/results/poses.json.gz").read_bytes()
    assert hashlib.sha256(raw).hexdigest() == POSE_SHA
    archive = json.loads(gzip.decompress(raw))
    assert archive["source"] == "525f8ccf0a14e21313cb15b7510b9045006962ab"
    v = archive["500"]
    report.check_markers(v)
    bed = Bed(v["journals"]["12"])
    assert hashlib.sha256(bytes.fromhex(bed.raw)).hexdigest() == JOURNAL_SHA
    assert (bed.count, len(bed.bowls), len(bed.skids)) == (389, 43, 346)

    # Separate the physical rows at 4398 from the position pass after 4400.
    rows = [r for r in v["audit"] if r["seq"] == "4398" and r["kind"] == "velocity"
            and "27" in (r["a"], r["b"])]
    assert {(r["a"], r["b"]) for r in rows} == {("27", "29"), ("31", "27")}
    assert len(rows) == 2
    for r in rows:
        assert float(r["closing"]) < 0 and float(r["push"]) == 0
        assert magnitude(vec(r["impulse"])) == 0
    split = []
    positions = {}
    for body in ("27", "29"):
        poses = {r["seq"]: r for r in v["audit"] if r["kind"] == "pose" and r["id"] == body}
        a, b = poses["4397"], poses["4403"]
        positions[body] = (a["center"], b["center"])
        for q in ("4397", "4398", "4400", "4401", "4402", "4403"):
            assert poses[q]["center"] == (a if int(q) <= 4400 else b)["center"]
            assert all(poses[q][k] == a[k] for k in a if k not in ("seq", "phase", "center", "k"))
        delta = report.change(a, b)
        split.append(dict(body=body, time_s=a["time"], dx_m=delta[0], dy_m=delta[1],
                          dz_m=delta[2], shift_m=magnitude(delta),
                          impulse_Ns=float(a["mass"])*magnitude(report.change(a, b, "velocity")),
                          work_J=report.work(a, b)))

    def steps(q, stage):
        return [r for r in v["audit"] if r["kind"] == "step" and r["seq"] == q
                and r["stage"] == stage and r["id"] == "27"]

    pre, incoming = steps("4397", "free"), steps("4404", "free")
    assert (len(pre), len(incoming)) == (5, 4)
    after = one(r for r in v["shapes"] if r["seq"] == "4403" and r["id"] == "27")
    poses = dict(prior=pre[-2], before=pre[-1], split=dict(after, time=v["clock"]["4403"]["time"]),
                 first=incoming[0])
    assert poses["split"]["time"] == pre[-1]["time"]
    assert (pre[-1]["center"], after["center"]) == positions["27"]
    assert float(poses["split"]["time"]) + float(incoming[0]["dt"]) == float(incoming[0]["time"])
    assert all(after[k] == pre[-1][k] for k in ("shape", "spin", "right", "nose", "velocity", "com"))
    logs = {}
    for label, p in poses.items():
        if label == "split":
            continue
        q, t = p["seq"], p["time"]
        r = one(x for x in v["floor"] if x["seq"] == q and x["id"] == "27" and x["time"] == t)
        logs[label] = r
        assert r["journal"] == "12" and r["revision"] == "43" and r["high_energy"] == p["high"] == "true"
        assert r["points"] == r["separating"] == "1" and r["coast_same"] == "true"
        assert r["touching"] == r["continuous"] == "false" and magnitude(vec(r["impulse"])) == 0
        assert r["applied"] == r["before"] == p["center"]
        ground = one(x for x in steps(q, "ground") if x["time"] == t)
        assert all(ground[k] == p[k] for k in p if k != "stage")
        assert abs(floor(fixed(vec(p["center"]), float(t)), bed.bowls) - float(r["floor"])) < 1e-6
    # Use the last free pose only to name rigid material coordinates once.
    labels = {(i, j): wall(incoming[-1], 109+i, 6+j) for i, j in GRID}
    return bed, poses, labels, logs, split


def coordinates(s, p):
    q = sub(sub(p, s.com), s.offset)
    z = dot(q, s.z)
    return z, sub(q, mul(s.z, z))


def invert(pose, site, height):
    """Exact side and cap constraints. Ray coordinates relative to the bed."""
    s = solid(pose)
    assert s.r == s.s
    up = rotate(unit(site), -float(pose["time"]))
    z, q = coordinates(s, mul(up, R + height))
    radial, cap = magnitude(q) - s.r, abs(z) - s.h
    sdf = math.hypot(max(0., radial), max(0., cap)) + min(0., max(radial, cap))
    w = dot(up, s.z)
    e = sub(up, mul(s.z, w))
    a, b, c = dot(e, e), dot(q, e), dot(q, q) - s.r*s.r
    # These particular rays intersect the side obliquely and cross both cap planes.
    assert a > 0 and b*b > a*c and w != 0
    root = math.sqrt(b*b - a*c)
    lo, hi = sorted(((-s.h-z)/w, (s.h-z)/w))
    low, high = max(lo, (-b-root)/a), min(hi, (-b+root)/a)
    assert low < high and (sdf < 0) == (low < 0 < high)
    return dict(axial_m=z, radial_excess_m=radial, cap_excess_m=cap,
                sdf_m=sdf, bottom_m=low, top_m=high)


def fixed_sites(bed, poses, labels, spin_end):
    for anchor in ("before", "split", "first", "spin"):
        p = poses["split" if anchor == "spin" else anchor]
        center = fixed(spin_end if anchor == "spin" else point(p, labels[0, 0]), float(p["time"]))
        for i, j in (GRID if anchor != "spin" else [(0, 0)]):
            site = mul(unit(add(center, (.01*i, 0., .01*j))), R)
            full = direct(site, bed.bowls, bed.raw)
            selected = floor(site, bed.bowls)
            assert full == selected  # identical foot for the two independent height calls
            for name, pose in poses.items():
                yield dict(anchor=anchor, i=i, j=j, phase=name, x_m=site[0], z_m=site[2],
                           full_m=full, selected_m=selected, **invert(pose, site, selected))


def bed_normal(bed, p, t):
    # World-space clearance gradient. Check each offset on both saved surfaces.
    def gap(x):
        selected, full = bed.gaps(x, t)
        assert selected == full
        return selected
    offsets = ((.001, 0., 0.), (0., .001, 0.), (0., 0., .001))
    return unit(tuple(gap(add(p, d)) - gap(sub(p, d)) for d in offsets))


def motion(bed, poses, labels, logs):
    for name, pose in poses.items():
        s = solid(pose)
        t = float(pose["time"])
        v = sub(vec(pose["velocity"]), cross(report.OMEGA, s.com))
        w = sub(vec(pose["spin"]), report.OMEGA)
        axial = dot(w, s.z)
        opening = tangent = ""
        if name in logs:
            log = logs[name]
            tangent = float(log["gap"])
            opening = dot(vec(log["normal"]), add(v, cross(w, vec(log["arm"]))))
            assert opening > 0 and tangent < 0
        mark = point(pose, labels[0, 0])
        mark_normal = bed_normal(bed, mark, t)
        for (i, j), local in labels.items():
            p = point(pose, local)
            z, q = coordinates(s, p)
            assert abs(z - s.h*((6+j)/32-1)) < 1e-8 and abs(magnitude(q)-s.r) < 1e-8
            side = unit(q)
            selected, full = bed.gaps(p, t)
            assert selected == full
            normal = mark_normal if i == j == 0 else bed_normal(bed, p, t)
            velocity = add(v, cross(w, sub(p, s.com)))
            spin = cross(mul(s.z, axial), q)
            assert abs(dot(side, spin)) < 1e-10
            yield dict(phase=name, time_s=pose["time"], azimuth=109+i, ring=6+j,
                       full_m=full, selected_m=selected, tangent_m=tangent, opening_mps=opening,
                       axial_rad_s=axial, material_vn_mps=dot(normal, velocity),
                       axial_vn_mps=dot(normal, spin), advance_mps=dot(side, velocity),
                       normal_dot_side=dot(normal, side),
                       from_mark_plane_m=dot(mark_normal, sub(p, mark)))


def spin_control(bed, poses, label):
    # Fixed Earth frame, fixed center and axis. Only the painted mark turns.
    pose = poses["split"]
    s = solid(pose)
    p = point(pose, label)
    z, q = coordinates(s, p)
    dt = float(poses["first"]["dt"])
    theta = dt * dot(sub(vec(pose["spin"]), report.OMEGA), s.z)
    turned = add(mul(q, math.cos(theta)), mul(cross(s.z, q), math.sin(theta)))
    end = add(add(s.com, s.offset), add(mul(s.z, z), turned))
    selected, full = bed.gaps(end, float(pose["time"]))
    assert abs(magnitude(turned)-s.r) < 1e-8
    return end, dict(dt_s=dt, angle_rad=theta, full_m=full, selected_m=selected)


def tables():
    bed, poses, labels, logs, split = load()
    end, control = spin_control(bed, poses, labels[0, 0])
    return dict(split=split, material=list(motion(bed, poses, labels, logs)), spin=[control],
                sites=list(fixed_sites(bed, poses, labels, end)))


def write(folder):
    folder.mkdir()
    for name, rows in tables().items():
        with (folder / (name+".csv")).open("x", newline="") as f:
            writer = csv.DictWriter(f, fieldnames=list(rows[0]), lineterminator="\n")
            writer.writeheader()
            for row in rows:
                writer.writerow({k: round(v, 9) if isinstance(v, float) else v for k, v in row.items()})


if __name__ == "__main__":
    write(Path(sys.argv[1]))
