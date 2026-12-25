# Large held-part editor work

**Done** · Reuse the resident neutral hardware arrays when exactly one
loose stock civilian member moves at the same physical slot and keeps the
same mesh span lengths.

## Profile and optimization

Exact source base `78f4dda4d6e8ba8881cfa1ea470e674d99c5c039`.
The previous per-slot neutral mesh cache regenerates only changed members
but still copies every unchanged vertex and index span, and it intentionally
does not retain a second full mesh when capacity exceeds 32 MiB. The actual
editor callback showed a remaining sharp cost for large free-held assemblies.
Three exploratory GNU gprofng 1 ms profiles were taken through
`civilian_large_held_frames` on CPU 3:

- 50-part VAB: 28 ms sampled CPU; `vehicle::generate` 53.57% inclusive.
- 194-part VAB: 271 ms sampled; `vehicle::generate` 92.62% inclusive, with
  71.96% self attributed to the libc memory path within the generation work.
- 514-part VAB: 1,033 ms sampled; `vehicle::generate` 92.26% inclusive,
  predominantly stock tank mesh strips/faces and their trigonometry.

The new path retains small neutral-member span metadata even when the
resident mesh is too large for a second copy. When exactly one changed
member is a loose stock civilian part at the same physical slot and logical
identity, it builds that member independently through the ordinary neutral
mesh builder. If its two span lengths agree, it overwrites those vertices
and rebases only those indices and physical slot tags in the existing
packet. All other vertex and index bytes, their order, and attached-member
prefix records remain intact. The patch truncates the old ordinary brace/deck suffix and the regular
caller regenerates it from the updated hardware. No shape is
approximated or translated in already-rounded world coordinates. The
scratch allocation is limited to 2 MiB of vertex/index capacity and the
oversized path retains at most 16,384 instance and span records each, with no
second large allocation.

The in-place path rejects multiple changes, attached-member motion,
slot/identity/length differences, deployment/import revision changes,
imported changed parts, and mixed non-civilian designs. All such cases
retain the existing neutral rebuild/retention logic; flight, damaged,
articulated and non-neutral meshes never enter this cache. Mesh revisions
and contiguous native render packet semantics are unchanged. This patch
does not reduce native GPU upload bandwidth.

## Paired release timing

```sh
cargo test --release --locked --no-run --bin astral-explorers
taskset -c 3 <release-test-binary> civilian_large_held_frames --ignored --nocapture --test-threads=1
ASTRAL_EDITOR_PERF_CASE=vab-512-held taskset -c 3 <release-test-binary> civilian_large_held_frames --ignored --nocapture --test-threads=1
python3 benchmarks/editor-held/compare.py base1.log opt1.log base2.log opt2.log base3.log opt3.log --raw held.csv.gz --ends held-end-states.csv
```

To reproduce the baseline, copy only the new
`civilian_large_held_frames` test from `src/editor/performance.rs` into
the exact base. It calls the existing actual `Game::render` diagnostic
without modifying the original eight scenarios. Each fresh process uses a
retained frame, thumbnail begin/finish, 120% UI scale and 1340×850 logical
viewport with test font advances. It selects a loose catalogue part, moves
it over the work area without committing and checks the original craft
bytes. The first 20 frames warm caches; 180 measured per scenario. Outputs
include scene-uniform bits, model/thumbnail revisions, hit counts, draw
counters and the frame digest. The independent mesh tests below check
every hardware vertex and index against fresh generation.

Five alternating fresh release process pairs, Linux x86-64 shared cloud VM,
Rust 1.95, pinned CPU 3 (other workers had distinct cores). Thread CPU is
the primary metric; table reports the median of run medians and
nearest-rank p95s. All process end counters and digests matched.

