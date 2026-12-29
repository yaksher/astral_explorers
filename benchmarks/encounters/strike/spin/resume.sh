#!/bin/bash
# Reuse only the manifest-declared, fresh release libraries. No Cargo changes.
set -euo pipefail
root=$1
d=benchmarks/encounters/strike/spin
ref=${2:-$root/resume-base/1}
arms="base trial"
if [ "$#" -eq 2 ]; then arms=trial; fi
for arm in $arms; do
    p="$root/$arm-small"
    out="$root/resume-$arm"
    mkdir "$out"
    python3 - "$d/resume.rs" "$p/fast_work.jsonl" "$out" <<'PY'
import json
from pathlib import Path
import subprocess
import sys
source, manifest, out = map(Path, sys.argv[1:])
artifacts = [Path(p) for line in manifest.read_text().splitlines()
             for p in json.loads(line).get("filenames", []) if p.endswith((".rlib", ".dylib"))]
args = ["rustc", "--edition=2024", "-Copt-level=3", "-Ccodegen-units=1", "-Clto=thin"]
for parent in sorted({p.parent for p in artifacts}):
    args.extend(["-L", "dependency=" + str(parent)])
for name in ("astral_explorers", "bincode"):
    lib, = [p for p in artifacts if p.name.startswith("lib" + name + "-")]
    args.extend(["--extern", name + "=" + str(lib)])
subprocess.run(args + [str(source), "-o", str(out / "resume")], check=True, timeout=90)
PY
    export ASTRAL_STOCK_PARTS="$PWD/$p/content/parts.toml" ASTRAL_KSP_PARTS=
    for n in 1 2 4 5; do
        mkdir "$out/$n"
        ASTRAL_PHYSICS_THREADS=$n timeout -k 2 30 "$out/resume" "$out/$n"
        diff -qr "$ref" "$out/$n"
    done
done
(cd "$root/resume-trial/1"; shasum -a 256 *.bin) > "$root/states.sha"
