"""Follow up the five-call tank near miss without the other 15 scenes."""
from collections import Counter, defaultdict
from csv import DictReader
from datetime import datetime, timezone
from io import StringIO
from itertools import permutations
from pathlib import Path
from random import Random
from statistics import median
import os
import subprocess
import sys
from zipfile import ZipFile, ZIP_DEFLATED

from compare import ARMS, binary, identities, nonclock, read, require, write
from reduce import pct, save

# Both schedules are fixed before collection. They are reduced separately.
LONG = sys.argv[-1:] == ["--long"]
N, REPEATS, SEED = (60, 405, 453405) if LONG else (30, 75, 454075)
WINDOWS = {"initial": range(1), "early": range(1, 5), "warm": range(5, REPEATS)}


def schedule():
    orders = list(permutations(ARMS)) * (N // 6)
    Random(SEED).shuffle(orders)
    require(set(Counter(orders).values()) == {N // 6}, orders)
    for block, order in enumerate(orders):
        for arm in order:
            yield block, arm


def canonical(rows, ref, tracing):
    require(len(rows) == REPEATS * 5, len(rows))
    for i, row in enumerate(rows):
        run, tick = divmod(i, 5)
        expected = dict(ref[tick], run=str(run))
        if tracing:
            require(row == expected, (row, expected))
        else:
            require(nonclock([row]) == nonclock([expected]), row)
            require(int(row["step_ns"]) > 0 and int(row["state"], 16) == 0, row)


def run(root, out, tracing):
    ref = [r for r in read(root / "check/base-small-1.csv") if r["case"] == "tank-clear"]
    require(len(ref) == 5 and all(r["hits"] == "0" and r["limited"] == "false" for r in ref), ref)
    if tracing:
        out.mkdir()
        write(out / "reference.csv", ref)
        plan = [(-1, a) for a in ARMS]
    else:
        require(ref == read(out / "reference.csv"), "changed reference")
        for arm in ARMS:
            canonical(read(out / f"trace-{arm}.csv"), ref, True)
        plan = schedule()
    log = "trace.log" if tracing else "order.log"
    with (out / log).open("x") as log_file:
        for b, arm in plan:
            src, exe = binary(root, arm, True)
            env = dict(os.environ, ASTRAL_PHYSICS_THREADS="4", ASTRAL_KSP_PARTS="",
                       ASTRAL_STOCK_PARTS=str(src / "content/parts.toml"))
            name = "trace" if tracing else f"{b:02}"
            print(datetime.now(timezone.utc).isoformat(), name, arm, file=log_file, flush=True)
            data = subprocess.check_output([exe, "trace" if tracing else "time", str(REPEATS), "tank-clear"],
                                           env=env, timeout=30)
            path = out / f"{name}-{arm}.csv"
            with path.open("xb") as f:
                f.write(data)
            canonical(read(path), ref, tracing)


def reduce(path, out):
    out.mkdir()
    groups, calls, orders = defaultdict(list), defaultdict(list), defaultdict(list)
    rng = Random(SEED)
    draws = [rng.choices(range(N), k=N) for _ in range(10000)]
    with ZipFile(path) as z:
        def records(name):
            return list(DictReader(StringIO(z.read(name + ".csv").decode())))
        ref = records("reference")
        require(len(ref) == 5 and all(r["case"] == "tank-clear" and r["hits"] == "0" for r in ref), ref)
        for arm in ARMS:
            canonical(records(f"trace-{arm}"), ref, True)
        order = iter(z.read("order.log").decode().splitlines())
        for b, arm in schedule():
            require(next(order).split()[1:] == [f"{b:02}", arm], (b,arm))
            orders[b].append(arm)
            rows = records(f"{b:02}-{arm}")
            canonical(rows, ref, False)
            ns = [int(r["step_ns"]) for r in rows]
            for window, indices in WINDOWS.items():
                for series in ("all", "tick1"):
                    values = [ns[5*i+k] / 1000 for i in indices for k in range(5) if series == "all" or k == 1]
                    groups[window,series,arm].append(dict(p95=pct(values,95), p99=pct(values,99),
                                                         peak=max(values), mean=sum(values)/len(values)))
                    calls[window,series,arm].extend(values)
        require(next(order, None) is None, "unexpected process")
    summaries, deltas = [], []
    for window in WINDOWS:
        for series in ("all", "tick1"):
            for arm in ARMS:
                vals = calls[window,series,arm]
                peak = vals.index(max(vals))
                recs = groups[window,series,arm]
                summaries.append(dict(window=window, series=series, arm=arm, calls=len(vals),
                                      **{k: median(r[k] for r in recs) for k in recs[0]},
                                      pooled95=pct(vals,95), pooled99=pct(vals,99), maximum=max(vals),
                                      tick=peak%5 if series=="all" else 1,
                                      over16=sum(t>16670 for t in vals), over33=sum(t>33330 for t in vals)))
            for base in ARMS[:2]:
                first = [orders[i].index(base) < orders[i].index("final") for i in range(N)]
                require(sum(first) == N // 2, first)
                for key in ("p95", "p99", "peak", "mean"):
                    x,y=([r[key] for r in groups[window,series,a]] for a in (base,"final"))
                    savings = [100*(1-b/a) for a,b in zip(x,y,strict=True)]
                    boot = [median(savings[i] for i in draw) for draw in draws]
                    deltas.append(dict(window=window, series=series, reference=base, metric=key,
                                       before=median(x), final=median(y), saved=median(savings),
                                       lo=pct(boot,2.5), hi=pct(boot,97.5),
                                       ref_first=median(v for v,f in zip(savings,first) if f),
                                       final_first=median(v for v,f in zip(savings,first) if not f)))
    save(out/"summary.csv", summaries)
    save(out/"effects.csv", deltas)


if __name__ == "__main__":
    action, *args = sys.argv[1:-1] if LONG else sys.argv[1:]
    if action in ("check","clock"):
        root, out = (Path(a).resolve() for a in args)
        require([{k:str(v) for k,v in row.items()} for row in identities(root)]==read(root/"identity.csv"),"builds")
        run(root,out,action=="check")
    elif action == "pack":
        source, path = map(Path,args)
        with ZipFile(path, "x", compression=ZIP_DEFLATED, compresslevel=9) as z:
            for file in sorted(source.iterdir()):
                z.write(file,file.name)
    elif action == "read":
        reduce(*map(Path,args))
    else:
        raise SystemExit("check ROOT DIR | clock ROOT DIR | pack DIR ZIP | read ZIP OUT [--long]")