| Held interaction | Before p50/p95 ms | After p50/p95 ms | Median speedup |
|---|---:|---:|---:|
| Stock VAB (18 active parts, mixed design fallback) | 0.177 / 0.223 | 0.180 / 0.218 | 0.99× |
| VAB 50 active parts | 0.313 / 0.410 | 0.137 / 0.168 | 2.28× |
| VAB 194 active parts | 3.263 / 3.807 | 0.130 / 0.229 | 25.01× |
| Hangar 194 active parts | 2.120 / 3.189 | 0.103 / 0.173 | 20.65× |
| VAB 514 active parts | 12.648 / 21.124 | 0.255 / 0.299 | 49.54× |

The loose member is in addition to the active part count. These are warm
callback CPU figures, not a GPU or FPS result; a topology change or actual
placement may still need the original expensive mesh rebuild.

[Raw paired samples](samples.csv.gz) · [end states](end-states.csv).

### Ordinary editor controls

The original eight-case diagnostic ran in five additional alternating
paired processes with exact callback digests. Stock picking, catalogue
hover and the 194-part VAB/514-part VAB picking medians were essentially
unchanged in that mixed series; stock idle and 194-part hangar picking
medians showed shared-VM variation. Seven further single-case paired runs
gave stock idle 0.05778→0.05782 ms, hangar 194-part picking
0.06458→0.08502 ms and VAB 514-part picking 0.09403→0.12175 ms when taking
the separate median-of-run-medians. The **paired median ratio** within each
individual timed pair was 0.997×, 1.004× and 1.051× respectively
(optimized / baseline; individual CPU regimes varied). The 514-part
median difference is not explained by these timings; its p95 in the
dedicated pairs was 0.186→0.162 ms. No stationary-picking improvement is
claimed, nor is equal timing promised. The new patch routine runs only
when the neutral hardware is rebuilt.

[Mixed controls](control-samples.csv.gz) ·
[stock idle](control-vab-stock-idle.csv.gz) ·
[hangar pick](control-hangar-192-pick.csv.gz) ·
[VAB large pick](control-vab-512-pick.csv.gz).

## Exact mesh regression checks

The existing neutral-span oracle passes unchanged. New tests compare all
f32 position/normal bits, colors, logical/physical tags and triangle indices
with fresh mesh generation through a moving stock floating part at a
nonzero slot, rotation, previous mesh suffix truncation, attached/multiple
member changes and import-revision fallback. They require stable vertex
and index allocation addresses on the in-place path. The oversized test
uses a 514-part tank layout plus loose member, confirms the resident mesh
exceeds the old 32 MiB limit, checks the old alternate allocations remain
empty, requires bounded metadata/scratch and exact fresh mesh equality.

The complete final desktop release suite reported **332 passed, 20 ignored,
one failed**. In both the exact baseline test executable and optimized
executable, an isolated rerun of
`mission::instruments::trajectory::tests::countdowns_use_reachable_events_and_recompute_during_ascent`
fails the same pre-existing assertion at `src/instruments/trajectory.rs:485`
(missing "LUNE ENTRY"). No trajectory or physics code or test was changed.
All three assembly mesh tests and both actual editor diagnostics passed.
Formatting and diff checks passed.

### Native rendering qualification

Linux SDL offscreen with software Vulkan, 4× MSAA, 120% UI scale. Five stock
production CLI capture pairs (VAB, hangar, strut preview, Helio hover at 1.5 s,
and deployed/blocked gear preview) produced byte-identical baseline and
optimized KFR and PNG files. Each optimized KFR replayed in a fresh
process with the same PNG bytes. Reproduce:

```sh
ASTRAL_EXPLORERS_UI_SCALE=120 ASTRAL_EXPLORERS_RECORD_FRAME=bay.kfr \
  astral-explorers --capture bay.png bay
astral-explorers --replay-frame bay.kfr replay.png
cmp bay.png replay.png
# Repeat with hangar, bay --struts, bay --find Helio --hover-preview 82 150 1.5,
# and bay --blocked-legs 2.4.
```

[Native capture SHA-256 values](native-sha256.txt). The stock captures
qualify the production rendering stack; CLI capture does not drive a
native held pointer motion. The held interaction itself is exercised in
the real callback benchmark and exact fresh-mesh comparisons. Native
macOS/Windows, discrete GPU upload/presentation timing, physical display
and real imported assets are not qualified.
