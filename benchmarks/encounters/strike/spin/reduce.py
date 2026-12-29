"""Pack checked raw clocks and reproduce paired estimates offline, including fixed ticks."""
from collections import Counter, defaultdict
import csv
import io
from math import ceil, isfinite
from pathlib import Path
from random import Random
from statistics import median
import sys
import zipfile

from run import ARMS, CASES, SEED, SMALL, OLD, nonclock, read, refs, require, schedule
from report import save

FIXED = {"500": (32, 33), "250": (0, 45, 101, 102), "fly": (760,),
         "ground-oblique": (0, 1, 2, 3), "ground-ridge": (0, 1, 2, 3)}


def pack(root, dataset, n):
    where = root / dataset
    reference = refs(root)
    with zipfile.ZipFile(where / "raw.zip", "x", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        def archive(key, p):
            info = zipfile.ZipInfo(key)
            z.writestr(info, p.read_bytes(), compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
        for case in reference:
            for workers in (1, 2, 4, 5):
                for arm in ARMS:
                    check = root / ("check-1-4" if workers in (1, 4) else "check-2-5")
                    p = check / f"{arm}-{case}-{workers}.csv"
                    require(read(p) == reference[case], p)
            archive(f"ref/{case}.csv", root / "check-1-4" / f"base-{case}-1.csv")
        archive("order.log", where / "order.log")
        archive("identity.csv", root / "ids.csv")
        for b, case, arm in schedule(n):
            name = f"{b:02}-{case}-{arm}.csv"
            archive(name, where / "clock" / name)


def pct(series, p):
    return sorted(series)[ceil(p * len(series) / 100) - 1]


def metrics(case, ms):
    require(all(isfinite(t) and t > 0. for t in ms), case)
    return dict(total=sum(ms), p95=pct(ms, 95), p99=pct(ms, 99), peak=max(ms),
                worst=ms.index(max(ms)), over16=sum(v > 16.67 for v in ms),
                over33=sum(v > 33.33 for v in ms),
                **{f"tick{i}": ms[i] for i in FIXED.get(case, ())})


def raw(archive, n):
    with zipfile.ZipFile(archive) as z:
        def rows(name):
            return list(csv.DictReader(io.StringIO(z.read(name).decode())))
        reference = {k: rows(f"ref/{k}.csv") for k in (*CASES, "small")}
        # Also check against the independently committed primary histories.
        for r in read(OLD / "ticks.csv"):
            case = r.pop("case")
            require(reference[case][int(r["tick"])] == r, case)
        require([len(reference[case]) for case in ("500", "250", "fly", "small")] ==
                [181, 181, 1200, 71], "missing history")
        require(all(r["limited"] == "false" for r in reference["small"]), "limited trial")
        order = iter(z.read("order.log").decode().splitlines())
        for b, case, arm in schedule(n):
            name = f"{b:02}-{case}-{arm}"
            require(next(order).split()[-1] == name, name)
            series = rows(name + ".csv")
            require(nonclock(series) == nonclock(reference[case]), name)
            groups = defaultdict(list)
            for r in series:
                key = r.get("case", case)
                require(int(r["tick"]) == len(groups[key]), name)
                groups[key].append(float(r["step_ms"]) if case != "small" else int(r["step_ns"]) / 1e6)
            require(list(groups) == (SMALL if case == "small" else [case]), name)
            for k, ms in groups.items():
                yield b, k, arm, ms
        require(next(order, None) is None, "extra run")


def reduce(archive, n, out):
    out.mkdir()
    blocks, compare, summary = [], [], []
    data = defaultdict(lambda: defaultdict(list))
    first = {}
    calls = defaultdict(list)
    for b, case, arm, ms in raw(archive, n):
        row = metrics(case, ms)
        who = first.setdefault((case, b), arm)
        blocks.append(dict(case=case, block=b, arm=arm, first=who, **row))
        if b >= 0:
            data[case][arm].append(row)
            for tick, elapsed in enumerate(ms):
                calls[case, arm, tick].append(elapsed)
    random = Random(SEED)
    choices = [random.choices(range(n), k=n) for _ in range(10000)]
    for case in (*CASES, *SMALL):
        for arm in ARMS:
            series = data[case][arm]
            require(len(series) == n, case)
            maximum = max(series, key=lambda r: r["peak"])
            worst = Counter(r["worst"] for r in series)
            summary.append(dict(case=case, arm=arm, blocks=n,
                                **{k: round(median(r[k] for r in series), 6)
                                   for k in ("total", "p95", "p99", "peak")},
                                maximum=maximum["peak"], tick=maximum["worst"],
                                worst_counts=" ".join(f"{k}x{c}" for k, c in sorted(worst.items())),
                                over16=sum(r["over16"] for r in series),
                                over33=sum(r["over33"] for r in series)))
        for k in ["total", "p95", "p99", "peak", *[f"tick{i}" for i in FIXED.get(case, ())]]:
            base, trial = ([r[k] for r in data[case][arm]] for arm in ARMS)
            effects = [100 * (1 - b / a) for a, b in zip(base, trial, strict=True)]
            draws = [median(effects[i] for i in selected) for selected in choices]
            order = [median(v for i, v in enumerate(effects) if first[case, i] == arm) for arm in ARMS]
            compare.append(dict(case=case, metric=k, base=round(median(base), 6),
                                trial=round(median(trial), 6), saved=round(median(effects), 3),
                                lo=round(pct(draws, 2.5), 3), hi=round(pct(draws, 97.5), 3),
                                base_first=round(order[0], 3), trial_first=round(order[1], 3)))
    def describe(case, arm, tick, ms):
        return dict(case=case, arm=arm, tick=tick, calls=len(ms),
                    minimum=min(ms), median=round(median(ms), 7), p95=pct(ms, 95),
                    p99=pct(ms, 99), maximum=max(ms),
                    over16=sum(t > 16.67 for t in ms), over33=sum(t > 33.33 for t in ms))

    positions, pooled = [], []
    for case in (*CASES, *SMALL):
        for arm in ARMS:
            merged = []
            for tick in range(sum(k[:2] == (case, arm) for k in calls)):
                ms = calls[case, arm, tick]
                require(len(ms) == n, (case, arm, tick))
                positions.append(describe(case, arm, tick, ms))
                merged.extend(ms)
            pooled.append(describe(case, arm, "all", merged))
    # Preserve the short list of requested positions and every late tick.
    # Unlisted positions had no misses in either arm.
    selected = {(r["case"], r["tick"]) for r in positions
                if r["over16"] or r["tick"] in FIXED.get(r["case"], ())}
    deadlines = [r for r in positions if (r["case"], r["tick"]) in selected]
    for file, records in (("deadlines", deadlines), ("blocks", blocks),
                          ("summary", summary), ("effects", compare),
                          ("positions", positions), ("pooled", pooled)):
        save(out, file + ".csv", records)


if __name__ == "__main__":
    action, *args = sys.argv[1:]
    if action == "pack":
        pack(Path(args[0]), args[1], int(args[2]))
    elif action == "read":
        reduce(Path(args[0]), int(args[1]), Path(args[2]))
    else:
        raise SystemExit("pack ROOT DATASET BLOCKS or read ZIP BLOCKS OUT")
