"""Validate profiles, group disjoint fragment spans and summarize the three captures."""
import json
from collections import defaultdict
from pathlib import Path
import sys
import zipfile

HERE = Path(__file__).resolve().parent
FAST = HERE.parents[1] / "high-speed"
sys.path.insert(0, str(FAST / "work"))
from report import FIXED, require, save
from paired import CASES

PHASES = """pieces loaded parts intervals structures shortened setup torque ablation limit thermal
            motion structure recovery changes boundary contact finish rk_force rk_calls terrain terrain_calls""".split()
SCOPE = """attempts snapshot trial sweep solve pilot batches parallel last_end last_work all_work cuts""".split()
OUTCOME = ("outside", "full", "floor", "sweep", "prefix", "restart")
LANE = ("serial", "last", "other")
SHAPE = ("single", "linked", "parked")


def capture(root, key, case, expected, every_tick):
    cold = (root / ("counts/" + key + ".csv")).read_bytes()
    require(cold == expected, key)
    rows = defaultdict(lambda: [0] * len(PHASES))
    spans = defaultdict(lambda: [0] * (len(SCOPE) + 1))
    last = -1
    for line in (root / ("counts/" + key + ".log")).read_text().splitlines():
        category = line.partition(",")[0]
        if category not in ("tick", "scope", "pieces"):
            continue
        tick = int(line.split(",")[1])
        if category == "tick":
            require(tick == last + 1, key)
            last = tick
        require(tick == last, key)
        groups = ("all", tick) if every_tick or tick in FIXED[case] else ("all",)
        if category == "tick":
            elapsed = int(line.split(",")[2])
            for scope in groups:
                spans[scope, "all"][0] += elapsed
            continue
        prefix, raw = line.split("[")
        fields = prefix.split(",")
        phase = OUTCOME[int(fields[2])]
        values = json.loads("[" + raw)
        for scope in groups:
            for kind in ("all", phase):
                if category == "scope":
                    t = spans[scope, kind]
                    for i, n in enumerate(values, 1):
                        t[i] += n
                else:
                    lane, shape = LANE[int(fields[3])], SHAPE[int(fields[4])]
                    for c in ("all", shape):
                        row = rows[scope, kind, lane, c]
                        for i, n in enumerate(values):
                            row[i] += n
    require(last + 1 == int(CASES[case][-1]), key)
    return rows, spans


def summarize(root, out, control=None):
    out.mkdir(parents=True, exist_ok=True)
    work, costs = [], []
    if control is None:
        with zipfile.ZipFile(FAST / "combined/raw.zip") as z:
            expected = {case: z.read(f"trace/combined-4-{case}.csv") for case in CASES}
    else:
        expected = {case: (control / f"{case}.csv").read_bytes() for case in CASES}
    for case in CASES:
        runs = [capture(root, f"{i}-{case}", case, expected[case], control is not None) for i in (1, 2, 3)]
        for i, (rows, spans) in enumerate(runs, 1):
            for (tick, kind, lane, shape), row in rows.items():
                work.append(dict(case=case, tick=tick, run=i, outcome=kind, lane=lane,
                                 shape=shape, sum_ns=sum(row[6:18]),
                                 **dict(zip(PHASES, row, strict=True))))
            for (tick, kind), row in spans.items():
                costs.append(dict(case=case, tick=tick, run=i, outcome=kind, step_ns=row[0],
                                  **dict(zip(SCOPE, row[1:], strict=True))))
    save(out, "pieces.csv", work)
    save(out, "scopes.csv", costs)


if __name__ == "__main__":
    source, out, *control = map(Path, sys.argv[1:])
    summarize(zipfile.Path(source) if source.is_file() else source, out, *control)
