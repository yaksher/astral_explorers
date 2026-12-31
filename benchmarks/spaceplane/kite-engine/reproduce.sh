#!/bin/bash
# From the checkout root on the project Mac. Use a private, matching launch tree.
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
here="$PWD/benchmarks/spaceplane/kite-engine"
old="$PWD/benchmarks/spaceplane/heavy-flight"
mkdir -p dist/31-kite-engine
run="$(mktemp -d "$PWD/dist/31-kite-engine/repeat.XXXXXXXX")"
export run
printf '*\n' > "$run/.gitignore"
echo "Kite output $run"
export HOME="$run/home" TMPDIR="$run/scratch" XDG_DATA_HOME="$run/data"
export XDG_CACHE_HOME="$run/data" XDG_CONFIG_HOME="$run/data"
mkdir "$HOME" "$TMPDIR" "$XDG_DATA_HOME" "$run/source"
trap 'rm -rf "$run/source" "$run/home" "$run/scratch" "$run/data"' EXIT
git archive 281eab455b4d7a83822b51fb85ede5012cae47a7 \
    src native Cargo.toml Cargo.lock build.rs examples tools tests/load_ladder.rs \
    benchmarks/spaceplane/load-ladder content ':(exclude)content/art/**/*.rgba' \
    ':(exclude)content/terrain/*.alb' | tar -xf - -C "$run/source"
(
    cd "$run/source"
    cp "$old/kite.craft" examples/kite.craft
    cp "$old/cases.txt" examples/kite-cases.txt
    sed '/^fn main()/,$d' "$old/trial.rs" > examples/kite_engine.rs
    cat "$here/observe.rs" >> examples/kite_engine.rs
    export ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"

    if [[ -n "${LADDER_PIN:-}" || -n "${KITE_PIN:-}" ]]; then
        [[ "$(shasum -a 256 "$LADDER_PIN" | cut -d' ' -f1)" == 07544b15d2b743a495d8238a0e4123189d7dc9dd931a275542d221bd3c50ade2 ]]
        [[ "$(shasum -a 256 "$KITE_PIN" | cut -d' ' -f1)" == be5959e16b3af17abd502c1daf7341ebe3163553862d289d8f03d65157e02079 ]]
    else
        # Keep both Cargo calls and executable copies inside the same lock.
        /usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" bash -euo pipefail <<'BUILD'
export CARGO_INCREMENTAL=0 RUSTC_WRAPPER=
touch -c build.rs src/lib.rs src/main.rs examples/kite_engine.rs tests/load_ladder.rs
cargo build --frozen --profile play --no-default-features --example kite_engine
cp "$CARGO_TARGET_DIR/play/examples/kite_engine" "$run/kite-engine"
cargo test --frozen --profile play --no-default-features --no-run --test load_ladder \
    --message-format=json > "$run/ladder.json"
python3 -B - "$run" <<'PY'
import json, shutil, sys
from pathlib import Path
run = Path(sys.argv[1])
with (run / "ladder.json").open() as f:
    [binary] = [r["executable"] for r in map(json.loads, f)
                if r.get("executable") and r["target"]["name"] == "load_ladder"]
shutil.copy2(binary, run / "load-ladder")
PY
BUILD
        LADDER_PIN="$run/load-ladder"
        KITE_PIN="$run/kite-engine"
    fi

    ladder() {
        LADDER_CASES="$1" LADDER_OUT="$run/$2" "$LADDER_PIN" --ignored --nocapture --test-threads=1
        cmp "$run/$2/results.csv" "$here/$3"
    }

    ladder "$old/cases.txt" original original-ladder.csv
    "$KITE_PIN" "$run/measured" > "$run/checks.txt"
    ladder "$here/revised.txt" revised-ladder revised-ladder.csv
    "$KITE_PIN" "$run/revised" "$here/revised.txt" >> "$run/checks.txt"
    # Keep the exact controls and compare a second tape through the actual end.
    end="$(tail -1 "$run/revised/ticks.csv" | cut -d, -f2)"
    sed "s/kite 3455 /kite $end /" "$here/revised.txt" > "$run/full.txt"
    ladder "$run/full.txt" full-ladder full-ladder.csv
)
(cd "$run" && shasum -a 256 -c "$here/sha256.txt")
python3 -B "$here/reduce.py" "$run" "$run/tables"
cmp "$here/checks.txt" "$run/checks.txt"
for file in comparison.csv selected463.csv touches.csv; do
    cmp "$here/$file" "$run/tables/$file"
done
echo "Kite matched the original failures, revised landing, full traces and tapes."
