# Source at the repository root, before any compilation or run.
set -eu
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export D="$PWD/dist/23-crash-slices" P="$PWD/benchmarks/encounters/slices"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
mkdir -p "$D/home" "$D/xdg" "$D/scratch" "$D/bin"
printf '*\n' > "$D/.gitignore"
export HOME="$D/home" TMPDIR="$D/scratch/" CFFIXED_USER_HOME="$D/home"
export XDG_DATA_HOME="$D/xdg" XDG_CONFIG_HOME="$D/xdg" XDG_CACHE_HOME="$D/xdg"
export ASTRAL_STOCK_PARTS="$PWD/content/parts.toml" ASTRAL_KSP_PARTS=''
# No sccache daemon or socket in the isolated scratch directory.
export RUSTC_WRAPPER=""
