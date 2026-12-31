#!/bin/bash
# One private test binary for both arms. No changes in the working source.
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" RUSTC_WRAPPER=
export ROOT="$PWD" OUT="$PWD/dist/20-cap-patch" TOOL="$PWD/benchmarks/encounters/cap-patch"
mkdir -p "$ROOT/dist"
mkdir "$OUT"
echo '*' > "$OUT/.gitignore"
export HOME="$OUT/private/home" TMPDIR="$OUT/private/tmp" XDG_DATA_HOME="$OUT/private/data" XDG_CONFIG_HOME="$OUT/private/config" XDG_CACHE_HOME="$OUT/private/cache"
mkdir -p "$HOME" "$TMPDIR" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
unset ASTRAL_KSP_PARTS ASTRAL_EXPLORERS_PROFILE FAST_TIME
export ASTRAL_STOCK_PARTS="$ROOT/content/parts.toml"
rev=f34db77ec63fcea617abd1d968f1c1e148b600e1
src="$OUT/source"
mkdir "$src"
git archive "$rev" Cargo.lock Cargo.toml build.rs src native tests examples \
    benchmarks/air/{cambered-jet,panel-stress,panels}.craft benchmarks/orbit/{t01,epochs}.csv \
    benchmarks/mission/{avoid,impact,lune}.kmr benchmarks/mission/support_cpu.rs \
    benchmarks/rover/course23-304.ktr benchmarks/frame/contract.metal \
    benchmarks/spaceplane/{acceptance.rs,cpu.rs,panels/wren-panels.craft} | tar -x -C "$src"
git diff --exit-code "$rev" -- content
ln -s "$ROOT/content" "$src/content"
python3 -B "$TOOL/observe.py" "$src"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /bin/bash -eu <<'BUILD'
cd "$OUT/source"
for input in build.rs native/portrait.h src/{lib,intercraft}.rs src/intercraft/probe.rs; do
    test -f "$input" && touch "$input" || exit 1
done
cargo test --frozen --profile play --lib --no-run --message-format=json > "$OUT/compiler.json"
python3 -B - <<'PIN'
import hashlib, json, os, shutil
from pathlib import Path
out = Path(os.environ['OUT'])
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
