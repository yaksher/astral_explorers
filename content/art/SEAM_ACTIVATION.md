# Checking fitted seams in the assembly editor

Build the desktop executable and capture the same three-piece stack with
different artwork metadata. The check uses temporary copies of the stock
manifest and leaves the installed artwork alone.

```sh
cargo build --frozen --bin astral-explorers
python3 -B tools/test_visual_seam_route.py target/debug/astral-explorers --out target/seam-check
```

On a Mac, repeat after building with `--features vulkan` and selecting the
[MoltenVK driver](../../native/vulkan/README.md#test-on-macos-with-moltenvk).
Use a separate output directory for each run. The script follows the
native sample count. Use `--frames N` for 2–36,000 render repetitions
per replay and per Vulkan capture. The default is five. Both native
paths compare repeated readbacks exactly. Repeating two processes
together helps expose the [intermittent MoltenVK difference](../../tracker/04.md#repeatable-hull-filtering-on-moltenvk).

```sh
bin=target/debug/astral-explorers
for n in 1 4; do
  ASTRAL_EXPLORERS_VULKAN_MSAA=$n python3 -B tools/test_visual_seam_route.py "$bin" \
    --out "target/seam-$n" --frames 30 || exit 1
done
export ASTRAL_EXPLORERS_VULKAN_MSAA=1 ASTRAL_EXPLORERS_VERIFY_REPLAY=120
for run in $(seq 1 10); do
  "$bin" --replay-frame target/seam-1/chain-off.kfr target/rounded.png &
  pid=$!
  "$bin" --replay-frame target/seam-1/chain-on.kfr target/joined.png || exit 1
  wait "$pid" || exit 1
  cmp target/rounded.png target/seam-1/chain-off.png || exit 1
  cmp target/joined.png target/seam-1/chain-on.png || exit 1
done
```

The [current renderer](../../src/assembly_art.rs) checks neighboring fitted
ends when both meshes fit the draw budget. Eligible artwork uses
`assembly = true` in [visuals.toml](visuals.toml) and valid adjacent
`seams.json` files. The [profile guide](SEAM_MORPH.md#fitted-reversible-joins-in-the-editor-and-flight)
also covers adapters, motor faces and one-ended parts.

The [native check](../../tools/test_visual_seam_route.py) places an Electron
barrel above and below a Falcon barrel, all set to 1.2 m diameter. With
empty runs each bevel stays rounded. Enabling the authored runs must
change the image and only the cosmetic positions and normals on all
three slots. The remaining frame batches must match byte for byte.
The check replays both the rounded and joined frames and compares each
PNG with its own capture. It rejects stale, missing or empty artifacts.

An unequal cabin diameter, a gap and a single barrel each keep the
entire original frame and image. Missing and malformed metadata must
give the same rounded result as empty runs. Without the mesh, the
procedural fallback must match the result with no art mapping.

## Earlier Dot experiment

![Linux editor comparison of matched, mismatched and separated rims](seam-activation-evidence/neutral-editor-crops.png)

The comparison and logs here came from revision `71151d2` on Linux
llvmpipe with SDL 3.4.22. That revision matched mutually unique circles
across a set of decorative spans using spatial bins. Its three opt-in
entries and frame format predate the current catalogue. The original
[desktop tests](seam-activation-evidence/desktop-tests.log),
[array check](seam-activation-evidence/array-test.log),
[sidecar checks](seam-activation-evidence/sidecar-tests.log),
[headless dependencies](seam-activation-evidence/headless-deps.log),
[captures](seam-activation-evidence/native-gate.log),
[validation output](seam-activation-evidence/native-messages.log) and
[file hashes](seam-activation-evidence/native-hashes.log) describe that build.

The experimental [circle matcher](../../tools/visual_seams.rs) remains
available for standalone comparisons. It rejects ambiguous or crowded
endpoints. The [benchmark](../../tools/bench_visual_seams.rs) alternates
touching and separated columns and checks for allocations after warmup.
The [Linux measurements](seam-activation-evidence/matcher-bench.log)
cover this matcher alone, across 2, 16, 128 and 1,024 spans.

```sh
mkdir -p target/art-seam
rustc --edition 2024 --test tools/visual_seams.rs -o target/art-seam/tests
target/art-seam/tests
rustc --edition 2024 -O tools/bench_visual_seams.rs -o target/art-seam/bench-matcher
target/art-seam/bench-matcher
```
