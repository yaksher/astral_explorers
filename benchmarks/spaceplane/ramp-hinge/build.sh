#!/bin/sh
set -eu
# Linked worktrees share the primary checkout's Cargo cache and lock.
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
primary="$(dirname "$common_dir")"
if [ ! -e .git ] || [ ! -d "$common_dir" ] || [ "$primary" = / ] ||
   [ "$common_dir" != "$(git -C "$primary" rev-parse --show-toplevel)/.git" ] ||
   [ ! -f "$primary/Cargo.toml" ] || [ -L "$primary/target" ]; then
    echo "Run from a worktree root with a shared Cargo target in the primary checkout" >&2
    exit 1
fi
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$primary/target"
export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTC_WRAPPER=
export D="$PWD/dist/22-ramp-hinge"
export HOME="$D/home" XDG_DATA_HOME="$D/xdg" TMPDIR="$D/scratch"
export ASTRAL_STOCK_PARTS="$D/work/content/parts.toml"
cd "$D/work"
export NAME="$1"
test ! -f "$D/$NAME"
mkdir -p "$CARGO_TARGET_DIR"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /bin/sh -eu -c '
    touch build.rs native/portrait.h src/lib.rs src/flight.rs src/rotation.rs src/flight/spool_interruptions.rs src/ground.rs src/craft/routing.rs content/parts.toml
    cargo test --locked --offline --no-default-features --lib --no-run --message-format=json > "$D/$NAME.messages"
    python3 -B - "$D/$NAME" <<PY
import json,sys,pathlib,shutil
dest=pathlib.Path(sys.argv[1])
rows=map(json.loads,open(str(dest)+".messages"))
for row in rows:
    if row["reason"]=="compiler-message":print(row["message"]["rendered"])
    if row["reason"]=="compiler-artifact" and row.get("executable") and row["target"]["name"]=="astral_explorers":
        assert not row["fresh"] and pathlib.Path(row["target"]["src_path"]).resolve()==pathlib.Path("src/lib.rs").resolve()
        print(row["target"]["src_path"])
        shutil.copy2(row["executable"],dest)
assert dest.is_file()
PY
    shasum -a 256 "$D/$NAME"
'
