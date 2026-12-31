#!/bin/bash
# Run in the selected checkout, from its root. Creates a new ignored evidence directory.
set -euo pipefail
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" RUSTC_WRAPPER=
case ${1:?supply a new capture name} in
    *[!a-zA-Z0-9_-]*) echo "Use a single directory name" >&2; exit 2 ;;
esac
export OUT="$PWD/dist/23-crash-records/$1"
mkdir -p "$PWD/dist/23-crash-records"
mkdir "$OUT"
echo '*' > "$OUT/.gitignore"
mkdir "$OUT/home" "$OUT/tmp" "$OUT/data"
export HOME="$OUT/home" TMPDIR="$OUT/tmp" XDG_DATA_HOME="$OUT/data"
unset ASTRAL_KSP_PARTS ASTRAL_EXPLORERS_PROFILE FAST_TIME
export ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
git rev-parse HEAD > "$OUT/head"
rustc -Vv > "$OUT/rustc"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /bin/bash -eu <<'BUILD'
test "$(git rev-parse --show-toplevel)" = "$PWD"
name=examples/crash_records.rs
test ! -e "$name"
python3 -B - "$name" <<'PY'
from pathlib import Path
import sys
text = Path('examples/saturn_crash.rs').read_text()
for old, new in (
    ('    time::Instant,', ''),
    ('let start = Instant::now();', ''),
    ('let ms = start.elapsed().as_secs_f64() * 1000.;', 'let ms = 0.0_f64;'),
    ('fn main()', '#[path = "../benchmarks/encounters/crash-records/markers.rs"]\nmod markers;\nfn main()'),
    ('let initial = flight.time;', '''let mut markers = std::io::BufWriter::new(
        std::fs::File::create_new(env::var_os("CRASH_MARKERS").unwrap()).unwrap());
    let initial = flight.time;'''),
    ('total += ms;', '''markers::write(&mut markers, tick, before, &flight);
        total += ms;'''),
):
    if text.count(old) != 1:
        raise ValueError(old)
    text = text.replace(old, new)
with open(sys.argv[1], 'x') as out:
    out.write(text)
PY
cp "$name" "$OUT/driver.rs"
trap 'if cmp -s "$name" "$OUT/driver.rs"; then unlink "$name"; fi' EXIT
touch -c build.rs src/lib.rs "$name"
cargo build --locked --release --example crash_records --message-format=json > "$OUT/build.json"
python3 -B - <<'PY'
import json, os
from pathlib import Path
out = Path(os.environ['OUT'])
artifacts = [json.loads(s) for s in (out / 'build.json').read_text().splitlines()]
for file in ('build.rs', 'src/lib.rs', 'examples/crash_records.rs'):
    if not any(a['reason']=='compiler-artifact' and not a['fresh'] and
               Path(a['target']['src_path']).samefile(file) for a in artifacts):
        raise ValueError('not freshly built: '+file)
PY
cp "$CARGO_TARGET_DIR/release/examples/crash_records" "$OUT/driver"
shasum -a 256 "$OUT/driver" "$OUT/driver.rs" benchmarks/encounters/crash-records/markers.rs > "$OUT/pins"
BUILD
for workers in 4 1; do
    export ASTRAL_PHYSICS_THREADS="$workers"
    d="$OUT/saturn-$workers"
    mkdir "$d"
    for case in 500 250 fly; do
        args=(parked "$case" 181)
        if [[ $case = fly ]]; then args=(fly 120 1200); fi
        CRASH_MARKERS="$d/$case-markers.csv" "$OUT/driver" "${args[@]}" > "$d/$case-work.csv" 2> "$d/$case.log"
        cut -d, -f1,4 "$d/$case-markers.csv" > "$d/$case-trace.csv"
    done
done
