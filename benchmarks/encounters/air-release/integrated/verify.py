"""Read the final tables with the first cold engine and gear controls beside them."""
import csv
import hashlib
import struct
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
BASE = HERE.parent
GEAR = BASE.parent / "gear"
SPOOL = BASE.parents[1] / "spaceplane/load-ladder/spool"


def rows(file, **filters):
    with file.open(newline="") as source:
        return [r for r in csv.DictReader(source)
                if all(r[k] == v for k, v in filters.items())]


def by_name(records):
    cases = {r["case"]: r for r in records}
    assert len(cases) == len(records)
    return cases


def changed(a, b):
    assert a["case"] == b["case"] and a.get("key") == b.get("key")
    return any(a[k] != b[k] for k in b if k not in ("rev", "arm"))


gear = by_name(rows(GEAR / "ladder.csv", rev="c2b07ca5"))
cold = by_name(rows(BASE / "ladder.csv"))
final = by_name(rows(HERE / "ladder.csv", rev="ef21a49a"))
assert len(final) == 64 and gear.keys() == cold.keys() == final.keys()
for group, size, differences in (("cases", 51, 12), ("approaches", 10, 0), ("extra", 3, 1)):
    names = [n for n in final if final[n]["group"] == group]
    assert len(names) == size
    assert sum(changed(cold[n], final[n]) for n in names) == differences
    print(group, size, "changed since 281eab45", differences)

common = {}
for n, row in final.items():
    assert row["limit"] == gear[n]["limit"] == cold[n]["limit"]
    tick = min(int(row["ticks"]), int(gear[n]["ticks"]))
    if tick < int(row["limit"]):
        common[n] = str(tick)
assert len(common) == 37
assert common == {l.split()[0]: l.split()[2] for l in (HERE / "shared.txt").read_text().splitlines()}
for rev, arm in [("c2b07ca5", gear), ("ef21a49a", final)]:
    prefix = by_name(rows(HERE / "shared.csv", rev=rev))
    assert {n: r["ticks"] for n, r in prefix.items()} == common
    for n, r in prefix.items():
        if arm[n]["ticks"] == common[n]:
            assert not changed(arm[n], r)
print("Matched both arms at 37 shared ticks")

axes = rows(HERE / "axes.csv")
assert len(axes) == 40
for folder, count in [(GEAR, 40), (BASE, 22)]:
    prior = rows(folder / "axes.csv")
    assert len(prior) == len(axes)
    assert all(a["input_tick"] == b["input_tick"] for a, b in zip(prior, axes))
    assert sum(changed(a, b) for a, b in zip(prior, axes)) == count
    print("Forks changed since", folder.name, count)

for arm, count, delta in [("revised", 10, 2), ("clearance", 6, 0), ("neighbors", 4, 4)]:
    old = by_name(rows(SPOOL / "flights.csv", arm=arm))
    now = by_name(rows(HERE / "exercises.csv", arm=arm))
    assert len(now) == count and old.keys() == now.keys()
    assert sum(changed(old[n], now[n]) for n in now) == delta
    if arm != "neighbors":
        sweeps = rows(HERE / "sweeps.csv", arm=arm)
        assert len(sweeps) == 16 and sweeps == rows(SPOOL / "axes.csv", arm=arm)
    print(arm, count, "changed since 281eab45", delta)

fixed = by_name(rows(HERE / "exercises.csv", arm="rotations-flight"))
assert len(fixed) == 24 and fixed["cold-cycle"]["ticks"] == "711"
assert fixed["cold-clean"]["ticks"] == "1350" and float(fixed["cold-clean"]["end_agl_m"]) > 500
assert fixed["cold-neutral"]["lost"] == "0" and fixed["cold-mix"]["missing_pad_ids"] == "7"
assert fixed["stock-clean"]["ticks"] == "1109" and fixed["load-start"]["end_agl_m"] == "0.000"
before = by_name(rows(HERE / "before-after.csv", rev="281eab45"))
after = by_name(rows(HERE / "before-after.csv", rev="ef21a49a"))
assert len(before) == len(after) == 6
assert not changed(before["weighted-before"], after["weighted-before"])
assert changed(before["weighted-release"], after["weighted-release"])
assert before["weighted-fold"]["ticks"] == "1278" and after["weighted-fold"]["ticks"] == "1305"
for name in ("weighted-prefix", "wren-prefix", "heavy-prefix"):
    assert before[name]["ticks"] == after[name]["ticks"]
    assert before[name]["status"] == "Crashed" and after[name]["status"] == "Flying"
print("Checked fixed rotations, historical crashes and same-tick controls")

measurements = rows(HERE / "strain.csv")
assert len(measurements) == 10
for group, expected in (("original", 2), ("revised", 4), ("neighbors", 4)):
    series = by_name([r for r in measurements if r["group"] == group])
    flights = final if group == "original" else by_name(rows(HERE / "exercises.csv", arm=group))
    assert len(series) == expected
    for name, obs in series.items():
        case = flights[name]
        assert case["ticks"] == obs["tick"]
        positive = obs["positive_ticks"].split("+") if obs["positive_ticks"] else []
        assert len(positive) == int(obs["endpoints"]) == int(case["exposed_ticks"])
        assert all(0 < int(tick) <= int(obs["tick"]) for tick in positive)
        assert float(obs["cumulative_dose"]) >= float(obs["peak_strain"]) >= float(case["max_crew"]) - 5e-7
        assert float(obs["damage"]) == float(case["max_damage"]) == 0
        assert float(obs["impact_pct"]) == float(case["max_impact_pct"]) == 0
        assert obs["control"] == "true" and obs["blackout"] == "false"
    if group == "original":
        assert float(series["heavy-mild"]["peak_strain"]) == 0
        assert int(flights["heavy-mild"]["first_touch_tick"]) == 0
    if group == "revised":
        assert series["heavy-mild"]["positive_ticks"] == "426"
        assert float(flights["heavy-mild"]["touch_x_m"]) == 194.005
    if group == "neighbors":
        assert float(flights["delay63-mild"]["max_agl_m"]) < 0.1
        assert series["delay66-mild"]["positive_ticks"] == "432+433"
print("Matched 10 crew measurements to endpoint counts and damage")


# The four mission exercises and the Moon use the same commands as before.
# Dove changed commands after a new controller run on the final physics.
repo = HERE.parents[3]
catalogue = zlib.crc32((repo / "content/parts.toml").read_bytes())
assert catalogue == 0x1788ED30
recordings = {"avoid": 234, "closing": 91, "formation": 145, "impact": 68,
              "lune": 123469, "short-hop": 1539}
for name, count in recordings.items():
    folder = "spaceplane" if name == "short-hop" else "mission"
    raw = (repo / "benchmarks" / folder / (name + ".kmr")).read_bytes()
    assert raw[:4] == b"KMR\x12"
    assert struct.unpack_from("<IIII", raw, 16) == (60, 463, catalogue, count)
    assert zlib.crc32(raw[:-4]) == int.from_bytes(raw[-4:], "little")
    if name == "short-hop":
        assert hashlib.sha256(raw).hexdigest() == "2bed1a1e9660ffdc5f0abb094c867ee8905379627dc3e59b224e023d471943f8"
print("Matched the six model 463 headers, ticks, catalogue and checksums")
