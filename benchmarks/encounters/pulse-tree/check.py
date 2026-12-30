"""Reduce the untimed Saturn V runs. No state is edited."""
import csv
import hashlib
import math
import sys
from collections import defaultdict
from pathlib import Path
from statistics import median


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def reduce_case(root, arm, case, fixed):
    folder = root / "observed" / f"{arm}-{case}"
    stem = "fixed" if fixed else "run"
    trace = folder / ("fixed.csv" if fixed else "state.csv")
    data = defaultdict(list)
    for line in (folder / f"{stem}.log").read_text().splitlines():
        tag, *record = line.split()
        data[tag].append(record)
    ticks = data["TICK"]
    groups = data["GROUP"]
    edits = data["EDIT"]
    fuel = data["FUEL"]
    patches = data["PATCH"]
    assert len(ticks) == len(fuel) == len(trace.read_text().splitlines()) - 1
    assert all(int(t[0]) == i and float(t[2]) > float(t[1]) for i, t in enumerate(ticks))
    end = ticks[-1]
    if fixed:
        assert abs(float(end[2]) - float(ticks[0][1]) - 3) < 1e-9
    else:
        assert len(ticks) == int(case.rsplit("-", 1)[1])
        if arm != "cold":
            assert digest(root / f"{arm}-4-{case}.csv") == digest(trace)
        if arm == "trial":
            assert digest(root / f"trial-1-{case}.csv") == digest(trace)
    assert len(patches) == len(data["BEFORE"])
    for p, before in zip(patches, data["BEFORE"]):
        assert before[0] == p[0] and int(p[5]) in (1, 2, 3)
        loss, a, b, share = map(float, p[9:13])
        assert all(math.isfinite(v) and v >= 0 for v in (loss, a, b, share))
        retry = arm == "trial" or (arm == "cold" and before[-1] == "true")
        assert share == (a / (a+b) if retry else 0.5)
        assert 0 <= loss*share <= loss
    first = patches[0]
    for side in ("side-0.bin", "side-1.bin"):
        assert digest(folder / side) == digest(root / "observed" / f"stock-{case}" / side)
    if case.startswith("parked"):
        assert first[1:9] == ["0", "1", "21", "21", "3", "1", "6", "6"]
        assert first[13:15] == ["Part(99)"] * 2
        assert data["BEFORE"][0][-1] == "true"
        assert len(data["ROW"]) == 1 and float(data["ROW"][0][4]) == 0
    troughs = [e for e in edits if e[2] == "trough" and int(e[3])]
    changes = [float(b[5]) - float(a[5]) for a, b in zip(ticks, ticks[1:])]
    gaps = [abs(float(g[7]) - float(g[8])) for g in groups]
    assert all(float(t[5]) > 0 and float(t[6]) >= 0 and float(t[7]) >= 0 for t in ticks)
    assert all(t[3] == "false" for t in ticks) and max(changes) <= 0
    assert all(float(g[7]) >= 0 and float(g[4]) <= 2 for g in groups)
    assert all(float(f[5]) >= 0 for f in fuel) and max(gaps) < 2e-6
    return dict(arm=arm, case=case, clock=stem, ticks=len(ticks), end_s=end[2],
                short_steps=sum(float(t[2])-float(t[1]) < 1/60-1e-9 for t in ticks),
                min_step_s=min(float(t[2])-float(t[1]) for t in ticks),
                limited=sum(t[3] == "true" for t in ticks),
                control_lost_tick=next(t[0] for t in ticks if t[4] == "false"),
                status=end[17], controlled=end[4], mass_kg=end[5],
                speed_m_s=end[13], debris=end[8], lost=end[9], hits=end[10],
                revisions=end[11], craters=sum(int(e[3]) for e in edits if e[2] == "crater"),
                troughs=sum(int(e[3]) for e in troughs),
                sites=len({tuple(e[7:]) for e in troughs}), epochs=len({e[0] for e in troughs}),
                length_m=sum(float(e[6]) for e in troughs),
                median_m=median(float(e[6]) for e in troughs),
                trials=sum(int(t[14]) for t in ticks), casts=sum(int(t[15]) for t in ticks),
                max_trials=max(int(t[14]) for t in ticks), patches=len(patches),
                cold=sum(b[-1] == "true" for b in data["BEFORE"]),
                first_s=first[0], first_loss_j=first[9], share=first[12],
                transfer_j=float(first[9]) * (0.5 - float(first[12])),
                start_loss_j=sum(float(t[6]) for t in ticks),
                peak_witness_m=max(float(g[2]) for g in groups),
                max_rebound_target_m_s=max(float(g[4]) for g in groups),
                max_out_m_s=max(float(g[6]) for g in groups),
                max_discrepancy_j=max(gaps), signed_group_j=sum(float(g[7]) for g in groups),
                min_signed_group_j=min(float(g[7]) for g in groups),
                min_release_sink_j=min(float(r[5]) for r in fuel),
                trace_sha256=digest(trace))


def main(root):
    rows = [reduce_case(root, arm, case, fixed)
            for case in ("parked-500-181", "parked-250-181", "fly-120-1200")
            for fixed in ((False, True) if case.startswith("parked") else (False,))
            for arm in ("stock", "trial", "cold")]
    writer = csv.DictWriter(sys.stdout, rows[0].keys(), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)


if __name__ == "__main__":
    main(Path(sys.argv[1]))
