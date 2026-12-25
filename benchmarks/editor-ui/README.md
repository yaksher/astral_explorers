# Editor UI callback CPU pass

**Done** · Profile civilian VAB and plane-hangar UI callbacks, retain exact
circle/corner directions and batch quad-coordinate arithmetic without
changing the emitted packet. Separate evidence from the previously
delivered catalogue-phase pass avoids overlapping its tracker entry.

## Profiling

Exact source base `7d134d178a5d4d0072a1f4008733628ed7d35daa`.
The opt-in diagnostic exercises the production `Game::render` callback with
retained frame data, including ordinary thumbnail begin/finish. Six
representative scenarios: stock VAB and hangar idle, a 48-separator stage
rack scrolled in both directions, a 514-part tank stack with the wet center
of mass marker enabled, an active 98-part stack plus at least 96 parked members,
and a stock "tank" catalogue filter. No animated tile, physics step,
imported assets or GPU submission is included.

At 120% UI scale the baseline six 6000-frame GNU gprofng profiles sampled
the following CPU time; percentages are sampled exclusive CPU.

| Scenario | Sampled CPU ms | Canvas::quad | Canvas::arc | Canvas::rounded |
|---|---:|---:|---:|---:|
| Stock VAB | 93 | 35.48% | 4.30% | 2.15% |
| Stock hangar | 76 | 26.32% | 6.58% | 3.95% |
| Stage rack | 112 | 35.71% | 1.79% | 2.68% |
| Mass marker | 217 | 31.80% | 4.61% | not in leading samples |
| Parked assembly | 121 | 24.79% | 1.65% | 1.65% |
| Filtered catalogue | 91 | 35.16% | 8.79% | not in leading samples |

The profiles motivated work on the generic drawing primitives, not a
change to any craft, load or physics semantics. Full-circle drawing lazily
retains the original sampled sine/cosine pairs for each segment count
6…200 (160,680 bytes maximum direction storage plus fixed metadata).
Rounded corners reuse five exact invariant directions. The quad path
groups four X/Y coordinates with the existing arithmetic and unchanged
triangle order. On this x86-64 compiler its machine code is still similar
to the original per-point packed arithmetic; no isolated quad gain is
claimed. No unsafe code, approximation, altered primitive tessellation or
native packet format change is used.

## Reproduction and result

```sh
cargo test --release --locked --no-run --bin astral-explorers
taskset -c 3 <release-test-binary> civilian_editor_ui_frames --ignored --nocapture --test-threads=1
ASTRAL_EDITOR_UI_CASE=vab-stock ASTRAL_EDITOR_UI_PROFILE=1 \
  taskset -c 3 gprofng collect app -p 1 -o stock.er <release-test-binary> \
  civilian_editor_ui_frames --ignored --nocapture --test-threads=1
gprofng display text -functions stock.er
python3 benchmarks/editor-ui/compare.py base1.log opt1.log base2.log opt2.log base3.log opt3.log --raw ui.csv.gz --ends end-states.csv
```

Profile mode disables hashing/printing the per-frame samples and runs 6000
frames after 24 warmup frames. Timing mode runs 360 measured frames after
24 warmup frames. Outside the measured interval it hashes the complete UI
vertex bit patterns, text fields/content, thumbnail draw records,
scene uniforms and mesh/thumbnail revisions. The craft is required to stay
unchanged. For a baseline build copy only the new `src/editor/ui_performance.rs`
test module and add its registration to `src/editor.rs`. All other baseline
source is unmodified.

Linux x86-64 cloud VM, Rust 1.95 release, 1340×850 at 120% UI scale,
five fresh alternating process pairs pinned to CPU 3; the desktop CLI
build ran on CPU 2, other sprint workers were assigned distinct cores.
Numbers are medians of the five run medians and nearest-rank p95s of the
current-thread CPU times. All ten processes produced identical end digests
and vertex counts for every case.

| Scenario | Baseline p50/p95 µs | Optimized p50/p95 µs | Median change |
|---|---:|---:|---:|
| Stock VAB | 44.38 / 82.17 | 45.62 / 82.59 | +1.24 µs |
| Stock hangar | 34.05 / 58.06 | 31.67 / 60.56 | −2.38 µs |
| Stage rack scroll | 47.00 / 86.08 | 43.69 / 67.92 | −3.31 µs |
| Mass marker | 94.12 / 146.45 | 90.61 / 158.54 | −3.51 µs |
| Parked assembly | 45.06 / 70.50 | 42.23 / 67.22 | −2.83 µs |
| Filtered catalogue | 41.18 / 65.26 | 37.76 / 55.66 | −3.42 µs |

Most cases have modest 4–8% median reductions, and the stock VAB is
effectively neutral/noisy. Some tails increased, notably the mass-marker
case; these small shared-VM measurements do not establish an overall
frame-rate speedup. The largest absolute measured median saving is 3.51
microseconds. No end-to-end FPS, native GPU, glyph expansion or presentation
claim is made.

[Raw samples](samples.csv.gz) · [exact end states](end-states.csv).

## Regression and production capture checks

Both direct primitive oracles passed: the quad compares every vertex bit
with the former scalar transform for different canvas scales, rotated
transforms, signed-zero and very small/large finite coordinates; the ring
compares output against the original arc implementation across all segment
counts, including clamps; rounded corners compare the former direct
trigonometry and triangle order.

The complete release desktop test executable reported 328 passed, 18
ignored and one failed. The failure is pre-existing at the stated base:
`mission::instruments::trajectory::tests::countdowns_use_reachable_events_and_recompute_during_ascent`
asserts that a transfer view contains "LUNE ENTRY" at
`src/instruments/trajectory.rs:485`. Running that test in isolation on both
the exact baseline (with diagnostic only) and the optimized executable
reproduced the same assertion. No change or relaxation was made to that
test or trajectory code. The new primitive tests and all six UI diagnostic
cases passed. Formatting and diff checks passed.

Linux SDL offscreen/software Vulkan, 4× MSAA and 120% UI scale: the
production CLI recorded stock VAB, hangar, filtered catalogue, strut preview
and space center. All five baseline-versus-optimized KFR packets and PNGs
were byte-identical. Replaying each optimized KFR using a fresh optimized
CLI process produced the same PNG bytes. To reproduce:

```sh
ASTRAL_EXPLORERS_UI_SCALE=120 ASTRAL_EXPLORERS_RECORD_FRAME=bay.kfr \
  astral-explorers --capture bay.png bay
astral-explorers --replay-frame bay.kfr replay.png
cmp bay.png replay.png
# Repeat with hangar, bay --find Tank, bay --struts and center.
```

[Native capture SHA-256 values](native-sha256.txt). These stock captures
verify the actual native rendering entry point and packet fidelity, not
real-display cadence. Native Mac/Windows, discrete GPUs, physical pointer
input and owner-installed assets are not qualified.
