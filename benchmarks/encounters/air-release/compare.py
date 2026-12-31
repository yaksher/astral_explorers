"""Verify the recorded original flight matrix against the published gear run."""
import csv
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
GEAR = HERE.parent / "gear"
OLD, NEW = "c2b07ca5", "281eab45"


def rows(path):
    with path.open(newline="") as source:
        return list(csv.DictReader(source))


def arm(path, rev):
    matches = [row for row in rows(path) if row["rev"] == rev]
    cases = {row["case"]: row for row in matches}
    assert len(cases) == len(matches), path
    return cases


gear = arm(GEAR / "ladder.csv", OLD)
air = arm(HERE / "ladder.csv", NEW)
assert gear.keys() == air.keys()
assert Counter(r["group"] for r in air.values()) == {"cases": 51, "approaches": 10, "extra": 3}
short = {}
for case, row in air.items():
    previous = gear[case]
    assert (row["limit"], row["group"]) == (previous["limit"], previous["group"])
    tick = min(int(r["ticks"]) for r in (row, previous))
    if tick < int(row["limit"]):
        short[case] = str(tick)
    if case == "saturn":
        assert all(row[k] == previous[k] for k in row if k != "rev")
assert len(short) == 37
assert short == {r.split()[0]: r.split()[2] for r in (HERE / "shared.txt").read_text().splitlines()}
for rev, full in [(OLD, gear), (NEW, air)]:
    common = arm(HERE / "shared.csv", rev)
    assert short == {case: row["ticks"] for case, row in common.items()}
    for case, row in common.items():
        if row["ticks"] == full[case]["ticks"]:
            assert all(full[case][k] == v for k, v in row.items()), (case, rev)

before, after = (rows(folder / "axes.csv") for folder in (GEAR, HERE))
assert len(before) == len(after) == 40
assert len({(r["case"], r["key"]) for r in after}) == 40
for a, b in zip(before, after):
    assert all(a[k] == b[k] for k in ("case", "key", "input_tick"))
    assert a != b
    assert (float(b["max_damage"]) > 0) == (b["case"] == "heavy-turn")
for case in ("wren-mild", "dove-mild", "spear-mild", "heavy-mild"):
    r = air[case]
    assert r["first_touch_tick"] == "0" and r["status"] == "Landed"
    assert float(r["max_damage"]) == int(r["lost"]) == int(r["max_impact_pct"]) == 0
for case in [c for c in air if c.startswith(("fast-", "pull-"))] + ["spear-clean"]:
    assert (air[case]["status"], air[case]["ticks"]) == ("Crashed", "1109")
for folder, arm_rows in [(GEAR, gear), (HERE, air)]:
    record = next(r for r in rows(folder / "strain.csv")
                  if r["case"] == "heavy-mild" and r["tick"] == "1800")
    r = arm_rows["heavy-mild"]
    print(folder.name, "heavy-mild positive endpoints", r["exposed_ticks"],
          "internal peak", record["peak_strain"], "dose", record["cumulative_dose"],
          "damage", r["max_damage"], "impact %", r["max_impact_pct"])
print("Matched 51 cases, 40 forks, 10 approaches and 3 controls. Checked 37 common prefixes.")
