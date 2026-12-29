"""Use 'time' only during an exclusive window, with the exact traced releases."""
from collections import defaultdict
from datetime import datetime, timezone
from hashlib import sha256
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1]/"high-speed"/"stencil"))
from run import schedule, BLOCKS, CASES
from analyze import WORK, SMALL, check, read, require, save, ranks

BLOCKS[2] = 12
SMALL.extend(["ground-ridge", "ground-earth"])
ARMS = ("stock", "wall")
WORKERS = (1, 4)
PROGRAMS = {"saturn":"saturn_crash","small":"fast_work"}

def identities(build):
    result=[]
    for kind, name in PROGRAMS.items():
        for arm in ARMS:
            key = arm + "-" + kind
            exe = build / "bin" / arm / name
            lines = [json.loads(line) for line in (build/(key+".jsonl")).read_text().splitlines()]
            unique, = (line for line in lines if line.get("executable") and line["target"]["name"]==name)
            require(unique["reason"]=="compiler-artifact" and not unique["fresh"], key)
            require(unique["features"] == [] and unique["profile"]["opt_level"]=="3", key)
            require(Path(unique["executable"]).read_bytes()==exe.read_bytes(), key)
            result.append(dict(program=name,arm=arm,bytes=exe.stat().st_size,
                               sha256=sha256(exe.read_bytes()).hexdigest()))
    require(len({row["sha256"] for row in result})==4, "duplicate executables")
    return result

def launch(build, path, arm, workers, case, mode):
    small = case == "small"
    exe = build / "bin" / arm / PROGRAMS["small" if small else "saturn"]
    if small:
        args = [mode, "1" if mode=="trace" else "2", *SMALL]
    else:
        args = (["--trace"] if mode=="trace" else []) + CASES[case]
    with path.open("xb") as out, path.with_suffix(".log").open("xb") as log:
        subprocess.run([exe, *args], env=dict(os.environ, ASTRAL_PHYSICS_THREADS=str(workers)),
                       stdout=out, stderr=log, check=True, timeout=30)

def trace(build,out):
    folder=out/"trace"
    folder.mkdir(parents=True)
    save(out,"identity.csv",identities(build))
    for arm in ARMS:
        for n in WORKERS:
            for case in [*CASES,"small"]:
                key=f"{arm}-{n}-{case}"
                print(key,flush=True)
                launch(build,folder/(key+".csv"),arm,n,case,"trace")
    refs(out)

def refs(out):
    lines=read(WORK/"ticks.csv")
    expected={}
    for case in [*CASES,"small"]:
        def load(arm,n):
            return read(out/"trace"/f"{arm}-{n}-{case}.csv")
        a,b=[load(arm,1) for arm in ARMS]
        for arm,rows in zip(ARMS,(a,b)):
            require(rows==load(arm,4), (arm,case))
            if case!="small":
                stock=[r for r in lines if r["case"]==case]
                require(rows==[dict(tick=r["tick"], state=r["state"]) for r in stock], (arm,case))
                skip=("case","state")
            else:
                stock=rows
                require([r["case"] for r in rows]==
                        [k for k in SMALL for _ in range(3 if k=="ground-clear" else 4 if k.startswith("ground-") else 5)],case)
                require(all(r["limited"]=="false" and r["step_ns"]=="0" for r in rows),case)
                skip=("run","state","step_ns")
            expected[arm,case]=[{k:v for k,v in r.items() if k not in skip} for r in stock]
        if case=="small":
            diff=[(x["case"],int(x["tick"])) for x,y in zip(a,b,strict=True) if x!=y]
            require(diff==[("ground-normal",i) for i in (1,2,3)],diff)
            for x,y in zip(a,b):
                for k in ("case","tick","time_s","debris","limited","status"):
                    require(x[k]==y[k],(x,y,k))
    return expected

def time(build,out):
    folder=out/"timing"
    folder.mkdir()
    reference=refs(out)
    require(identities(build)==[{**r,"bytes":int(r["bytes"])} for r in read(out/"identity.csv")],"binary drift")
    with (out/"order.log").open("x") as log:
        for i,case,arm in schedule(ARMS):
            name=f"{i:02}-{case}-{arm}"
            print(datetime.now(timezone.utc).isoformat(),name,file=log,flush=True)
            launch(build,folder/(name+".csv"),arm,1 if case=="small" else 4,case,"time")
            list(check(folder,name,case,reference[arm,case]))

def report(out,dest):
    ref=refs(out)
    log=(out/"order.log").read_text().splitlines()
    require([r.split()[1] for r in log]==[f"{i:02}-{k}-{a}" for i,k,a in schedule(ARMS)],"order")
    dest.mkdir(parents=True)
    blocks=[]
    series=defaultdict(dict)
    for i,case,arm in schedule(ARMS):
        name=f"{i:02}-{case}-{arm}"
        for k,vals in check(out/"timing",name,case,ref[arm,case]):
            blocks.append(dict(case=k,block=i,arm=arm,**{key:round(v,8) for key,v in vals.items()}))
            if i: series[k,i][arm]=vals
    save(dest,"blocks.csv",blocks)
    summary=[]
    margins=[]
    resamples=list(ranks(12))
    for case in [*CASES,*SMALL]:
        cols=series[case,1]["stock"]
        for arm in ARMS:
            rows=[series[case,i][arm] for i in range(1,13)]
            worst=max(rows,key=lambda r:r.get("max_step",r["peak"]))
            values={k:round(median(row[k] for row in rows),7) for k in cols if k not in ("worst_tick","max_step")}
            for k in ("over_budget","over16_67","over33_33"):
                values[k]=sum(row[k] for row in rows)
            summary.append(dict(case=case,arm=arm,blocks=len(rows),**values,
                                maximum=worst.get("max_step",worst["peak"]),worst_tick=worst["worst_tick"]))
        for k in cols:
            if k in ("worst_tick","max_step","over_budget","over16_67","over33_33"): continue
            d=sorted(series[case,i]["stock"][k]-series[case,i]["wall"][k] for i in range(1,13))
            boot=sorted(.5*(d[a]+d[b]) for a,b in resamples)
            margins.append(dict(case=case,metric=k,saved_ms=round(median(d),7),
                                low=round(boot[249],7),high=round(boot[9749],7),wins=sum(x>0 for x in d)))
    save(dest,"summary.csv",summary)
    save(dest,"effects.csv",margins)

if __name__=="__main__":
    mode,a,b=sys.argv[1:]
    {"trace":trace,"time":time,"report":report}[mode](Path(a),Path(b))
