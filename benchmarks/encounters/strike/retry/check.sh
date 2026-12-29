#!/bin/bash
# Compile and run only in an untimed, fresh export.
set -euo pipefail
base=745014cfc0dc218d7e23eb528278aedfe56a8138
d=$(cd "$(dirname "$0")" && pwd)
out="$1"
mkdir "$out"
git archive "$base" Cargo.toml Cargo.lock build.rs src examples native content tests benchmarks/air benchmarks/orbit benchmarks/mission benchmarks/frame/contract.metal benchmarks/spaceplane benchmarks/rover | tar -xf - -C "$out"
(cd "$out" && patch --batch -p1) <"$2"
(cd "$out" && shasum -a256 -c "$d/prefix.sha256")
python3 -B "$d/prove.py" "$out"
cd "$out"
export RUSTC_WRAPPER= CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=1 CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_BUILD_DIR="$PWD/target"
export CARGO_PROFILE_DEV_OPT_LEVEL=0 CARGO_PROFILE_DEV_DEBUG=0
cargo build --offline --frozen -j1 --no-default-features --example saturn_crash >build.log 2>&1
python3 -B - <<'PY'
from collections import Counter
from pathlib import Path
import csv
import os
import subprocess

for n in (1,4):
    for speed,ticks in [(500,34),(250,103)]:
        base = f"proof-{n}-{speed}"
        with open(base+".csv","xb") as stdout, open(base+".log","xb") as stderr:
            subprocess.run(["target/debug/examples/saturn_crash","--trace","parked",str(speed),str(ticks)],
                           env=dict(os.environ,ASTRAL_PHYSICS_THREADS=str(n)),
                           stdout=stdout,stderr=stderr,check=True,timeout=65)
        paths = Counter()
        forced = Counter()
        for r in csv.reader(open(base+".log")):
            if r[0]=="T": t = int(r[1])
            if r[0]=="V":
                for k in [t,"all"]:
                    paths[k,"starts"]+=1
                    paths[k,"read"]+=int(r[2])
                    paths[k,"write"]+=int(r[3])
                    paths[k,"steps"]+=int(r[4])
                    paths[k,"interrupted"]+=int(r[2]=="1" and float(r[6])<float(r[7]))
            if r[0]=="C": forced[r[2]]+=1
        assert forced==Counter({str(i):32 for i in range(5)}) and paths["all","read"]>0
        for k in [*([32,33] if speed==500 else [45,101,102]),"all"]:
            print(n,speed,k,*(paths[k,w] for w in ("starts","read","write","steps","interrupted")),sum(forced.values()) if k=="all" else "-")
PY
