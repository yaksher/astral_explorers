#!/bin/bash
# Clock-free observer only. Build one --lib test pin for all cases.
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" RUSTC_WRAPPER=
export TOOL="$PWD/benchmarks/encounters/skid-cost"
case ${1:?new arm name} in *[!A-Za-z0-9_-]*) exit 2 ;; esac
export ARM="$PWD/dist/23-skid-cost/$1"
base=525f8ccf0a14e21313cb15b7510b9045006962ab
observer=565f987302b4110ff74b95f3ecf15477567419d8
test ! -e "$ARM"
git diff --exit-code "$base" -- content
mkdir -p "$ARM/source" "$ARM/private"
echo '*' > "$ARM/.gitignore"
export HOME="$ARM/private/home" XDG_DATA_HOME="$ARM/private/data" TMPDIR="$ARM/private/scratch"
export XDG_CACHE_HOME="$ARM/private/cache" XDG_CONFIG_HOME="$ARM/private/config"
mkdir -p "$HOME" "$XDG_DATA_HOME" "$TMPDIR" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME"
git archive "$base" Cargo.lock Cargo.toml build.rs src native examples tests | tar -x -C "$ARM/source"
git show "$observer:benchmarks/encounters/crater-coast/windows.rs" > "$ARM/windows.rs"
ln -s "$PWD/content" "$ARM/source/content"
ln -s "$PWD/benchmarks" "$ARM/source/benchmarks"
printf '%s\n' "$base" "$observer" > "$ARM/inputs"
shasum -a 256 "$TOOL/"{overlay.py,probe.rs,build.sh} "$ARM/windows.rs" >> "$ARM/inputs"
cd "$ARM/source"
python3 -B "$TOOL/overlay.py" "$ARM/windows.rs"
find src examples native tests Cargo.toml Cargo.lock build.rs -type f -exec shasum -a 256 {} + | LC_ALL=C sort > "$ARM/source.sha256"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /bin/bash -eu <<'BUILD'
rustc -Vv > "$ARM/rustc"
touch -c build.rs native/portrait.h src/lib.rs src/skid_cost.rs src/terrain/edits.rs src/terrain/edits/probe.rs
cargo test --frozen --profile play --lib --no-run --message-format=json > "$ARM/build.json"
python3 -B - <<'PY'
import hashlib, json, os, shutil
from pathlib import Path
arm = Path(os.environ["ARM"])
artifacts = [json.loads(line) for line in (arm / "build.json").read_text().splitlines()]
rows = [a for a in artifacts if a["reason"] == "compiler-artifact" and "astral-explorers" in a["package_id"]]
assert {Path(a["target"]["src_path"]) for a in rows} == {Path.cwd() / s for s in ["build.rs", "src/lib.rs"]}
assert all(not a["fresh"] for a in rows)
pin, = [Path(a["executable"]) for a in rows if a["executable"]]
assert pin.is_relative_to(Path(os.environ["CARGO_TARGET_DIR"]) / "play")
out = arm / "tests"
shutil.copy2(pin, out)
assert pin.read_bytes() == out.read_bytes()
(arm / "pin.sha256").write_text(hashlib.sha256(out.read_bytes()).hexdigest() + "  tests\n")
PY
BUILD
