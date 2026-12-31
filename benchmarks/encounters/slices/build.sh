#!/bin/sh
# In a clean e786fb05 game tree with the benchmark files present.
. benchmarks/encounters/slices/env.sh
case "$1" in stock|sliced) export arm="$1";; *) exit 2;; esac
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" sh -eu <<'BUILD'
git diff --exit-code HEAD -- src native examples build.rs content Cargo.toml Cargo.lock
driver=examples/crash_slices.rs
test ! -e "$driver"
test ! -e "$D/bin/$arm"
patch="$P/service.patch"
applied=no
restore() {
    if [ "$applied" = yes ]; then git apply -R "$patch"; fi
    if cmp -s "$driver" "$D/$arm.rs"; then unlink "$driver"; fi
}
trap restore EXIT
{
    echo '#![allow(unexpected_cfgs, dead_code)]'
    sed '/^fn main()/,$d' examples/saturn_crash.rs
    cat "$P/probe.rs"
} > "$D/$arm.rs"
cp "$D/$arm.rs" "$driver"
set --
if [ "$arm" = sliced ]; then
    git apply "$patch"
    applied=yes
    set -- --cfg slices
fi
touch -c build.rs native/portrait.h src/lib.rs src/flight.rs src/intercraft.rs src/pilot.rs src/recording.rs "$driver"
cargo rustc --frozen --release --no-default-features --example crash_slices -v -- "$@" > "$D/$arm.log" 2>&1 || {
    tail -35 "$D/$arm.log"
    exit 1
}
grep -F "Compiling astral-explorers v0.1.0 ($PWD)" "$D/$arm.log"
grep -q -- '--crate-name astral_explorers .*src/lib.rs' "$D/$arm.log"
exe="$CARGO_TARGET_DIR/release/examples/crash_slices"
cp "$exe.d" "$D/$arm.d"
python3 -B - "$D/$arm.d" "$arm" <<'PY'
from pathlib import Path
import shlex, sys
deps = shlex.split(Path(sys.argv[1]).read_text())[1:]
files = {str(Path(s).resolve().relative_to(Path.cwd())) for s in deps}
assert {'build.rs','src/lib.rs','src/flight.rs','src/intercraft.rs','examples/crash_slices.rs'} <= files
assert ('benchmarks/encounters/slices/gate.rs' in files) == (sys.argv[2] == 'sliced')
print(len(files), 'local inputs')
PY
cp "$exe" "$D/bin/$arm"
shasum -a 256 "$D/bin/$arm"
BUILD
git diff --exit-code HEAD -- src native examples
