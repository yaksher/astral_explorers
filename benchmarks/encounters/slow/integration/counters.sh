set -euo pipefail
target=$1
r=$target/cargo/release
mkdir "$target/driver" "$target/driver/common"
sed 's/let start = Instant::now();/\/\/ Clock disabled in this diagnostic./;s/let ms = start.elapsed().as_secs_f64() \* 1000.;/let ms = 0.0_f64;/' examples/saturn_crash.rs > "$target/driver/counters.rs"
cp examples/common/crash_trace.rs "$target/driver/common/"
args=()
for dir in "$r"/build/*/*/out;do args+=(-L "dependency=$dir");done
libs=("$r"/build/astral-explorers/*/out/libastral_explorers-*.rlib)
bincode=("$r"/build/bincode/*/out/libbincode-*.rlib)
test "${#libs[@]}" = 1
test "${#bincode[@]}" = 1
rustc --edition=2024 -O -C lto=thin -C codegen-units=1 "${args[@]}" \
  --extern "astral_explorers=${libs[0]}" --extern "bincode=${bincode[0]}" "$target/driver/counters.rs" -o "$target/counters"
