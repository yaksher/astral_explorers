"""Reconcile the pinned ladder rows with public KMR playback, without editing either."""
import argparse
import csv
import hashlib
import io
import subprocess
from pathlib import Path

from terrain import climb

HERE = Path(__file__).resolve().parent
LADDER = HERE.parent / "cases.txt"
GEAR = HERE.parents[2] / "encounters/gear/ladder.csv"
FLAGS = ("wren-mild dove-mild spear-mild heavy-mild spear-turn heavy-turn "
         "fast-neutral fast-fine fast-roll fast-pull").split()
BOUNDARIES = {
    ("original", "wren-mild"): [810, 877, 912],
    ("original", "dove-mild"): [365, 375],
    ("original", "spear-mild"): [187, 217, 224, 241],
    ("original", "heavy-mild"): [275, 321, 330, 348, 354],
    ("original", "spear-turn"): [252, 336, 534, 600, 720, 780, 970, 1119, 1120, 1121, 1122],
    ("original", "heavy-turn"): [365, 450, 472, 552, 664, 678, 679, 683, 709, 750, 755],
    ("original", "fast-neutral"): [1031, 1108, 1109],
    ("clearance", "spear-turn"): [250, 315, 399, 543, 600, 720, 780, 1614],
    ("clearance", "heavy-turn"): [338, 428, 513, 657, 750, 780, 840, 1744],
    ("clearance", "fast-pull"): [1200, 1207, 1218, 1219],
}


