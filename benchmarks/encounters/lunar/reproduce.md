# Reproduce the combined Moon checks

Use the evidence checkout including the scripts in this directory. Run
from the repository root in Bash with Rust 1.101.0 on Apple silicon and
Python 3.10+. Use a **fresh** target. The original full outputs remain in
`/private/tmp/astral-23-lunar-check-04ffed92-7a4/target/lunar-check`
and `target/warp-check` next to it. Keep comparison material read-only.

```bash
set -euo pipefail
l="$PWD/benchmarks/encounters/lunar"
p="$PWD/target/lunar-repeat"
o=/private/tmp/astral-23-strike-integration-745014cf-7a4/target/strike-integration
base=/private/tmp/astral-31-lunar-practice-04ffed92-c79/target/lunar/baseline
py=/opt/homebrew/bin/python3
test ! -e "$p"
mkdir -p "$p"/{home,tmp,common,frames,overlay}
export CARGO_TARGET_DIR="$p/build" CARGO_BUILD_JOBS=1 CARGO_NET_OFFLINE=true
export CARGO_INCREMENTAL=0 RUSTC_WRAPPER= ASTRAL_KSP_PARTS=
r="$p/build/release"
x="$r/astral-explorers"
cargo build --frozen --offline --release --bin astral-explorers --example saturn_crash
cargo test --frozen --offline --release --lib --bin astral-explorers --no-run 2>"$p/build.log"
lib=$(sed -n 's/.*unittests src\/lib.rs (\(.*\))/\1/p' "$p/build.log")
desktop=$(sed -n 's/.*unittests src\/main.rs (\(.*\))/\1/p' "$p/build.log")
test -x "$lib" && test -x "$desktop"
(
  export HOME="$p/home" TMPDIR="$p/tmp" ASTRAL_PHYSICS_THREADS=4
  "$lib" --test-threads=1
  "$desktop" --test-threads=1
  "$lib" million_ --include-ignored --test-threads=1
  ASTRAL_KSP_PARTS="$o/catalogue/parts.toml" "$lib" --ignored --test-threads=1 \
    installed_lan_join_checks_the_imported_joint_model installed_catalogue_is_required_only_for_tapes_using_local_hardware
  "$desktop" --ignored --test-threads=1 lan_cannot_send_a_solo_step t10_menu_host_join_park_leave_and_rejoin_the_same_ship
  "$x" --mission
)
```

The [comparison](verify.py) uses the released example in trace mode and
the same release library for counters. Use Rust ThinLTO here to match
the release bitcode. Stock `--trace` prints incidental durations on
stderr. No elapsed values enter the comparisons.

```bash
sed 's/let start = Instant::now();/\/\/ Clock disabled in this diagnostic./;s/let ms = start.elapsed().as_secs_f64() \* 1000.;/let ms = 0.0_f64;/' examples/saturn_crash.rs > "$p/counters.rs"
cp examples/common/crash_trace.rs "$p/common/"
libs=()
for dir in "$r"/build/*/*/out; do libs+=(-L "dependency=$dir"); done
a=("$r"/build/astral-explorers/*/out/libastral_explorers-*.rlib)
b=("$r"/build/bincode/*/out/libbincode-*.rlib)
rustc --edition=2024 -O -C lto=thin -C codegen-units=1 "${libs[@]}" \
  --extern "astral_explorers=$a" --extern "bincode=$b" "$p/counters.rs" -o "$p/counters"
"$py" -B "$l/verify.py" "$o" "$base" "$lib" "$desktop" "$r/examples/saturn_crash" \
  "$p/counters" "$p/run1" > "$p/parity.csv"
cmp "$p/parity.csv" "$l/parity.csv"
"$py" -B "$l/capture.py" "$x" "$p/run1" "$o/../23-strike-package" "$p/replay"
```

The retained references are the [Strike comparison](../strike/) final
Saturn logs, pairs and `bed/prior-plain` histories with wall sensing,
the signed app's private package controls and the separately built
[practice baseline](practice/). The [support reproduction](support/#reproduce)
used the retained observer and a fresh output directory. Use a GPU-capable
session for captures and private test data roots.

```bash
(
  export HOME="$p/home" TMPDIR="$p/tmp" ASTRAL_PHYSICS_THREADS=4
  "$x" --capture "$p/picker.png" scenarios --lunar-impact
  for a in vertical angled; do
    "$x" --capture "$p/$a.png" lunar-impact "$a" --paused
    for n in 1 4; do
      for mode in shown hidden; do
        args=()
        if [ "$mode" = hidden ]; then args+=(--hide-flashes); fi
        tag="$p/$a-$n-$mode"
        ASTRAL_EXPLORERS_RECORD_FRAME="$tag.kfr" "$x" --capture "$tag.png" \
          lunar-impact "$a" --tick "$n" --paused "${args[@]}"
      done
    done
  done
)
git archive 17ff8be56e94d7c483133fd766925d0a0fe18198 Cargo.toml Cargo.lock build.rs \
  src native examples tests benchmarks/mission benchmarks/frame/contract.metal \
  benchmarks/spaceplane benchmarks/rover benchmarks/air benchmarks/orbit | tar -xf - -C "$p/overlay"
ln -s "$PWD/content" "$p/overlay/content"
cat "$l/writer.rs" >> "$p/overlay/src/mission/paused_step/tests/flashes.rs"
export CARGO_PROFILE_DEV_OPT_LEVEL=0 CARGO_PROFILE_TEST_OPT_LEVEL=0
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
(cd "$p/overlay" && CARGO_TARGET_DIR="$p/observe" ASTRAL_FLASH_TEST_FRAMES="$p/frames" \
  cargo test --frozen --offline --bin astral-explorers inspect_lunar_writer -- --nocapture --test-threads=1)
bash "$l/replay.sh" "$x" "$p/frames" "$p/metal"
export SDL_VIDEODRIVER=offscreen VK_DRIVER_FILES=/usr/local/share/vulkan/icd.d/MoltenVK_icd.json
cargo build --offline --frozen --features vulkan --bin astral-explorers
bash "$l/replay.sh" "$p/build/debug/astral-explorers" "$p/frames" "$p/vulkan"
cargo test --offline --frozen --no-default-features --features server --test headless_server -- --ignored --test-threads=1
```

For the extra picker and hidden views set `ASTRAL_EXPLORERS_UI_SCALE` to
70 and 120 and choose separate paths. For the [warp checks](../strike/warp/)
use a fresh checkout with an empty `target/warp-check`. Run
`cargo test --offline --frozen --features vulkan --bin astral-explorers capture_million_warp -- --ignored --test-threads=1`
for each combination of `ASTRAL_WARP_CAPTURE=pilot|map|station` and
`ASTRAL_WARP_SCALE=70|120`. The local [hashes](frames.sha256) use the
original output names relative to the retained target.
