# Exact editor height-ruler redraw CPU pass

**Done** · Profile and retain the exact visible metre-ruler redraw for
unchanged normal workbench cameras and dimensions. No craft simulation,
mesh generation, interaction, primitive tessellation or packet change.

Base `73306bb8b927fd2359759f7c957efd6354c3c978` (seventh editor tip).

## Preliminary profile

The earlier real `civilian_static_assembly_frames` large-mass call tree
(`gprofng display text -calltree` on the sixth-pass saved experiment)
sampled 151 ms total, including 77 ms in `Editor::in_bay` and 33 ms
(21.85% of all samples) directly in its `Canvas::quad` calls. The large
normal committed view's direct repeated quad emission is the metre
ruler, which projects each metre and draws its two lines every frame;
separate marker/assembly/catalogue/placement calls had their own sampled
subtrees. This motivates an independent ruler-only experiment after the
seventh pass, not a claim that ruler changes will improve any other
rendering path.

The ruler keeps the former projection and line order exactly. One
bounded span (up to 4,096 tick positions plus endpoints and plate) is
retained only for a 64–4,096m ruler with two identical consecutive keys.
The key includes all camera projection input bits, work area and stack
size bits, canvas transform and scale, and building orientation. A
changed key redraws the original geometry and never copies a new cached
span on the first changed frame; small and oversized craft bypass and
clear the retained span. Text remains freshly laid out with the same
label position and formatting.

The same call tree on the **exact seventh** ordinary release binary
(after primitive retention) was reproduced at pinned CPU 3:
`ASTRAL_EDITOR_STATIC_CASE=large-mass ASTRAL_EDITOR_STATIC_PROFILE=1`
with 3,000 real warmed callback iterations and the original diagnostic.
36 of 210 sampled ms (17.14%, including a substantial initial mesh
build) remained directly in `Canvas::quad` below `Editor::in_bay`.
[Seventh-base call tree](seventh-calltree.txt) ·
[earlier corroborating call tree](prior-calltree.txt).

## Reproduction and paired results

Use the existing seventh-tip ordinary release test binary for the base,
and the same build flags for this branch. Both diagnostics drive real
`Game::render`, warm 24 callbacks, and measure 360 callback CPU/wall
samples per scenario with identical work. Run with no other heavy
build/timing work, pinned CPU 3 on this Linux x86-64 VM, UI scale 120%:

```sh
cargo test --release --locked --no-run --bin astral-explorers
taskset -c 3 <binary> civilian_static_assembly_frames --ignored --nocapture --test-threads=1
taskset -c 3 <binary> civilian_editor_ui_frames --ignored --nocapture --test-threads=1
python3 benchmarks/editor-static/compare.py base1.log opt1.log base2.log opt2.log base3.log opt3.log --raw static-samples.csv.gz --ends static-ends.csv
python3 benchmarks/editor-ui/compare.py base1.log opt1.log base2.log opt2.log base3.log opt3.log --raw ui-samples.csv.gz --ends ui-ends.csv
```

Five paired processes per diagnostic, alternating launch order each
pair. All frame/output/work digests and final static hull digests matched
exactly across every pair. Current-thread CPU median of run medians and
nearest-rank p95s, µs:

| Static scenario | Base p50/p95 | Candidate p50/p95 | Speedup |
|---|---:|---:|---:|
| Stock | 36.27 / 50.77 | 36.75 / 65.35 | 0.99× |
| Hangar stock | 26.88 / 45.40 | 27.15 / 50.43 | 0.99× |
| Small parked | 26.62 / 35.12 | 26.76 / 40.79 | 0.99× |
| Large parked (514+513) | 80.81 / 129.09 | 51.83 / 104.08 | 1.56× |
| Same stack, camera orbit | 82.40 / 150.54 | 80.51 / 137.39 | 1.02× |
| 512 separate pieces | 37.50 / 61.86 | 37.80 / 55.91 | 0.99× |
| Braced parked (194+193) | 48.42 / 69.66 | 37.46 / 53.42 | 1.29× |
| Large mass marker (1026 active) | 142.10 / 174.48 | 83.99 / 128.35 | 1.69× |

| Editor UI scenario | Base p50/p95 | Candidate p50/p95 | Speedup |
|---|---:|---:|---:|
| Stock VAB | 36.30 / 52.30 | 36.40 / 52.39 | 1.00× |
| Stock hangar | 26.76 / 35.72 | 27.07 / 39.56 | 0.99× |
| Stage rack | 38.11 / 52.08 | 35.06 / 54.11 | 1.09× |
| Mass marker (514 active) | 84.35 / 134.07 | 55.04 / 73.12 | 1.53× |
| Parked assembly (98+96) | 36.30 / 57.83 | 30.29 / 45.71 | 1.20× |
| Filtered catalogue | 31.76 / 46.26 | 31.87 / 48.27 | 1.00× |

Large idle craft with a visible ruler save 11–58 µs of callback CPU;
stock/small controls remain effectively unchanged, and the continuous
camera-orbit control is also effectively unchanged. Several small-case
p95s varied; no improved small-case tail is claimed. These are warmed
callback timings, not GPU/render presentation or cold startup. The first
unseen key always takes the old path and the direct oracle verifies that
first redraw and second (one-time retained-span copy) are exact. The
second redraw can pay that one bounded copy; its cold latency is not
separately quantified by these measurements.

[Static raw timings](static-samples.csv.gz) · [static end states](static-ends.csv)
· [UI raw timings](ui-samples.csv.gz) · [UI end states](ui-ends.csv).

The release direct ruler regression passed, comparing complete fresh
vertex bits, text/placement and build counts through both building
orientations, camera changes, scales, transforms, working area and
stack dimension changes. Small-craft bypass clears the retained layout.

Full ordinary release desktop suite: 345 passed, 26 ignored, one
baseline-reproduced `countdowns_use_reachable_events_and_recompute_during_ascent`
failure (`trajectory.rs:485`, missing `LUNE ENTRY`). The exact seventh
baseline already had the identical failure; no simulation change.

Native Linux SDL offscreen/software Vulkan, 120% UI scale: stock VAB,
hangar, struts and welds production CLI captures matched seventh-tip KFR
and PNG bytes, and candidate replay PNGs matched. The new ignored
`civilian_ruler_native_capture` test warms the real native callback twice
before a third capture, so the retained path is used. With a 514-member
stock craft, running with `ASTRAL_EDITOR_RULER_FRESH=1` and unset gave
byte-identical 56 MiB KFRs and PNGs in **both** VAB and hangar (set
`ASTRAL_EDITOR_RULER_HANGAR=1` for the latter). The cached test requires
one successful retained build and a ready cache; production CLI replay
of both cached KFRs reproduced their PNGs. [Native hashes](native-sha256.txt).

No macOS/Windows, discrete GPU or physical display/input timing was
qualified here.
