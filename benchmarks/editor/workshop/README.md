# Assembly room checks

The [workshop tests](../../../src/editor/workshop_tests.rs) feed desktop mouse and keyboard events to `Game::render`. Each case starts with a decoded design. The camera changes, searches, tool choices, picks, edits and undo run through the same frame callback as play. A fresh game opens for each room and case. The two rooms use the same 1340 × 850 viewport at 120% UI scale.

## Reproduce

Use a clean linked checkout on a Mac with Metal. The [native diagnostic patch](native.patch) exposes the same test sequences to the main thread for offscreen rendering. It uses the native font atlas. Running Metal directly in a Rust test worker fails the host's main-thread check. The diagnostic switch only exists in the patched build.

From the checkout root, set up fresh output and isolated settings. As in [AGENTS.md](../../../AGENTS.md), all compilation uses the primary Cargo target. The first build uses the ordinary test configuration. Only the second enables the diagnostic entry point. Run both command blocks in the same shell.

```sh
set -eu
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
mkdir -p dist
export OUT="$(mktemp -d "$PWD/dist/workshop.XXXXXX")"
mkdir -p "$OUT/home" "$OUT/xdg" "$OUT/tmp" "$OUT/images"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export HOME="$OUT/home" TMPDIR="$OUT/tmp/" XDG_DATA_HOME="$OUT/xdg"
export XDG_CACHE_HOME="$OUT/xdg/cache" XDG_CONFIG_HOME="$OUT/xdg/config"
export CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_PROFILE_TEST_DEBUG=0
export RUSTC_WRAPPER= RUST_MIN_STACK=16777216
export PATCH=benchmarks/editor/workshop/native.patch
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" /bin/sh -ec '
    git apply --check "$PATCH"
    git apply "$PATCH"
    trap "git apply -R \"\$PATCH\"" EXIT
    touch build.rs src/lib.rs src/main.rs src/editor/workshop_tests.rs native/host.m native/audio.m
    cargo test --locked --offline --lib --bin astral-explorers --no-run \
        --message-format=json-render-diagnostics > "$OUT/tests.json"
    cargo build --locked --offline --profile test --features civilian-profile --bin astral-explorers \
        --message-format=json-render-diagnostics > "$OUT/native.json"
    python3 -B - <<"PY"
import json, os, pathlib, shutil
here = pathlib.Path.cwd()
dest = pathlib.Path(os.environ["OUT"])
copied = []
for log in ["tests", "native"]:
    for item in map(json.loads, (dest / (log + ".json")).read_text().splitlines()):
        if item.get("executable"):
            path = pathlib.Path(item["executable"])
            assert not item["fresh"] and path.is_relative_to(os.environ["CARGO_TARGET_DIR"])
            assert pathlib.Path(item["target"]["src_path"]).is_relative_to(here)
            tag = "native" if log == "native" else item["target"]["kind"][0]
            shutil.copy2(path, dest / tag)
            copied.append(tag)
assert sorted(copied) == ["bin", "lib", "native"]
PY
'
```

Run the focused tests from their pinned executables and capture each view in a separate process.

```sh
for test in lib bin; do
    "$OUT/$test" workshop_tests:: strut custom_cones tip_and_base needle_matches \
        nose_stations templates_fill tank_template_selects lifted_nodes welded_ring \
        blocked_ring parked_parent ctrl_is_sampled a_blocked_joint option_bypasses \
        grouped_picker branch_delete pickup_defaults bevels_follow flush_fit_ \
        adapter_bevels fitted_tank wing_sliders nose_and_frame inline_fit_and_quarter \
        missed_ctrl_insert inline_sizing surface_rail_and_side option_click_carries \
        --test-threads=1 > "$OUT/$test.log"
done
for room in bay hangar; do
    for view in stock diameters matched tanks base structural preview removal wings linked weld blocked cones; do
        "$OUT/native" --capture-workshop "$room" "$view" "$OUT/images/$room-$view.png"
    done
done
(cd "$OUT/images" && shasum -a 256 *.png > SHA256SUMS)
```

The [task log](../../../tracker/31.md#assembly-room-input-and-metal-review) records the results, limits and retained evidence.
