"""Reduce the public per-tick and contact fields exported by trial.rs."""

import csv
import math
import sys
from pathlib import Path


def read(path):
    with path.open(newline="") as f:
        return list(csv.DictReader(f))


def save(path, rows):
    with path.open("x", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=rows[0], lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def reduce_flight(name, samples, events):
    ticks = [r for r in samples if r["case"] == name]
    assert all(int(row["tick"]) == i for i, row in enumerate(ticks))
    assert ticks[-1]["status"] == "Landed"
    assert float(ticks[-1]["horizontal_m_s"]) == 0
    assert min(float(t["kg"]) for t in ticks) > 14000
    lift = next(t for t in ticks if float(t["h_m"]) > 0.10)
    assert -240 < float(lift["x_m"]) < 240 and abs(float(lift["z_m"]) - 65) < 12
    assert min(float(t["h_m"]) for t in ticks[650:1345]) > 5
    assert max(abs(float(t["bank_deg"])) for t in ticks[794:1200]) > 15
    assert float(ticks[1178]["track_deg"]) < -5
    assert all(float(t["gear"]) == 0 for t in ticks[794:1201])

    contact = [e for e in events if e["case"] == name and int(e["tick"]) > int(lift["tick"])]
    wheel = contact[0]
    assert wheel["kind"] == "impact" and wheel["code"] == "807" and wheel["paved"] == "false"
    assert not any(e["paved"] == "true" for e in contact)
    first = int(wheel["tick"])
    assert min(float(t["h_m"]) for t in ticks[1750:first]) > 0
    body = next((e for e in contact if e["code"] != "807"), None)
    closing = float(wheel["closing_m_s"])
    damage = next((t for t in ticks if float(t["joint_damage"]) or int(t["impact_pct"])), None)
    if name == "gentle":
        assert closing < 1 and not damage and not body
    elif name == "hard":
        assert closing > 8 and not body and int(damage["tick"]) == first
        assert float(ticks[-1]["joint_damage"]) > 0.1
    else:
        assert closing < 1 and body["code"] == "767" and body["kind"] == "impact"
        assert int(body["tick"]) == first + 1 == int(damage["tick"])

    # Integrate the CG trace in Earth-fixed runway coordinates, including bounces.
    distance = sum(math.hypot(float(b["x_m"]) - float(a["x_m"]),
                              float(b["z_m"]) - float(a["z_m"]))
                   for a, b in zip(ticks[first:], ticks[first + 1:]))
    summary = dict(case=name, wheel_tick=first, airframe_tick=body["tick"] if body else "",
                   damage_tick=damage["tick"] if damage else "", stop_tick=ticks[-1]["tick"],
                   rollout_xz_m=f"{distance:.2f}", stop_beyond_strip_m=f"{float(ticks[-1]['x_m'])-240:.2f}",
                   strain_ticks=sum(float(t["crew_strain"]) > 0 for t in ticks))
    selected = {first - 1, first, first + 1, first + 2, len(ticks) - 1}
    if name == "gentle":
        selected.update([0, int(lift["tick"]), 650, 794, 920, 1178, 1200, 1344, 1412, 1750, 2460, 2470])
    for key in ("g", "utilization", "joint_damage", "impact_pct", "crew_strain",
                "nose_kN", "right_kN", "left_kN"):
        peak = max(ticks, key=lambda t: float(t[key]))
        summary["max_" + key] = peak[key]
        if key in ("g", "utilization", "crew_strain"):
            selected.add(int(peak["tick"]))
    return summary, [ticks[i] for i in sorted(selected)], [wheel] + ([body] if body else [])


if __name__ == "__main__":
    root = Path(sys.argv[1])
    samples, events = read(root / "ticks.csv"), read(root / "contacts.csv")
    summaries, states, touches = [], [], []
    for case in ("gentle", "hard", "early"):
        result, kept, hits = reduce_flight(case, samples, events)
        summaries.append(result)
        states.extend(kept)
        touches.extend(hits)
    save(root / "results.csv", summaries)
    save(root / "states.csv", states)
    save(root / "touches.csv", touches)
