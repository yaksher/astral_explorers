"""Check the two 463 runs against the independent load ladder and summarize Kite."""

import csv
import math
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
OLD = HERE.parent / "heavy-flight"
PREFIX = {0, 1, 60, 460, 490, 509, 540, 570, 571, 627, 628, 650, 794, 880, 918, 1174,
          1200, 1300, 1344, 1346, 1347, 1356, 1357, 1368, 1412, 1501, 1502}


def read(path):
    with path.open(newline="") as f:
        return list(csv.DictReader(f))


def write(path, rows):
    with path.open("x", newline="") as f:
        out = csv.DictWriter(f, fieldnames=rows[0], lineterminator="\n")
        out.writeheader()
        out.writerows(rows)


def first(rows, test):
    return next((int(r["tick"]) for r in rows if test(r)), None)


def compare_ladder(path, ladder, rows, plan, tape):
    name = rows[0]["case"]
    assert (ladder / "cases.txt").read_bytes() == plan.read_bytes()
    assert (path / tape).read_bytes() == (ladder / f"{name}.kmr").read_bytes()
    [result] = [r for r in read(ladder / "results.csv") if r["case"] == name]
    cutoff = int(result["ticks"])
    assert rows[cutoff]["status"] == result["status"]
    assert rows[cutoff]["lost"] == result["lost"]
    assert abs(float(result["wet_kg"]) - 14526.90) < 0.01
    stop = first(rows[:cutoff + 1], lambda r: r["status"] == "Landed")
    assert (stop or 0) == int(result["stop_tick"])
    return cutoff


def summarize(rows, marks, baseline):
    assert all(int(r["tick"]) == i for i, r in enumerate(rows))
    lift = first(rows, lambda r: float(r["h_m"]) > 0.1)
    stowed = first(rows, lambda r: float(r["gear"]) == 0)
    deployed = first(rows[stowed:], lambda r: float(r["gear"]) == 1) if stowed else None
    stop = first(rows, lambda r: r["status"] == "Landed")
    damage = first(rows, lambda r: any(float(r[k]) > 0 for k in ("impact_pct", "joint_damage", "heat")))
    loss = first(rows, lambda r: int(r["lost"]) > 0)
    impact = [e for e in marks if e["kind"] == "impact"]
    wheel = first(impact, lambda e: e["code"] == "807" and int(e["tick"]) > lift)
    body = first(impact, lambda e: e["code"] != "807")
    engine = first(impact, lambda e: e["code"] == "767")
    distance = ""
    if wheel and stop and wheel <= stop:
        distance = sum(math.hypot(float(b["x_m"]) - float(a["x_m"]),
                                  float(b["z_m"]) - float(a["z_m"]))
                       for a, b in zip(rows[wheel:stop], rows[wheel + 1:stop + 1]))
        distance = f"{distance:.2f}"
    summary = dict(case=rows[0]["case"], lift=lift, stowed=stowed, deployed=deployed,
                   wheel_461=baseline.get("wheel_tick"), wheel=wheel, airframe=body,
                   engine=engine, damage=damage, loss=loss, lost=rows[-1]["lost"],
                   stop_461=baseline.get("stop_tick"), stop=stop, rollout_xz_m=distance,
                   pilot_end=rows[-1]["pilot"], blackout=first(rows, lambda r: r["blackout"] == "true"),
                   jam=first(rows, lambda r: r["jam"] == "true"), last=len(rows)-1,
                   status=rows[-1]["status"])
    for key in ("h_m", "g", "utilization", "joint_damage", "impact_pct", "crew_strain"):
        summary["max_" + key] = max(rows, key=lambda r: float(r[key]))[key]
    return summary


def values(row):
    return {k: v for k, v in row.items() if k != "case"}


