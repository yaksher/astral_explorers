#!/bin/bash
# Build a private library-test observer. No game or live save files are opened.
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" RUSTC_WRAPPER=
export ROOT="$PWD" REPORT="$PWD/dist/20-uniform-cap" TOOL="$PWD/benchmarks/encounters/uniform-cap"
mkdir -p "$ROOT/dist"
mkdir "$REPORT"
echo '*' > "$REPORT/.gitignore"
export HOME="$REPORT/private/home" TMPDIR="$REPORT/private/tmp" XDG_DATA_HOME="$REPORT/private/data" XDG_CONFIG_HOME="$REPORT/private/config" XDG_CACHE_HOME="$REPORT/private/cache"
mkdir -p "$HOME" "$TMPDIR" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
unset ASTRAL_KSP_PARTS ASTRAL_EXPLORERS_PROFILE FAST_TIME
export ASTRAL_STOCK_PARTS="$ROOT/content/parts.toml"
rev=ddd4bc10f9f889450bdbc5dd16f10efdc5c0d3d0
src="$REPORT/source"
mkdir "$src"
# Pin test inputs as well. In particular, later models changed embedded mission tapes.
git archive "$rev" Cargo.lock Cargo.toml build.rs src native tests examples \
    benchmarks/air/{cambered-jet,panel-stress,panels}.craft benchmarks/orbit/{t01,epochs}.csv \
    benchmarks/mission/{avoid,impact,lune}.kmr benchmarks/mission/support_cpu.rs \
    benchmarks/rover/course23-304.ktr benchmarks/frame/contract.metal \
    benchmarks/spaceplane/{acceptance,cpu}.rs | tar -x -C "$src"
git diff --exit-code "$rev" -- content
ln -s "$ROOT/content" "$src/content"
git diff --exit-code "$rev" f34db77ec63fcea617abd1d968f1c1e148b600e1 -- \
    src/{swing,intercraft,encounter,contact,compression,sweep_bounds,manifold,contact_block}.rs \
    src/{box_cast,beam_ray,displacement,rotation,flight,debris,rendezvous}.rs \
    src/{contact,intercraft,encounter}/ content/parts.toml

python3 -B "$TOOL/observe.py" "$src"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /bin/bash -eu <<'BUILD'
cd "$REPORT/source"
touch -c build.rs native/portrait.h src/{lib,swing,intercraft}.rs src/intercraft/rim_probe.rs
cargo test --frozen --profile play --lib --no-run --message-format=json > "$REPORT/compiler.json"
python3 -B - <<'PIN'
import hashlib, json, os, shutil
from pathlib import Path
out = Path(os.environ['REPORT'])
rows = [json.loads(line) for line in (out/'compiler.json').read_text().splitlines()]
for name in ('build.rs','src/lib.rs'):
    row, = [r for r in rows if r['reason']=='compiler-artifact' and Path(r['target']['src_path']) == Path.cwd()/name]
    assert row['fresh'] is False, row
pin = Path(row['executable'])
assert pin.is_relative_to(Path(os.environ['CARGO_TARGET_DIR'])/'play')
dest = out/'observer'
assert not dest.exists()
shutil.copy2(pin, dest)
def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()
assert sha(pin)==sha(dest)
(out/'pin.sha256').write_text(sha(dest)+'  observer\n')
PIN
BUILD
