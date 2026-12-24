"""Portable CPU batches and optional Vulkan verified-readback batches. Never overwrite a run."""
import argparse
import csv
import gzip
import math
import os
from pathlib import Path
import random
import subprocess
from tempfile import TemporaryDirectory


def run(*cmd, env):
    p = subprocess.run(cmd, env=env, capture_output=True, text=True)
    if p.returncode:
        raise RuntimeError(f'{cmd}: {p.returncode}\n{p.stdout[-1200:]}\n{p.stderr[-1600:]}')
    return p


CPU_PAIRS = {(case, scope) for case in ("ascent", "ascent-map")
             for scope in ("physics", "publish", "packet")} | {
                 ("bay", "packet"), ("bay-wind", "packet"), ("rover", "physics")}
END_CASES = {"ascent", "ascent-map", "rover"}
SAMPLES = 360


def cpu_rows(stdout):
    """Return validated samples and canonical finite end records."""
    samples, ends = [], {}
    count = dict.fromkeys(CPU_PAIRS, 0)
    for row in csv.reader(stdout.splitlines()):
        if not row:
            continue
        if row[0] == "sample":
            if len(row) != 6:
                raise ValueError(f"Malformed CPU sample: {row}")
            _, case, scope, i, c, w = row
            key = (case, scope)
            if key not in count:
                raise ValueError(f"Unexpected CPU scope {case} {scope}")
            i, c, w = map(int, (i, c, w))
            if i != count[key] or i >= SAMPLES:
                raise ValueError(f"{case} {scope}: expected sample {count[key]}, got {i}")
            if min(c, w) < 0:
                raise ValueError(f"{case} {scope} sample {i}: negative time")
            count[key] += 1
            samples.append((case, scope, i, c, w))
        elif row[0] == "end":
            if len(row) != 5 or row[1] not in END_CASES or row[1] in ends:
                raise ValueError(f"Unexpected or duplicate end record: {row}")
            if not all(math.isfinite(float(v)) for v in row[2:]):
                raise ValueError(f"{row[1]}: nonfinite end record")
            ends[row[1]] = row
    for key, n in sorted(count.items()):
        if n != SAMPLES:
            raise ValueError(f"{' '.join(key)}: expected {SAMPLES} rows, got {n}")
    if set(ends) != END_CASES:
        raise ValueError(f"Missing end records: {END_CASES - ends.keys()}")
    if ends["ascent"][2:] != ends["ascent-map"][2:]:
        raise ValueError("Map changed the stock trajectory")
    return samples, [ends[case] for case in ("ascent", "ascent-map", "rover")]


def profile(args):
    env = {k:v for k,v in os.environ.items() if not k.startswith("ASTRAL_EXPLORERS_")}
    args.out.mkdir(parents=True, exist_ok=False)
    traces = []
    ends = None
    def add(phase, case, scope, block, i, cpu, wall):
        traces.append((phase, case, scope, block, i, cpu, wall))
    for b in range(args.blocks):
        cmd = ([args.cpu_bin.resolve()] if args.cpu_bin else
               ["cargo","run","--release","--frozen","--features","civilian-profile",
                "--bin","astral-explorers","--"])
        p = run(*cmd,"--profile-civilian", env=env)
        samples, finish = cpu_rows(p.stdout)
        if ends is not None and finish != ends:
            raise ValueError("CPU end states differ across blocks")
        for case,scope,i,c,w in samples:
            add("CPU",case,scope,b,i,c,w)
        ends = finish
    (args.out/"end-states.csv").write_text("\n".join(",".join(x) for x in ends)+"\n")
    if args.vulkan:
        exe = args.vulkan.resolve()
        with TemporaryDirectory() as d:
            scenarios = {"bay":["bay"],"flight":["flight","1"],"map":["map","1"],"track":["track","8.6","pair"]}
            for case, scene in scenarios.items():
                kfr, png = (Path(d)/(case+ext) for ext in (".kfr",".png"))
                run(exe,"--capture",png,*scene,env={**env,"ASTRAL_EXPLORERS_RECORD_FRAME":str(kfr),"ASTRAL_EXPLORERS_VULKAN_MSAA":"4"})
            rng = random.Random(763)
            for b in range(args.blocks):
                order = list(scenarios)
                rng.shuffle(order)
                for case in order:
                    kfr, png, out = (Path(d)/(case+ext) for ext in (".kfr",".png","-again.png"))
                    n = args.replays + 2
                    p = run(exe,"--replay-frame",kfr,out,env={**env,"ASTRAL_EXPLORERS_REPLAY_TIMINGS":"1",
                        "ASTRAL_EXPLORERS_VERIFY_REPLAY":str(n),"ASTRAL_EXPLORERS_VULKAN_MSAA":"4"})
                    assert "Vulkan MSAA: 4" in p.stderr and png.read_bytes() == out.read_bytes()
                    rows = [r for r in csv.reader(p.stderr.splitlines()) if r[:1] == ["replay_ns"]]
                    assert len(rows) == n
                    for i,(_,j,s,w,t) in enumerate(rows):
                        assert int(j)==i and int(t)>=int(s)+int(w)
                        if i<2: continue
                        for scope,v in zip(("submit","fence","verified"),(s,w,t)):
                            add("VK",case,scope,b,i-2,"",int(v))
    with gzip.open(args.out/"samples.csv.gz","wt",newline="") as f:
        out = csv.writer(f);out.writerow(("phase","case","scope","block","i","cpu_ns","wall_ns"));out.writerows(traces)
    for key in sorted(set(r[:3] for r in traces)):
        rows=[r for r in traces if r[:3]==key]
        col=5 if key[0]=="CPU" else 6
        arr=sorted(r[col]/1e6 for r in rows)
        print(*key,"N",len(arr),"p50/p95/p99/max ms",*(f'{arr[math.ceil(len(arr)*p)-1]:.4f}' for p in (.5,.95,.99,1)))

if __name__ == "__main__":
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("out",type=Path)
    p.add_argument("--cpu-bin",type=Path,help="prebuilt non-test release binary with civilian-profile")
    p.add_argument("--vulkan",type=Path,help="release binary (build first)")
    p.add_argument("--blocks",type=int,default=3);p.add_argument("--replays",type=int,default=8)
    args=p.parse_args()
    if not 1<=args.blocks<=1000 or not 1<=args.replays<=35_998: p.error("invalid sample count")
    profile(args)