def rows(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def commands(path):
    lines = [s.split() for s in path.read_text().splitlines() if s and not s.startswith("#")]
    result = {name: words for name, *words in lines}
    assert len(result) == len(lines)
    return result


def check_commands():
    original = commands(LADDER)
    for arm in ("revised", "clearance", "neighbors", "prefixes", "slopes"):
        for name, (design, limit, *edges) in commands(HERE / f"{arm}.txt").items():
            if arm in ("prefixes", "slopes"):
                case, tick = name.rsplit("-", 1)
                aircraft, _, *controls = original[case]
                assert design == aircraft and tick == limit
                assert edges == [e for e in controls if int(e.split(":")[0]) < int(tick)
                                 and not e.endswith(":sweep")]
                continue
            case = "heavy-mild" if arm == "neighbors" else name
            aircraft, end, *controls = original[case]
            assert (design, limit) == (aircraft, end)
            delay = {"wren-mild": 12, "dove-mild": 93, "heavy-mild": 64}.get(case, 63)
            if arm == "neighbors":
                delay = int(name[5:7])
                assert name == f"delay{delay}-mild"
            expected = []
            for edge in controls:
                tick, key = edge.split(":")
                shift = (case.endswith("-mild") and int(tick) > 0
                         or int(tick) in (187, 252, 275, 365)
                         or arm == "clearance" and int(tick) in (336, 450))
                expected.append(f"{int(tick) + (delay if shift else 0)}:{key}")
            assert edges == expected, name


def observe(flight, trace):
    # Initial clearance includes the 2 mm spawn gap. The ladder starts at tick 1.
    end = int(flight["ticks"])
    assert [int(r["tick"]) for r in trace] == list(range(end + 1))
    data = trace[1:]
    assert data[-1]["status"] == flight["status"]
    assert data[-1]["parts_lost"] == flight["lost"]
    assert abs(float(trace[0]["mass_kg"]) - float(flight["wet_kg"])) < 0.0051

    def peak(k):
        return max(data, key=lambda r: float(r[k]))

    for key, column, decimals in [
        ("agl_m", "max_agl_m", 3), ("load_g", "max_g", 4), ("damage", "max_damage", 9),
        ("utilization", "max_yield", 6), ("crew_strain", "max_crew", 6),
        ("impact_damage", "max_impact_pct", 0)
    ]:
        assert abs(float(peak(key)[key]) - float(flight[column])) <= 0.51 * 10**-decimals, column
    assert peak("utilization")["tick"] == flight["max_yield_tick"]

    def ticks(condition):
        return [int(r["tick"]) for r in data if condition(r)]

    def join(values):
        return "+".join(map(str, values))

    crews = ticks(lambda r: float(r["crew_strain"]) > 0)
    assert len(crews) == int(flight["exposed_ticks"])
    stalls = ticks(lambda r: r["panels_stalled"] == "true")
    clear = ticks(lambda r: float(r["agl_m"]) > 0.1)
    airborne = sorted(set(stalls).intersection(clear))
    hits = ticks(lambda r: r["ground_impacts"])
    touch = next((t for t in hits if clear and t >= clear[0]), 0)
    assert touch == int(flight["first_touch_tick"])
    first = trace[hits[0]]["ground_impacts"].split("|")[0] if hits else ""
    if touch:
        closing = trace[touch]["ground_impacts"].split("|")[0].split(":")[-1]
        assert abs(float(closing) - float(flight["closing_m_s"])) < 0.000051
    assert not ticks(lambda r: r["gear_jammed"] == "true" or r["gear_blocked"] == "true")
    assert not ticks(lambda r: int(r["stalled_fins"]))
    moving = ticks(lambda r: r["gear_moving"] == "true")
    stowed = ticks(lambda r: float(r["gear_fraction"]) == 0) if moving else []
    if flight["arm"] == "clearance":
        assert float(trace[moving[0]]["agl_m"]) > 20
    return dict(arm=flight["arm"], case=flight["case"], first_clear=clear[0] if clear else "",
                crest_tick=peak("agl_m")["tick"], crest_m=peak("agl_m")["agl_m"],
                max_g_tick=peak("load_g")["tick"], positive_crew_ticks=join(crews),
                peak_crew=peak("crew_strain")["crew_strain"], end_crew=data[-1]["crew_strain"],
                panels_any=len(stalls), panels_over_10cm=len(airborne),
                first_over_10cm_stall=airborne[0] if airborne else "",
                last_over_10cm_stall=airborne[-1] if airborne else "",
                gear_start=moving[0] if moving else "",
                gear_start_agl_m=trace[moving[0]]["agl_m"] if moving else "",
                gear_stalled_ticks=join(ticks(lambda r: r["gear_stalled"] == "true")),
                gear_stowed=stowed[0] if stowed else "",
                end_gear_fraction=data[-1]["gear_fraction"],
                raw_ground_tick=hits[0] if hits else "", raw_ground_event=first,
                end_speed_m_s=data[-1]["surface_m_s"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("original", type=Path, help="verified 23-air-check/cases export")
    parser.add_argument("run", type=Path, help="directory with the five supplementary schedules")
    parser.add_argument("--reader", type=Path, help="replay KMRs instead of reading saved trace CSVs")
    parser.add_argument("--export", type=Path, help="emit tables in a fresh directory")
    args = parser.parse_args()
    if not __debug__:
        parser.error("requires assertions, omit -O")
    check_commands()
    if args.export:
        args.export.mkdir()

    def table(name, records):
        buf = io.StringIO()
        writer = csv.DictWriter(buf, fieldnames=records[0].keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerows(records)
        raw = buf.getvalue().encode()
        if args.export:
            (args.export / name).write_bytes(raw)
        else:
            assert (HERE / name).read_bytes() == raw, name

    original = args.original
    for file, digest in [
        ("cases.txt", "087486e87dbab066921a8420b02089586ef9f63cb6cbc8d67c81cf12bf1f3ce0"),
        ("results.csv", "aba9ceea7484f525195767aa5b481e6a810f376b723be870ad01d3e3df7dfe22"),
        ("axes.csv", "ccfb924e771a1f9ea6a338cbfd675fa0bef51b36197d0ab86c83d7462574f5c6")
    ]:
        assert hashlib.sha256((original / file).read_bytes()).hexdigest() == digest, file
    old = {r["case"]: r for r in rows(GEAR) if r["rev"] == "c2b07ca5" and r["group"] == "cases"}
    assert old["heavy-mild"]["exposed_ticks"] == "2"
    assert len({(original / (n + ".kmr")).read_bytes() for n in FLAGS if n.startswith("fast-")}) == 1
    samples = []
    for arm in ("gear", "cold", "slopes"):
        directory = args.run / arm
        file = HERE / ("slopes.txt" if arm == "slopes" else "prefixes.txt")
        assert file.read_bytes() == (directory / "cases.txt").read_bytes()
        data = rows(directory / "results.csv")
        assert [r["case"] for r in data] == list(commands(file))
        assert all(r["case"].endswith("-" + r["ticks"]) for r in data)
        samples.extend(dict(arm=arm, **r) for r in data)

    flights, observations, axes, slopes, events = [], [], [], [], []
    cache = {}
    for arm in ("original", "revised", "clearance", "neighbors"):
        directory = original if arm == "original" else args.run / arm
        file = LADDER if arm == "original" else HERE / (arm + ".txt")
        assert file.read_bytes() == (directory / "cases.txt").read_bytes()
        schedules = commands(file)
        names = FLAGS if arm in ("original", "revised") else list(schedules)
        results = {r["case"]: r for r in rows(directory / "results.csv")}
        assert list(results) == list(schedules)
        for name in names:
            r = results[name]
            previous = old["heavy-mild" if arm == "neighbors" else name]
            assert r["wet_kg"] == previous["wet_kg"] and schedules[name][1] == previous["limit"]
            flight = dict(arm=arm, limit=previous["limit"], **r)
            flights.append(flight)
            tape = directory / (name + ".kmr")
            if args.reader:
                key = tape.read_bytes()
                if key not in cache:
                    text = subprocess.check_output([args.reader, tape], text=True)
                    cache[key] = list(csv.DictReader(io.StringIO(text)))
                trace = cache[key]
            else:
                trace = rows(args.run / "trace" / arm / (name + ".csv"))
            observations.append(observe(flight, trace))
            for t in BOUNDARIES.get((arm, name), []):
                events.append(dict(arm=arm, case=name, **trace[t]))
            if arm == "original" and name in ("fast-neutral", "spear-turn"):
                stops = [p for p in samples if p["arm"] == "slopes"
                         or p["arm"] == "cold" and p["case"] == "spear-turn-780"]
                slopes.extend(climb(name, trace, stops))
        for r in rows(directory / "axes.csv"):
            if r["case"] in names:
                axes.append(dict(arm=arm, **r))

    assert len(flights) == 30 and len(axes) == 48 and len(slopes) == 6
    assert (args.run / "neighbors/delay64-mild.kmr").read_bytes() == (
        args.run / "revised/heavy-mild.kmr").read_bytes()
    table("flights.csv", flights)
    table("observations.csv", observations)
    table("axes.csv", axes)
    fields = ("arm case ticks wet_kg max_agl_m end_agl_m max_airspeed_m_s max_q_kpa "
              "max_g max_yield max_bank_deg end_track_deg end_x_m").split()
    table("samples.csv", [{k: r[k] for k in fields} for r in samples])
    table("events.csv", events)
    table("climbs.csv", [{k: f"{v:.6f}" if isinstance(v, float) else v for k, v in s.items()}
                         for s in slopes])
    print(f"Matched {len(flights)} flights, {len(axes)} forks, {len(samples)} stops and six intervals.")


if __name__ == "__main__":
    main()
