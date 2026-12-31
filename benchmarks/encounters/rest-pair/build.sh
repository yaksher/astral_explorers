#!/bin/bash
# Build a private library-test observer. No game or live save files are opened.
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" RUSTC_WRAPPER=
export ROOT="$PWD" REPORT="$PWD/dist/20-rest-pair" TOOL="$PWD/benchmarks/encounters/rest-pair"
mkdir -p "$REPORT"
echo '*' > "$REPORT/.gitignore"
export HOME="$REPORT/private/home" TMPDIR="$REPORT/private/tmp" XDG_DATA_HOME="$REPORT/private/data" XDG_CONFIG_HOME="$REPORT/private/config" XDG_CACHE_HOME="$REPORT/private/cache"
mkdir -p "$HOME" "$TMPDIR" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME"
unset ASTRAL_KSP_PARTS ASTRAL_EXPLORERS_PROFILE FAST_TIME
export ASTRAL_STOCK_PARTS="$ROOT/content/parts.toml"
rev=525f8ccf0a14e21313cb15b7510b9045006962ab
src="$REPORT/source"
mkdir "$src"
git archive "$rev" Cargo.lock Cargo.toml build.rs src native tests examples | tar -x -C "$src"
git diff --exit-code "$rev" -- content
ln -s "$ROOT/content" "$src/content"
# Only the original benchmark inputs are used by the library tests.
git diff --exit-code "$rev" -- benchmarks/air
ln -s "$ROOT/benchmarks" "$src/benchmarks"
git show 9807b7547f610242609333a35e926cfa07b520d3:src/ground/crater_coast.rs > "$src/src/ground/crater_coast.rs"
python3 -B "$TOOL/observe.py" "$src"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /bin/bash -eu <<'BUILD'
cd "$REPORT/source"
touch -c build.rs native/portrait.h src/{lib,ground,contact,intercraft,debris}.rs src/intercraft/{observer,trace}.rs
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
