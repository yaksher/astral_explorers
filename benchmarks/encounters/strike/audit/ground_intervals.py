"""Between-epoch tests on every observed body advance, with explicit reach assumptions."""
from collections import Counter
from itertools import groupby
from math import asin, dist, hypot, pi, sin
from pathlib import Path
import subprocess
import sys

from controls import records
from audit import emit, require
from capture import vector
from review import series, identity
from spans import segment
from support import impacts


def radius(s):
    # The closest radial fraction on a cap is at most .1875 away.
    # The nearest axial station on the side is at most .0625 away.
    # Rims count for either. Every non-central ring has at least 33 samples.
    r = max(s.base, s.top)
    dr = max(.1875 * r, .0625 * hypot(s.length, s.top - s.base))
    return hypot(dr, 2 * r * sin(pi/66))


def lower(s, site, origin, planet_radius, slope, motion):
    d = radius(s) + motion + 1e-7
    r_min = dist(s.center, tuple(-x for x in origin)) - s.bound
    require(r_min > d, "outside radial envelope")
    return float(site["grid_m"]) - d - slope * planet_radius * asin(d/r_min) - 1e-7


def sweep(reader, folder, grid, label):
    frame, = records(folder / "frame.csv")
    origin = vector(frame, "origin_")
    omega = float(subprocess.check_output([reader, folder, "omega"], timeout=5))
    planet_radius = float(frame["body_radius_m"])
    slope = 50. if frame["body"] == "Moon" else 10.
    edits = {p.stem: len(list(impacts(p))) for p in (folder / "beds").glob("*.bin")}
    counts = Counter(spans=0, unknown=0, views=0, clear=0, below_300mm=0, open=0,
                     entered=0, submerged_both=0, exited=0)
    previous = {}
    changes = []
    for _, rows in groupby(series(folder, grid), lambda row: row[0]["step"]):
        batch = list(rows)
        keys = identity(batch)
        if batch[0][0]["scope"] == "world":
            previous = {k: v for k, v in previous.items() if k in keys}
        for q, g, sites in batch:
            key = q["owner"], q["index"]
            old = previous.get(key)
            previous[key] = q, g, sites
            if old is None or old[0]["end_s"] == q["end_s"]:
                continue
            counts["spans"] += 1
            p, f, before = old
            try:
                times, shapes, speed = segment((p, f), (q, g), origin, omega)
                require(all(f[k] == g[k] for k in ("full", "substrate")), "bed change")
            except ValueError:
                counts["unknown"] += 1
                continue
            # Charge half of this interval from either endpoint. Each half
            # uses only its own endpoint material and the same frozen bed.
            reach = speed * (times[1] - times[0]) / 2 + 2e-6
            for bed in sorted({g["full"], g["substrate"]}):
                counts["views"] += 1
                witness = before[bed], sites[bed]
                value = min(lower(s, r, origin, planet_radius, slope + edits[bed], reach)
                            for s, r in zip(shapes, witness, strict=True))
                counts["clear" if value > 0 else "below_300mm" if value > -.3 else "open"] += 1
                a, b = (float(r["grid_m"]) for r in witness)
                if min(a,b) < 0:
                    status = "entered" if a >= 0 else "exited" if b >= 0 else "submerged_both"
                    counts[status] += 1
                    if status != "submerged_both":
                        changes.append(dict(case=label, owner=q["owner"], part=q["part"],
                            index=q["index"], bed=bed, status=status, left=p["step"], right=q["step"],
                            lo_s=times[0], hi_s=times[1], left_grid_m=a, right_grid_m=b,
                            left_patch_m=p["gap_m"], right_patch_m=q["gap_m"]))
    return dict(case=label, **counts), changes


if __name__ == "__main__":
    reader, raw, out = map(Path, sys.argv[1:4])
    extras = sys.argv[4:] == ["--extras"]
    totals, changes = [], []
    for path in sorted(raw.glob("*/ground-*" if extras else "ground-*")):
        case = path.parent.name if extras else path.name
        result, signs = sweep(reader, path, out / (case + ".csv"), case)
        totals.append(result)
        changes.extend(signs)
    emit(out / "reports/sweep.csv", totals)
    if changes:
        emit(out / "reports/signs.csv", changes)