def reduce(root, out, history):
    old = {r["case"]: r for r in read(OLD / "results.csv")}
    measured, revised = root / "measured", root / "revised"
    originals, contacts = read(measured / "ticks.csv"), read(measured / "contacts.csv")
    reference = [r for r in originals if r["case"] == "gentle"]
    results, hits = [], []
    for name, baseline in old.items():
        rows = [r for r in originals if r["case"] == name]
        marks = [e for e in contacts if e["case"] == name]
        cutoff = compare_ladder(measured, root / "original", rows, OLD / "cases.txt", f"{name}-ladder.kmr")
        assert cutoff == len(rows) - 1
        assert (measured / f"{name}.kmr").read_bytes() == (measured / "gentle-ladder.kmr").read_bytes()
        assert list(map(values, reference)) == list(map(values, rows))
        assert all(r["pilot"] == "Some(1)" for r in rows[:-1]) and rows[-1]["pilot"] == "None"
        assert [(e["kind"], e["code"]) for e in marks] == [
            ("impact", "768"), ("slide", "768"), ("failure", "768"), ("fracture", "0")]
        result = summarize(rows, marks, baseline)
        assert result["status"] == "Crashed" and result["loss"] == result["damage"] == cutoff
        assert result["lost"] == "15" and result["blackout"] is None
        results.append(result)
        hits.extend(marks)

    rows, marks = read(revised / "ticks.csv"), read(revised / "contacts.csv")
    [early] = [line for line in (OLD / "cases.txt").read_text().splitlines() if line.startswith("early ")]
    plan = early.replace("early ", "revised ").replace("1368:-", "1346:-").replace("2160:22%", "2130:22%")
    assert (HERE / "revised.txt").read_text().splitlines()[-1] == plan
    cutoff = compare_ladder(revised, root / "revised-ladder", rows, HERE / "revised.txt", "revised-ladder.kmr")
    end = compare_ladder(revised, root / "full-ladder", rows, root / "full.txt", "revised.kmr")
    assert cutoff < end == len(rows) - 1
    assert (root / "full.txt").read_text().splitlines()[-1] == plan.replace(f"kite {cutoff} ", f"kite {end} ")
    assert next(i for i, (a, b) in enumerate(zip(reference, rows)) if values(a) != values(b)) == 1347
    assert all(r["pilot"] == "Some(1)" for r in rows)
    result = summarize(rows, marks, {})
    assert result["stop"] == end and result["wheel"]
    assert all(result[k] is None for k in ("damage", "loss", "jam", "blackout", "airframe"))
    results.append(result)
    # The wheel code is shared. Retain the first impact on each leg using the
    # event offset projected onto the aircraft axes at the end of the tick.
    legs = set()
    for e in marks:
        assert e["code"] == "807" and e["kind"] in ("impact", "slide")
        leg = "nose" if float(e["forward_m"]) > 4 else "right" if float(e["right_m"]) > 0 else "left"
        if e["kind"] == "impact" and leg not in legs:
            legs.add(leg)
            hits.append(e)
    assert len(legs) == 3

    # The same 461 commands were used through tick 1502 in all three runs.
    historical = [r for r in read(history) if r["case"] == "gentle" and int(r["tick"]) <= 1502]
    previous = [r for r in historical if int(r["tick"]) in PREFIX]
    assert [int(r["tick"]) for r in previous] == sorted(PREFIX)
    assert first(historical, lambda r: reference[int(r["tick"])]["horizontal_m_s"] != r["horizontal_m_s"]) == 1
    assert first(historical, lambda r: float(reference[int(r["tick"])]["air_m_s"]) > float(r["air_m_s"])) == 628
    assert first(reference[1300:], lambda r: float(r["pitch_deg"]) < 0) == 1357
    selected = [reference[i] for i in sorted(PREFIX)]
    keep = {1346, 1347, 1357, 1368, 1412, 1501, 1502, 1750, 2070, 2130, 2131, 2160, 2360, 2361,
            2460, 2474, result["wheel"] - 1, cutoff, end}
    keep.update(int(e["tick"]) for e in hits if e["case"] == "revised")
    selected.extend(rows[i] for i in sorted(keep))
    out.mkdir()
    write(out / "prefix461.csv", previous)
    write(out / "selected463.csv", selected)
    write(out / "comparison.csv", results)
    write(out / "touches.csv", hits)


if __name__ == "__main__":
    reduce(Path(sys.argv[1]), Path(sys.argv[2]),
           Path(sys.argv[3]) if len(sys.argv) > 3 else HERE / "prefix461.csv")
