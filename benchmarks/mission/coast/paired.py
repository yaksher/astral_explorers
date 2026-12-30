"""23-coast. Collect fresh processes under an exclusive grant, or reduce saved raw data."""
import csv
from datetime import datetime, timezone
import hashlib
import os
from pathlib import Path
import random
from statistics import median
import subprocess
import sys

MISSION = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(MISSION))
from paired_replay import measure, stats

ARMS = ("base", "candidate")
CRASH = {"500": ("parked", "500", "181"), "250": ("parked", "250", "181"),
         "fly": ("fly", "120", "1200")}
WINDOWS = ((36710, 38000), (36802, 38092), (58892, 61133), (59129, 61302),
           (59586, 59823), (66934, 66975))
CASES = ("mission", *CRASH)
SEED = 230389


def require(ok, context):
    if not ok:
        raise ValueError(context)


def order(pairs, stress):
    require(0 < pairs <= stress and not (pairs % 2 or stress % 2), "balanced even pairs required")
    rng = random.Random(SEED)
    first = {}
    for case in CASES:
        seq = list(ARMS) * ((pairs if case == "mission" else stress) // 2)
        rng.shuffle(seq)
        first[case] = [ARMS[0], *seq]
    for block in range(stress + 1):
        cases = list(CASES if block <= pairs else CRASH)
        rng.shuffle(cases)
        for case in cases:
            for arm in ARMS if first[case][block] == ARMS[0] else reversed(ARMS):
                yield block, case, arm


def identity(bins):
    return {(arm, name): hashlib.sha256((bins / arm / name).read_bytes()).hexdigest()
            for arm in ARMS for name in ("mission_replay", "saturn_crash")}


def capture(root, bins, pairs, stress):
    hashes = identity(bins)
    require(len(set(hashes.values())) == 4, "duplicate build")
    root.mkdir(parents=True)
    env = dict(os.environ, HOME=str(root.resolve()), ASTRAL_PHYSICS_THREADS="4",
               ASTRAL_STOCK_PARTS=str(MISSION.parents[1] / "content" / "parts.toml"))
    env.pop("ASTRAL_KSP_PARTS", None)
    with (root / "order.csv").open("x") as log:
        print("block,case,arm,sha256,utc", file=log)
        for block, case, arm in order(pairs, stress):
            out = root / f"{block:02}-{case}-{arm}"
            out.mkdir()
            if case == "mission":
                exe, *args = "mission_replay", out, "--record-only", "--cpu"
            else:
                exe, args = "saturn_crash", CRASH[case]
            print(block, case, arm, hashes[arm, exe], datetime.now(timezone.utc).isoformat(),
                  sep=",", file=log, flush=True)
            with (out / "raw.txt").open("xb") as raw, (out / "stderr.txt").open("xb") as err:
                subprocess.run([bins / arm / exe, *args], env=env, check=True, timeout=30,
                               stdout=raw, stderr=err)
    require(identity(bins) == hashes, "executable changed during measurements")


def samples(path, case, reference):
    raw = path / "raw.txt"
    if case == "mission":
        state, rows = measure(path, raw.read_text().splitlines(), MISSION)
        require(reference.setdefault(case, state) == state, path)
        for name in rows:
            if name == "first_12000":
                continue
            with (path / f"{name}.csv").open() as f:
                data = list(csv.DictReader(f))
            for clock in ("elapsed_ns", "thread_ns"):
                values = [int(row[clock]) for row in data]
                require(min(values) > 0, path)
                yield name, clock, 1, values
                if name == "lune":
                    for lo, hi in WINDOWS:
                        yield f"{lo}-{hi}", clock, lo, values[lo - 1:hi]
        return
    with raw.open() as f:
        rows = list(csv.DictReader(f))
    times = [round(float(row.pop("step_ms")) * 1e6) for row in rows]
    require(len(rows) == int(CRASH[case][-1]) and min(times) > 0, path)
    require(all(int(row["tick"]) == i for i, row in enumerate(rows)), path)
    require(reference.setdefault(case, rows) == rows, path)
    yield case, "elapsed_ns", 0, times
    yield case + "-warm", "elapsed_ns", 30, times[30:]


def reduce(root, pairs, stress, out):
    with (root / "order.csv").open() as f:
        log = list(csv.DictReader(f))
    plan = list(order(pairs, stress))
    require(len(log) == len(plan), "incomplete series")
    out.mkdir(parents=True)
    reference, runs, pins = {}, {}, {}
    metrics = ("total_ns", "p50_ns", "p95_ns", "p99_ns", "max_ns")
    with (out / "blocks.csv").open("x") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(["block", "case", "clock", "arm", "ticks", *metrics,
                    "worst_tick", "over_16_67", "over_33_33"])
        for row, (block, case, arm) in zip(log, plan):
            require((int(row["block"]), row["case"], row["arm"]) == (block, case, arm), row)
            key = arm, case == "mission"
            require(pins.setdefault(key, row["sha256"]) == row["sha256"], row)
            path = root / f"{block:02}-{case}-{arm}"
            for name, clock, start, times in samples(path, case, reference):
                n, *values = stats(times)
                peak = max(times)
                w.writerow([block, name, clock, arm, n, *values, peak, start + times.index(peak),
                            sum(t > 16_670_000 for t in times), sum(t > 33_330_000 for t in times)])
                if block:
                    runs.setdefault((name, clock), {}).setdefault(arm, []).append((*values, peak))
    require(len(set(pins.values())) == 4, "unexpected executable identities")
    rng = random.Random(SEED)
    draws = {n: [rng.choices(range(n), k=n) for _ in range(10_000)] for n in sorted({pairs, stress})}
    with (out / "effects.csv").open("x") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow("case clock pairs metric base_ns candidate_ns saving_pct lo95_pct hi95_pct".split())
        for (name, clock), series in runs.items():
            for j, metric in enumerate(metrics):
                a, b = ([r[j] for r in series[arm]] for arm in ARMS)
                change = [100 * (1 - y / x) for x, y in zip(a, b, strict=True)]
                boot = sorted(median(change[i] for i in draw) for draw in draws[len(a)])
                w.writerow([name, clock, len(a), metric, median(a), median(b),
                            *(f"{v:.3f}" for v in (median(change), boot[249], boot[9749]))])


if __name__ == "__main__":
    op, root, folder, pairs, stress = sys.argv[1:]
    if op == "capture":
        capture(Path(root), Path(folder), int(pairs), int(stress))
    elif op == "reduce":
        reduce(Path(root), int(pairs), int(stress), Path(folder))
    else:
        raise ValueError("capture RAW BINS N M or reduce RAW REPORT N M")
