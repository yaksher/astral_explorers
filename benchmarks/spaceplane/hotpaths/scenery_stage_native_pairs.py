"""Actual changing snapshot captures and full-upload native replay proxy."""
import argparse
import csv
import math
import os
from pathlib import Path
import subprocess

SCENES = {
    "ascent1": ["flight", "1"],
    "ascent2": ["flight", "2"],
    "ascent3": ["flight", "3"],
    "map1": ["map", "1500", "20", "38", "4"],
    "map2": ["map", "1500", "42", "38", "4"],
}


def environment():
    env = {k:v for k,v in os.environ.items()
           if not k.startswith("ASTRAL_EXPLORERS_") and k != "LD_PRELOAD"}
    env.update(LP_NUM_THREADS="1", ASTRAL_EXPLORERS_VULKAN_MSAA="1")
    return env


def run(binary, args, env):
    r = subprocess.run([binary,*map(str,args)],env=env,capture_output=True,text=True,check=True)
    if any(x in r.stdout+r.stderr for x in ("Validation Error","Assertion failure","[mvk-error]")):
        raise ValueError(r.stderr)
    if "SDL GPU driver: vulkan" not in r.stderr or "Vulkan MSAA: 1" not in r.stderr:
        raise ValueError("expected one-sample Vulkan")
    return r.stderr


def capture(binary,out):
    out.mkdir(exist_ok=False,parents=True)
    env=environment()|{"ASTRAL_EXPLORERS_VULKAN_DEBUG":"1"}
    for c,args in SCENES.items():
        kfr=out/f"{c}.kfr";png=out/f"{c}.png"
        log=run(binary,["--capture",png,*args],env|{"ASTRAL_EXPLORERS_RECORD_FRAME":str(kfr)})
        (out/f"{c}.log").write_text(log)
        print("capture",c,flush=True)


def compare_capture(original,candidate):
    for c in SCENES:
        for ext in ("kfr","png"):
            if (original/f"{c}.{ext}").read_bytes()!=(candidate/f"{c}.{ext}").read_bytes():
                raise ValueError(f"changed {c} {ext}")
        print("capture exact",c,flush=True)


def rows(log,tag):
    return [tuple(map(int,x[1:])) for x in csv.reader(log.splitlines()) if x[:1]==[tag]]


def replay(binary,original,out,profile,cases,orders,frames,count):
    out.mkdir(exist_ok=False,parents=True)
    env=environment()
    result=[]
    metadata={}
    for block,order in enumerate(orders):
        for c in cases:
            for v in order:
                pre=out/f"{c}-{block}-{v}"; png=pre.with_suffix(".png")
                args=env|{"ASTRAL_EXPLORERS_VERIFY_REPLAY":str(frames),"LD_PRELOAD":str(profile)}
                if v=="A":args["ASTRAL_EXPLORERS_FORCE_FRESH_SCENERY_STAGING"]="1"
                log=run(binary,["--replay-frame",original/f"{c}.kfr",png],args)
                pre.with_suffix(".log").write_text(log)
                r=rows(log,"copy_pass")
                if (f"{frames} identical Vulkan replay frames" not in log or
                    [x[0] for x in r]!=list(range(frames)) or
                    png.read_bytes()!=(original/f"{c}.png").read_bytes()):
                    raise ValueError(f"incomplete or changed replay {c}")
                m=[x[:3] for x in r]
                if metadata.setdefault(c,m)!=m:
                    raise ValueError(f"destination upload region/byte count changed {c}")
                for x in r[2:]:
                    if x[3]>x[5]:raise ValueError("invalid CPU timings")
                    result.append((block,v,c,*x))
                print("timed",block,c,v,flush=True)
    with (out/"rows.csv").open("w") as f:
        w=csv.writer(f,lineterminator="\n")
        w.writerow(("block","variant","case","frame","uploads","bytes","copy_cpu_ns","copy_wall_ns","submit_cpu_ns","submit_wall_ns"))
        w.writerows(result)
    for c in cases:
        for v in "AB":
            r=[x for x in result if x[1:3]==(v,c)]
            print(c,v,len(r),*(round(sorted(x[j] for x in r)[math.ceil(len(r)*q)-1]/1e3,2)
                                for j in (6,8) for q in (.5,.95)))
    if count:
        rr=[]
        for c in cases:
            for v in "AB":
                pre=out/f"{c}-count-{v}";png=pre.with_suffix(".png")
                args=env|{"ASTRAL_EXPLORERS_VERIFY_REPLAY":"2","ASTRAL_EXPLORERS_VULKAN_DEBUG":"1",
                          "LD_PRELOAD":str(count)}
                if v=="A":args["ASTRAL_EXPLORERS_FORCE_FRESH_SCENERY_STAGING"]="1"
                log=run(binary,["--replay-frame",original/f"{c}.kfr",png],args)
                pre.with_suffix(".log").write_text(log)
                r=rows(log,"transfers")
                if (len(r)!=1 or "2 identical Vulkan replay frames" not in log or
                    png.read_bytes()!=(original/f"{c}.png").read_bytes()):
                    raise ValueError("incomplete count replay")
                rr.append((c,v,*r[0]));print("counts",c,v,*r[0],flush=True)
        with (out/"counts.csv").open("w") as f:
            w=csv.writer(f,lineterminator="\n")
            w.writerow(("case","variant","create_count","create_cpu_ns","map_count","map_cpu_ns","release_count","release_cpu_ns"))
            w.writerows(rr)


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    sub=p.add_subparsers(dest="command",required=True)
    a=sub.add_parser("capture")
    a.add_argument("binary",type=Path)
    a.add_argument("out",type=Path)
    a=sub.add_parser("compare")
    a.add_argument("original",type=Path)
    a.add_argument("candidate",type=Path)
    a=sub.add_parser("replay")
    for n in ("binary","original","out","profile"):a.add_argument(n,type=Path)
    a.add_argument("--case",choices=SCENES,action="append")
    a.add_argument("--order",choices=("AB","BA"),action="append")
    a.add_argument("--frames",type=int,default=5)
    a.add_argument("--count",type=Path)
    a=p.parse_args()
    if a.command=="capture":capture(a.binary.resolve(),a.out.resolve())
    elif a.command=="compare":compare_capture(a.original.resolve(),a.candidate.resolve())
    else:
        if a.frames<4:p.error("at least two warmed frames")
        replay(a.binary.resolve(),a.original.resolve(),a.out.resolve(),a.profile.resolve(),
               a.case or ["ascent2","map2"],a.order or ["AB","BA","AB"],a.frames,
               a.count.resolve() if a.count else None)
