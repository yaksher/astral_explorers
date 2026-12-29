"""Check natural and diagnostic captures separately and export compact SI records."""
import argparse
from collections import defaultdict
import csv
from itertools import groupby
from pathlib import Path
from run import CASES, parity


def rows(path):
    with path.open(newline="") as f:
        yield from csv.DictReader(f)


def write(path, data):
    with path.open("w", newline="") as f:
        writer = csv.DictWriter(f, data[0].keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerows(data)


def check(directory, reports):
    case = directory.name
    tick = list(rows(directory / "ticks.csv"))
    reports["frames"].extend(rows(directory / "frame.csv"))
    reports["ticks"].extend(tick)
    assert all(float(r["end_s"]) > float(r["start_s"]) and r["limited"] == "false"
               and float(r["mass_kg"]) == 1050 for r in tick)
    events = list(rows(directory / "events.csv"))
    hits = [e for e in events if e["stage"] == "arrival"]
    onset = hits[0] if hits else None
    assert (onset is None) == (case == "ground-clear")
    steps = {e["step"]: e for e in events}
    pairs = defaultdict(list)
    for pair in rows(directory / "pairs.csv"):
        pairs[pair["step"]].append(pair)
    peaks = {}
    worlds, series, diagnostics = [], [], []
    first_loose = None
    clear = {}
    previous = {}
    for step, it in groupby(rows(directory / "path.csv"), key=lambda r: r["step"]):
        solids = list(it)
        header, event = solids[0], steps[step]
        stage = header["stage"]
        time = float(header["end_s"])
        assert time + 1e-14 >= float(header["start_s"])
        assert time == float(event["time_s"])
        closest = min(solids, key=lambda r: float(r["gap_m"]))
        patch = float(closest["gap_m"])
        bed = min(float(r["terrain_gap_m"]) for r in solids)
        if header["scope"] == "free":
            clear[stage] = patch
            continue
        world = header["scope"] == "world"
        external = pairs.get(step, [])
        pair = max((float(r["depth_m"]) for r in external), default=None)
        if world:
            mass = {(s["owner"], s["part"]): float(s["mass"]) for s in solids}
            assert sum(mass.values()) == 1050, (case, step, mass)
            assert {s["source_id"] for s in solids} == {"1", "2"}
            if first_loose is not None:
                assert {s["owner"] for s in solids} == {"0", "1"}
            assert sum(s["owner"] != q["owner"] for s in solids for q in solids) == 2 * len(external)
            if stage == "target":
                diagnostics.append((float(event["requested_s"]), time, patch, bed, pair))
                continue
            worlds.append((time, patch, bed, pair))
            if external and (first_loose is None or stage in ("pair-in", "pair-out")):
                if first_loose is None:
                    first_loose = time
                for (owner, part), weight in sorted(mass.items()):
                    owned = [r for r in solids if r["owner"] == owner and r["part"] == part]
                    reports["transfers"].append(dict(case=case, step=step, time_s=time,
                        stage=stage, owner=owner, part=part, mass=weight,
                        patch_gap_m=min(float(r["gap_m"]) for r in owned),
                        all_pairs_peak_m=pair))
            # Full before and after records of the crater affecting another owner.
            if case == "ground-oblique" and stage == "edit" and header["revision"] == "2":
                assert all(r["end_s"] == header["end_s"] for r in previous)
                assert len(previous) == len(solids)
                for a, b in zip(previous, solids):
                    for key in ("owner", "part", "index", "x", "y", "z", "ax", "ay", "az",
                                "length", "radius", "top"):
                        assert a[key] == b[key], (key, a[key], b[key])
                reports["crater"].extend(previous + solids)
            previous = solids
        series.append((time, patch, bed))
        if stage == "arrival":
            reports["contacts"].append({**event, "part": closest["part"],
                "patch_gap_m": patch, "terrain_gap_m": bed})
        for key in ("gap_m", "terrain_gap_m", "natural_gap_m"):
            row = min(solids, key=lambda r: float(r[key]))
            if key not in peaks or float(row[key]) < float(peaks[key][key]):
                peaks[key] = row
    for key, row in peaks.items():
        reports["peaks"].append({"measure": key, **row})
    assert all(a[0] <= b[0] for a, b in zip(series, series[1:]))

    def depth(key):
        return max(0., -float(peaks[key][key]))

    pair = max((p for _, _, _, p in worlds if p is not None), default=None)
    slow = case in {"ground-slow", "ground-landing"}
    patch = depth("gap_m")
    terrain = depth("terrain_gap_m")
    assert len([r for r in events if r["stage"] == "tick" and r["owner"] == "0"]) == len(tick)
    assert patch <= (0.00018 if slow else 0.30)
    assert pair is None or pair <= 0.30
    assert terrain <= 0.30
    if case in {"ground-normal", "ground-ridge", "ground-oblique", "ground-earth"}:
        assert first_loose is not None
    if not onset:
        assert not diagnostics and min(r[1] for r in series) > 0
    else:
        assert clear["free-lo"] > 0 >= clear["free-hi"]
        toi = float(onset["hi_s"])
        error = abs(toi - float(onset["time_s"]))
        assert error <= 1e-6 and error * float(onset["speed_mps"]) <= 0.001
        assert len(diagnostics) == 4
        if case == "ground-earth":
            assert first_loose < toi and onset["owner"] == "1"
        if case == "ground-earth-intact":
            assert first_loose is None
        if not slow:
            assert 7900 < float(onset["speed_mps"]) < 8010
        for n, (want, actual, gap, bed, ext) in enumerate(diagnostics, 1):
            assert abs(want - toi - n / 120) < 1e-14
            left = next(t for t in reversed(worlds) if t[0] <= want)
            right = next(t for t in worlds if t[0] >= want)
            samples = [r for r in series if left[0] <= r[0] <= right[0]]
            pair_peak = max((p for t, _, _, p in worlds if left[0] <= t <= right[0]
                             and p is not None), default=None)
            patch_min = min(r[1] for r in samples)
            bed_min = min(r[2] for r in samples)
            reached = abs(actual - want) <= 1e-12
            reports["recovery"].append(dict(case=case, offset_120=n, requested_s=want,
                natural_left_s=left[0], natural_right_s=right[0], sampled_steps=len(samples),
                left_patch_m=left[1], right_patch_m=right[1], min_patch_m=patch_min,
                min_terrain_m=bed_min, peak_external_m=pair_peak, diagnostic_s=actual,
                reached=int(reached), diagnostic_patch_m=gap, diagnostic_terrain_m=bed,
                diagnostic_external_m=ext))
            assert reached, (case, want, actual)
            if n == 4:
                assert min(patch_min, gap) >= -0.00018
                if not slow:
                    assert min(bed_min, bed) >= -0.00018
                assert all(x is None or x <= 0.00005 for x in (ext, pair_peak))
    onset = onset or {}
    reports["summary"].append(dict(case=case, ticks=len(tick), end_s=tick[-1]["end_s"],
        state=tick[-1]["status"], released_s=first_loose, ground_contacts=len(hits),
        first_owner=onset.get("owner"), toi_s=onset.get("hi_s"), response_s=onset.get("time_s"),
        speed_mps=onset.get("speed_mps"), closing_mps=onset.get("closing_mps"),
        density=onset.get("density"), revisions=tick[-1]["revision"],
        patch_depth_m=patch, terrain_depth_m=terrain, external_depth_m=pair,
        pristine_depth_m=depth("natural_gap_m"), world_steps=len(worlds),
        internal_steps=sum(e["stage"] in ("motion", "arrival") for e in events),
        **{key: sum(int(r[key]) for r in tick)
           for key in ("batches", "trials", "casts", "refinements", "candidates")}))
    print(f"{case}: patch {patch:.6f} m, sampled terrain {terrain:.6f} m, external {pair}")


if __name__ == "__main__":
    args = argparse.ArgumentParser()
    args.add_argument("out", type=Path, help="full eight-case run.py output")
    root = args.parse_args().out
    parity(root / "plain", root / "observed", CASES)
    reports = defaultdict(list)
    for name in CASES:
        check(root / "observed" / ("ground-" + name), reports)
    assert len(reports["crater"]) == 6
    dest = root / "reports"
    dest.mkdir(exist_ok=True)
    for file, data in reports.items():
        write(dest / (file + ".csv"), data)
