set -euo pipefail
target=$1
lunar=$2
strike=$3
old=$lunar/../31-lunar-app
# The original capture driver checks eight Strike reference frames, clocks,
# and save files and exercises both Moon save generations and negative cases.
sed 's@env=env, timeout=150,@env=dict(env, ASTRAL_STOCK_PARTS=str(Path("content/parts.toml").resolve())), cwd="/private/tmp", timeout=150,@' \
  benchmarks/encounters/lunar/capture.py > "$target/replay.py"
python3 -B "$target/replay.py" "$target/cargo/release/astral-explorers" "$lunar/run1" "$strike" "$target/saves"
