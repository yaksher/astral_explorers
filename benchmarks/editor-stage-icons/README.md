# Retained static stage-tile artwork

**Done** · Exact ninth editor base
`78d3cf9a9a622ccc76909c714f7b57cb9aca16e9`.

The prior actual rotation-hover call tree sampled 10/77 ms (12.99%) in
`Editor::stages`, 8 ms (10.39%) in `model::icon`, mostly in legacy
fixed vector art. This is stage UI artwork only; no stage action,
selection, scrolling, drag, control or simulation change.

Retain at most 64 direct-mapped exact fixed visible tile spans, each
at most 2,048 vertices, keyed by immutable part handle and all layout
and canvas float input bits. Collisions and larger icons use the same
fresh artwork and only eligible spans are retained. On hits the
original identity transform reset is preserved. Imported thumbnail
paths, catalogue previews, non-civilian model classes and the moving
stage drag/cursor icon stay on the original path. Maximum retained
vertex payload 1.5 MiB plus fixed keys and allocation metadata.

Compare the existing exact ninth ordinary release executable and the
ordinary release candidate using the existing `civilian_editor_ui_frames`
diagnostic (stock VAB/hangar, stage rack scrolling, and other controls),
plus the ninth `civilian_gizmo_frames` in its normal retained mode (no
force-fresh gizmo flag). Each case still uses real Game::render and
hashes complete UI packet/work. Native warmed stage icon capture fixture
compares fresh/cached in both buildings.

## Reproduction and paired results

Linux x86-64 Rust 1.95 ordinary release test binary, 1340×850 at 120%
UI scale, CPU 3 pinned, no concurrent heavy build/timing. Use the exact
ninth release test binary for baseline, and identical build arguments
for this branch:

```sh
cargo test --release --locked --no-run --bin astral-explorers
taskset -c 3 <binary> civilian_editor_ui_frames --ignored --nocapture --test-threads=1
taskset -c 3 <binary> civilian_gizmo_frames --ignored --nocapture --test-threads=1
python3 benchmarks/editor-ui/compare.py base1.log opt1.log base2.log opt2.log base3.log opt3.log --raw ui-samples.csv.gz --ends ui-ends.csv
python3 benchmarks/editor-gizmo/compare.py base1.log opt1.log base2.log opt2.log base3.log opt3.log --raw gizmo-samples.csv.gz --ends gizmo-ends.csv
```

Five fresh paired processes for each diagnostic, reversing execution
order on alternating pairs, 24 warm and 360 measured frames per case.
Every full UI digest and work count matched exactly (including live
hover/drag-tool and moving-camera interactions). Median of run medians
and nearest-rank p95s of current-thread CPU, µs:

| Editor UI | Base p50/p95 | Candidate p50/p95 | Speedup |
|---|---:|---:|---:|
| Stock VAB | 36.42 / 54.06 | 27.91 / 39.50 | 1.31× |
| Stock hangar | 26.85 / 42.14 | 25.46 / 38.56 | 1.05× |
| Stage rack scroll | 35.02 / 55.97 | 31.62 / 52.67 | 1.11× |
| Mass marker | 55.14 / 86.50 | 53.74 / 81.22 | 1.03× |
| Parked assembly | 30.47 / 53.16 | 29.04 / 39.98 | 1.05× |
| Filtered catalogue | 32.10 / 51.72 | 23.78 / 31.92 | 1.35× |

| Selected-gizmo control | Base p50/p95 | Candidate p50/p95 | Speedup |
|---|---:|---:|---:|
| Stock, no tool | 36.44 / 52.93 | 28.40 / 47.58 | 1.28× |
| VAB rotate idle | 41.44 / 62.40 | 32.15 / 49.35 | 1.29× |
| VAB rotate hover | 41.87 / 67.52 | 32.33 / 52.04 | 1.30× |
| Hangar rotate hover | 39.64 / 56.22 | 29.76 / 45.37 | 1.33× |
| VAB translate hover | 40.29 / 71.34 | 30.99 / 57.01 | 1.30× |
| VAB rotate orbit | 93.15 / 167.25 | 82.75 / 107.70 | 1.13× |

Stock VAB saved 8.51 µs, with all five individual ratios 1.296–1.323;
filtered/selected VAB cases save roughly 8–10 µs. Hangar stock and
large assembly controls are smaller/noisier; their gain should not be
extrapolated. The stage-scroll saving is 3.40 µs median with noisier
individual pairs. Moving-camera controls still save time, since tile
geometry remains constant while the camera moves. No graphics GPU,
whole-FPS, cold-load or physical display latency claim.

[UI samples](ui-samples.csv.gz) · [UI end states](ui-ends.csv) ·
[gizmo samples](gizmo-samples.csv.gz) · [gizmo end states](gizmo-ends.csv).

The exact all-eligible-part ordinary release oracle passed across both
stage tile sizes, position/scale/transform changes, signed zeros,
collisions and repeated hits. All ordered vertex bits, thumbnail-draw
count and original final transform matched; larger moving-size icon
bypass also matched. The bounded cap is checked directly.

Full ordinary release desktop suite: 347 passed, 29 ignored and one
baseline-reproduced `countdowns_use_reachable_events_and_recompute_during_ascent`
failure (`trajectory.rs:485`, missing `LUNE ENTRY`), identical to ninth.
No trajectory or simulation code changed.

Linux SDL offscreen/software Vulkan at 120% UI scale: stock VAB, hangar,
struts and welds production CLI captures matched ninth KFR/PNG bytes.
Each candidate frame replayed in a new production process to the same
PNG. The new `civilian_stage_icons_native_capture` test warms the real
native editor callback twice and requires an actual tile cache hit in
the subsequent captured callback. Forced fresh versus cached native
KFR and PNG matched exactly in both VAB and hangar, with exact production
replay PNGs. Set `ASTRAL_EDITOR_STAGE_CAPTURE=path.png`,
`ASTRAL_EDITOR_STAGE_FRESH=1` for original path and unset for cache,
`ASTRAL_EDITOR_STAGE_HANGAR=1` for hangar. [Native hashes](native-sha256.txt).
No physical display/input, discrete GPU, macOS or Windows qualification.
