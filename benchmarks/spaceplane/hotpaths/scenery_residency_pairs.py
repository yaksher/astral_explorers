"""Matched actual fixed-scene capture callbacks, forced upload versus residency."""
import argparse
import csv
import math
import os
from pathlib import Path
import struct
import subprocess
import zlib

SCENES = {"pad": ["pad"], "coast": ["orbit", "Earth", "1"],
          "ascent": ["flight", "1"], "map": ["map", "1500"]}


def scenery_bytes(record):
    b = record.read_bytes()
    if b[:4] != b"KFR\x06" or zlib.crc32(b[:-4]) != struct.unpack_from("<I", b, len(b)-4)[0]:
        raise ValueError("Expected checked KFR6")
    off, sizes = 404, []
    for stride in (12,20,40,4,64,32,32,32,32,56,1,20,1):
        count, = struct.unpack_from("<I", b, off)
        off += 4 + count * stride
        sizes.append(count * stride)
    if off != len(b)-4:
        raise ValueError("KFR batch size mismatch")
    return sum(x > 0 for x in sizes[6:9]), sum(sizes[6:9])


def run(binary, args, env):
    r = subprocess.run([binary, *map(str,args)], env=env, capture_output=True,
                       text=True, check=True)
    if any(x in r.stdout+r.stderr for x in ("Validation Error", "Assertion failure", "[mvk-error]")):
        raise ValueError(r.stderr)
    if "SDL GPU driver: vulkan" not in r.stderr or "Vulkan MSAA: 1" not in r.stderr:
        raise ValueError("Expected Vulkan at one sample")
    return r.stderr


def pair(binary, original, out, profile, cases, orders, frames):
    out.mkdir(exist_ok=False, parents=True)
    env = {k:v for k,v in os.environ.items()
           if not k.startswith("ASTRAL_EXPLORERS_") and k != "LD_PRELOAD"}
    env.update(LP_NUM_THREADS="1", ASTRAL_EXPLORERS_VULKAN_MSAA="1")
    result=[]
    for block, order in enumerate(orders):
        for c in cases:
            stats, records={}, {}
            base_png=(original/f"{c}.png").read_bytes()
            base_kfr=(original/f"{c}.kfr").read_bytes()
            saved_uploads,saved_bytes=scenery_bytes(original/f"{c}.kfr")
            for v in order:
                pre=out/f"{c}-{block}-{v}"
                png,kfr=pre.with_suffix(".png"),pre.with_suffix(".kfr")
                args=env|{"ASTRAL_EXPLORERS_VERIFY_CAPTURE":str(frames),
                          "ASTRAL_EXPLORERS_RECORD_FRAME":str(kfr),"LD_PRELOAD":str(profile)}
                if v=="A":
                    args["ASTRAL_EXPLORERS_FORCE_SCENERY_UPLOADS"]="1"
                log=run(binary,["--capture",png,*SCENES[c]],args)
                pre.with_suffix(".log").write_text(log)
                rows=[tuple(map(int,x[1:])) for x in csv.reader(log.splitlines()) if x[:1]==["copy_pass"]]
                if f"{frames} identical Vulkan capture frames" not in log or [x[0] for x in rows]!=list(range(frames)):
                    raise ValueError(f"{c}: incomplete verified capture")
                if png.read_bytes()!=base_png:
                    raise ValueError(f"{c}: actual capture pixels changed")
                stats[v]=rows
                records[v]=kfr.read_bytes()
                print("timed",block,c,v,flush=True)
            if records["A"]!=records["B"]:
                raise ValueError(f"{c}: changed final capture KFR")
            if records["A"]!=base_kfr:
                raise ValueError(f"{c}: repeated capture differs from original complete KFR")
            for i,(a,b) in enumerate(zip(stats["A"],stats["B"])):
                diff=(a[1]-b[1],a[2]-b[2])
                expect=(0,0) if i==0 else (saved_uploads,saved_bytes)
                if diff!=expect:
                    raise ValueError(f"{c} frame {i}: expected skipped regions/bytes {expect} but got {diff}")
                if i>=2:
                    for v,row in (("A",a),("B",b)):
                        if row[3]>row[5] or min(row[3:])<0:
                            raise ValueError("invalid thread CPU timing")
                        result.append((block,v,c,*row))
    with (out/"rows.csv").open("w") as f:
        w=csv.writer(f,lineterminator="\n")
        w.writerow(("block","variant","scene","frame","uploads","bytes","copy_cpu_ns","copy_wall_ns","submit_cpu_ns","submit_wall_ns"))
        w.writerows(result)
    for c in cases:
        for v in "AB":
            r=[x for x in result if x[1:3]==(v,c)]
            print(c,v,len(r),*(round(sorted(x[j] for x in r)[math.ceil(len(r)*q)-1]/1e3,2)
                                for j in (6,8) for q in (.5,.95)),flush=True)


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("binary","original","out","profile"):
        p.add_argument(name,type=Path)
    p.add_argument("--case",action="append",choices=SCENES)
    p.add_argument("--order",action="append",choices=("AB","BA"))
    p.add_argument("--frames",type=int,default=5)
    a=p.parse_args()
    if a.frames<4:
        p.error("at least two retained frames")
    pair(a.binary.resolve(),a.original.resolve(),a.out.resolve(),a.profile.resolve(),
         a.case or list(SCENES),a.order or ["AB","BA","AB"],a.frames)
