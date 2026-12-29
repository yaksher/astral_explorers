"""Release comparison. Run time only during an exclusive, preflighted window."""
import csv
from datetime import datetime, timezone
import os
from pathlib import Path
import subprocess
import sys
import zipfile

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE.parent / name) for name in ("stencil", "split")]
from run import CASES, launch, schedule
from analyze import WORK, SMALL, check, read, require, save

ARMS = ("stock", "combined")
THREADS = (1, 2, 4, 5)


def identify(binaries):
    from identity import bodies
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow("program arm binary_sha256 debris_bytes debris_sha256 flight_bytes flight_sha256".split())
    for name in ("saturn_crash", "fast_work"):
        a, b = [bodies(binaries / arm / name) for arm in ARMS]
        require(all(u != v for u, v in zip(a, b)), name)
        for arm, row in zip(ARMS, (a, b)):
            writer.writerow([name, arm, *row])


def trace(root, binaries):
    folder = root / "trace"
    folder.mkdir(parents=True)
    cases = {k: ["saturn_crash", "--trace", *args] for k, args in CASES.items()}
    cases["small"] = ["fast_work", "trace", "1", *SMALL]
    for arm in ARMS:
        for threads in THREADS:
            for case, (name, *args) in cases.items():
                key = f"{arm}-{threads}-{case}"
                print(key, flush=True)
                with (folder / (key + ".csv")).open("xb") as out:
                    subprocess.run([binaries / arm / name, *args], check=True, timeout=30,
                                   env=dict(os.environ, ASTRAL_PHYSICS_THREADS=str(threads)),
                                   stdout=out, stderr=subprocess.PIPE)
    references(root)


def references(root):
    ref = {}
    ticks = read(WORK / "ticks.csv")
    small = read(WORK / "small.csv")
    for case in [*CASES, "small"]:
        original = (small if case == "small" else
                    [dict(tick=r["tick"], state=r["state"]) for r in ticks if r["case"] == case])
        for arm in ARMS:
            rows = None
            for n in THREADS:
                key = f"{arm}-{n}-{case}.csv"
                current = read(root / "trace" / key)
                if rows is None:
                    rows = current
                require(current == rows, key)
            if case != "small" or arm == "stock":
                require(rows == original, (arm, case))
            else:
                changed = set()
                for a, b in zip(original, rows, strict=True):
                    require((a["case"], a["tick"]) == (b["case"], b["tick"]), b)
                    if a != b:
                        print(a["case"], a["tick"], " ".join(k for k in b if a[k] != b[k]))
                        changed.add((a["case"], int(a["tick"])))
                expected = {("pair-head", i) for i in range(1, 5)}
                expected.update(("pair-opposed", i) for i in range(5))
                require(changed == expected, changed)
            ref[arm, case] = (
                [{k: v for k, v in r.items() if k not in ("run", "step_ns", "state")} for r in rows]
                if case == "small" else
                [{k: v for k, v in r.items() if k not in ("case", "state")}
                 for r in ticks if r["case"] == case])
    return ref


def measure(root, binaries):
    folder = root / "timing"
    folder.mkdir()
    seen = {}
    with (root / "order.log").open("x") as order:
        for b, case, arm in schedule(ARMS):
            stem = f"{b:02}-{case}-{arm}"
            print(datetime.now(timezone.utc).isoformat(), stem, file=order, flush=True)
            rows = launch(binaries / arm, folder / (stem + ".csv"), case)
            key = (arm if case == "small" else "both", case)
            require(seen.setdefault(key, rows) == rows, stem)


def analyze(root, out):
    from collections import Counter, defaultdict
    from statistics import median
    from analyze import ranks

    ref = references(root)
    out.mkdir(parents=True, exist_ok=True)
    log = (root / "order.log").read_text().splitlines()
    expected = [f"{b:02}-{case}-{arm}" for b, case, arm in schedule(ARMS)]
    require(len(log) == 488 and [r.split()[1] for r in log] == expected, "order")
    times = [datetime.fromisoformat(r.split()[0]) for r in log]
    require(times == sorted(times), "backwards clock")
    blocks = []
    cases = defaultdict(lambda: defaultdict(dict))
    for b, name, arm in schedule(ARMS):
        stem = f"{b:02}-{name}-{arm}"
        for case, v in check(root / "timing", stem, name, ref[arm, name]):
            blocks.append(dict(case=case, block=b, arm=arm,
                               **{k: round(x, 8) for k, x in v.items()}))
            if b:
                cases[case][b][arm] = v
    require(set(cases) == set(CASES) | set(SMALL), "incomplete cases")
    effects, summaries = [], []
    draws = list(ranks(60))
    for case, pairs in cases.items():
        require(set(pairs) == set(range(1, 61)), case)
        order = [next(iter(p)) for p in pairs.values()]
        require(Counter(order) == {a: 30 for a in ARMS}, case)
        for arm in ARMS:
            rows = [p[arm] for p in pairs.values()]
            metric = "peak" if case in CASES else "max_step"
            slow = max(pairs, key=lambda i: pairs[i][arm][metric])
            worst = pairs[slow][arm]
            summary = {k: round(median(r[k] for r in rows), 6)
                       for k in ("total", "p95", "p99", "peak")}
            summary.update({k: sum(r[k] for r in rows)
                            for k in ("over16_67", "over33_33", "over_budget")})
            counts = sorted(Counter(r["worst_tick"] for r in rows).items())
            summaries.append(dict(case=case, arm=arm, **summary, maximum=worst[metric],
                                  block=slow, tick=worst["worst_tick"],
                                  worst_tick_counts=" ".join(f"{k}:{n}" for k, n in counts)))
        for k in pairs[1]["stock"]:
            if k == "worst_tick":
                continue
            base, updated = [[p[a][k] for p in pairs.values()] for a in ARMS]
            counts = k.startswith("over")
            delta = [x - y if counts else 100 * (1 - y / x)
                     for x, y in zip(base, updated, strict=True)]
            ordered = sorted(delta)
            boot = sorted((ordered[i] + ordered[j]) / 2 for i, j in draws)
            effects.append(dict(case=case, metric=k, n=len(delta),
                                stock=round(median(base), 6), combined=round(median(updated), 6),
                                units="ticks" if counts else "percent",
                                saving=round(median(delta), 4), low=round(boot[249], 4),
                                high=round(boot[9749], 4), wins=sum(v > 0 for v in delta),
                                **{a + "_first": round(median(v for v, first in zip(delta, order)
                                                            if first == a), 4) for a in ARMS}))
    save(out, "blocks.csv", blocks)
    save(out, "summary.csv", summaries)
    save(out, "effects.csv", effects)


def report(source, out):
    if source.is_file():
        with zipfile.ZipFile(source) as archive:
            analyze(zipfile.Path(archive), out)
    else:
        analyze(source, out)


if __name__ == "__main__":
    mode, *paths = sys.argv[1:]
    args = list(map(Path, paths))
    {"identity": identify, "trace": trace, "time": measure, "report": report}[mode](*args)
