"""Validate the stored histories and process order, then reduce complete matched blocks."""
from collections import Counter, defaultdict
from csv import DictReader, DictWriter
from io import StringIO
from math import ceil, isfinite
from pathlib import Path
from random import Random
from statistics import median
from sys import argv
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED
from compare import ARMS, CASES, N, SEED, SMALL, WORK, nonclock, require, schedule, verify

FIXED = {"500": (32, 33), "250": (45, 101, 102), "fly": (760,),
         **{f"ground-{k}": range(4) for k in ("oblique", "ridge", "normal")}}


def pack(root, path):
    with ZipFile(path, "x", compression=ZIP_DEFLATED) as z:
        for sub in ("check", "clocks"):
            for file in sorted((root / sub).iterdir()):
                z.writestr(ZipInfo(sub + "/" + file.name), file.read_bytes(), compress_type=ZIP_DEFLATED)
        z.writestr(ZipInfo("identity.csv"), (root / "identity.csv").read_bytes())


def series(path):
    with ZipFile(path) as z:
        def rows(name):
            return list(DictReader(StringIO(z.read(name + ".csv").decode())))
        ref = {}
        for n in (1, 2, 4, 5):
            for arm in ARMS:
                for case in WORK:
                    r = rows(f"check/{arm}-{case}-{n}")
                    require(ref.setdefault((arm, case), r) == r, (arm, case, n))
        verify(ref)
        order = iter(z.read("clocks/order.log").decode().splitlines())
        for b, case, arm in schedule():
            tag = f"{b:02}-{case}-{arm}"
            require(next(order).split()[-1] == tag, tag)
            measured = rows("clocks/" + tag)
            require(nonclock(measured) == nonclock(ref[arm, case]), tag)
            groups = defaultdict(list)
            for row in measured:
                ms = groups[row.get("case", case)]
                require(len(ms) == int(row["tick"]), tag)
                t = int(row["step_ns"]) / 1e6 if case == "small" else float(row["step_ms"])
                require(isfinite(t) and t > 0, tag)
                ms.append(t)
            require(list(groups) == (SMALL if case == "small" else [case]), tag)
            for label, ms in groups.items():
                yield b, label, arm, ms
        require(next(order, None) is None, "extra run")


def pct(ms, p):
    return sorted(ms)[ceil(len(ms) * p / 100) - 1]


def stalls(ms):
    return dict(over16=sum(v > 16.67 for v in ms), over33=sum(v > 33.33 for v in ms))


def describe(ms):
    return dict(calls=len(ms), median=median(ms), p95=pct(ms, 95), p99=pct(ms, 99),
                maximum=max(ms), **stalls(ms))


def save(path, rows):
    keys = dict.fromkeys(k for r in rows for k in r)
    with path.open("x") as stream:
        writer = DictWriter(stream, keys, lineterminator="\n")
        writer.writeheader()
        for row in rows:
            writer.writerow({k: round(v, 7) if isinstance(v, float) else v for k, v in row.items()})


def reduce(path, out):
    out.mkdir()
    summary, effects, fixed, blocks, pooled = [], [], [], [], []
    groups, calls, order = defaultdict(list), defaultdict(list), defaultdict(list)
    for b, case, arm, ms in series(path):
        stats = dict(total=sum(ms), p95=pct(ms, 95), p99=pct(ms, 99), peak=max(ms),
                     **{f"tick{i}": ms[i] for i in FIXED.get(case, ())})
        worst = ms.index(max(ms))
        blocks.append(dict(case=case, arm=arm, block=b, position=len(order[case,b]), worst=worst,
                           **stalls(ms), **stats))
        order[case,b].append(arm)
        if b < 0:
            continue
        groups[case,arm].append(stats)
        calls[case,arm].append(ms)
    rng = Random(SEED)
    samples = [rng.choices(range(N), k=N) for _ in range(10000)]
    for case in (*CASES, *SMALL):
        for arm in ARMS:
            rows, times = groups[case,arm], calls[case,arm]
            require(len(rows) == len(times) == N, case)
            maximum = max(range(N), key=lambda i: rows[i]["peak"])
            worst = Counter(ms.index(max(ms)) for ms in times)
            all_calls = [t for ms in times for t in ms]
            pooled.append(dict(case=case, arm=arm, **describe(all_calls)))
            summary.append(dict(case=case, arm=arm, blocks=N,
                                **{k: median(r[k] for r in rows) for k in ("total", "p95", "p99", "peak")},
                                maximum=rows[maximum]["peak"], block=maximum,
                                tick=times[maximum].index(max(times[maximum])),
                                worst_counts=" ".join(f"{i}x{v}" for i,v in sorted(worst.items())),
                                **stalls(all_calls)))
            for i, ms in enumerate(zip(*times, strict=True)):
                if i in FIXED.get(case, ()) or max(ms) > 16.67:
                    fixed.append(dict(case=case, arm=arm, tick=i, **describe(ms)))
        for ref in ("base", "wall"):
            first = [order[case,i].index(ref) < order[case,i].index("final") for i in range(N)]
            require(sum(first) == N // 2, (ref, case))
            for k in groups[case,ref][0]:
                a, b = ([r[k] for r in groups[case,s]] for s in (ref, "final"))
                delta = [100 * (1 - y / x) for x, y in zip(a, b, strict=True)]
                boot = [median(delta[i] for i in sample) for sample in samples]
                effects.append(dict(case=case, reference=ref, metric=k, before=median(a), final=median(b),
                                    saved=median(delta), lo=pct(boot, 2.5), hi=pct(boot, 97.5),
                                    ref_first=median(v for v, f in zip(delta,first) if f),
                                    final_first=median(v for v, f in zip(delta,first) if not f)))
    for k, rows in [("summary", summary), ("effects", effects), ("fixed", fixed),
                    ("blocks", blocks), ("pooled", pooled)]:
        save(out / (k + ".csv"), rows)


if __name__ == "__main__":
    {"pack": pack, "read": reduce}[argv[1]](*map(Path, argv[2:]))
