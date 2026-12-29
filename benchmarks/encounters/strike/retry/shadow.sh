#!/bin/bash
# Diagnostics only. Do not use the executable's clock output.
set -euo pipefail
d=benchmarks/encounters/strike/retry
mkdir -p "$1"
root=$(cd "$1" && pwd)
python3 -B "$d/shadow.py" "$root/shadow"
export CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="$root/shadow/target" CARGO_BUILD_BUILD_DIR="$root/shadow/target"
(cd "$root/shadow" && CARGO_PROFILE_DEV_DEBUG=0 cargo build --offline --frozen -j1 --no-default-features --example saturn_crash)
python3 -B - "$root" <<'PY'
from pathlib import Path
import os, subprocess, sys

root = Path(sys.argv[1])
for n in (1,4):
    for mode,speed,ticks in [('parked',500,181),('parked',250,181),('fly',120,1200)]:
        stem = root/f'shadow-{n}-{speed}'
        with stem.with_suffix('.csv').open('xb') as out,stem.with_suffix('.log').open('xb') as log:
            subprocess.run([root/'shadow/target/debug/examples/saturn_crash','--trace',mode,str(speed),str(ticks)],
                           stdout=out,stderr=log,check=True,timeout=90,
                           env=dict(os.environ,ASTRAL_PHYSICS_THREADS=str(n)))
PY
python3 -B "$d/count.py" "$root" > "$root/shadow.csv"
python3 -B "$d/work.py" "$root" > "$root/work.csv"
