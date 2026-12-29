# Shore padding during the two Saturn V impacts

**Reject the manual-only invalidation change.** Unchanged grids account for 36 of
97 builds on the 500 m/s frame 32 and 46 of 129 on frame 33. Reusing them also
frees streaming slots. Four frames then expose level 21 when the stock renderer
stops at level 20, changing the ordered frame packets. Keep the stock renderer.

This is an untimed CPU diagnostic on `3b68dffb29e2d50e5e9abf94077a278dd1422068`.
The [original profile](../../encounters/profile-lunar/README.md) identified
500 m/s frame 32 as a persistent slow frame. These counts apply to mesh work
**after** replay and publication. They establish neither a frame-time saving
nor a change in collision cost. No signed app, GPU, game asset or setting changed.

## Requested frames

Frame zero advances to tick 1. The displayed journal can lag the physical
journal during a flash. Counts below use the actual snapshot passed to
`Landscape::sync`. All these rows have the same ordered terrain leaves and
packet hashes in both arms.

| m/s | Frame | Physical / displayed edits | Stock builds | Shore evictions | Refilled | Share of builds | Trial builds | Drawn patches |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 500 | 32 | 30 / 17 | 97 | 36 | 36 | 37.11% | 61 | 1,194 |
| 500 | 33 | 42 / 28 | 129 | 46 | 46 | 35.66% | 83 | 1,215 |
| 250 | 0 | 1 / 1 | 60 | 4 | 4 | 6.67% | 56 | 1,062 |
| 250 | 45 | 15 / 14 | 70 | 2 | 2 | 2.86% | 68 | 1,166 |
| 250 | 47 | 15 / 14 | 0 | 0 | 0 | — | 0 | 1,166 |
| 250 | 101 | 191 / 191 | 76 | 44 | 44 | 57.89% | 32 | 1,388 |
| 250 | 102 | 202 / 202 | 45 | 25 | 25 | 55.56% | 20 | 1,388 |
| 250 | 169 | 826 / 826 | 127 | 76 | 76 | 59.84% | 51 | 1,499 |

**What if each retained grid still consumed its original slot?** On the two
500 m/s frames all 82 of 226 builds (36.28%) are candidates. Each was a
same-callback eviction and refill. Stock had 63 and 31 slots left even after
charging every build. Both arms admitted exactly the same 2,878 and 2,905
nodes in order. Interleaving the trial hits with its actual builds reproduces
the entire stock miss sequence. The saved counts by level 19 / 20 / 21 were
10 / 14 / 12 and 8 / 20 / 18. [Original ranks](charge.csv) are one-based.
This is conditional accounting from the recorded frames. A policy preserving
stock admission charges and cache lifetime has not been implemented or tested.

## First failure and extent

| m/s | Frame | Stock / trial builds | Admitted nodes | Visible patches | First changed leaf index |
|---:|---:|---:|---:|---:|---:|
| 500 | 37 | 160 / 125 | 2,962 / 2,991 | 1,218 / 1,278 | 609 |
| 500 | 38 | 160 / 149 | 3,002 / 3,062 | 1,252 / 1,330 | 612 |
| 500 | 39 | 160 / 113 | 3,045 / 3,067 | 1,253 / 1,334 | 612 |
| 250 | 98 | 160 / 98 | 3,131 / 3,136 | 1,298 / 1,388 | 607 |

In each failure the stock breadth-first sequence is an exact prefix of the
trial. With no slots left for the next missing level-21 grid, stock draws
the last complete level. The trial finishes refinement. At 500 frame 37 the
first changed leaf on Earth face 2 is (20, 524284, 524287) versus its child
(21, 1048568, 1048574). At 250 frame 98 it is (20, 524283, 524287) versus
(21, 1048566, 1048574). See [first extra admissions and both KFR hashes](failure.csv),
with zero-based indices. On 500 frame 40 the packets match again but the
interleaved build/hit sequence still differs. The first divergence disqualifies
each arm. Later counts describe the already collected streams only. Both final
frames match the earlier stock KFR hashes, so an endpoint-only test would miss
all four intermediate changes.

## Evictions and actual reuse

| m/s | Stock builds | Other edit evictions | Shore-only | Immediate refill | Later refill | Superseded | Refilled / stock | Trial builds | Trial hits |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 500 | 5,130 | 1,865 | 2,444 | 2,418 | 13 | 13 | 2,431 / 5,130 (47.39%) | 2,732 | 2,470 |
| 250 | 9,342 | 3,224 | 5,435 | 5,434 | 0 | 1 | 5,434 / 9,342 (58.17%) | 3,909 | 5,438 |

Totals exclude 30 held views per run (2,649 cold builds, then 13 whole-view
reuses). The stock denominator includes new admissions. A shore-only eviction
starts a pending entry keyed by body, face, level and both coordinates. Credit
it on the first actual stock generation only if no intervening relevant edit
or history eviction took precedence. While stock lacks the tile the reducer
checks that the trial has a live copy, observes true invalidations there and
requires a cold-checked hit by the time of stock refill. Trial admission can
run ahead. Repeated shore-only touches on the same still-pending trial copy
(6 and 5) cannot earn another hit. [Lifetime exceptions](life.csv) include
the 250 frame 70 eviction superseded at 128. No history trim or unresolved
entry occurred. Peak cache counts were 3,470 and 3,332 per arm, below 12,288.
After divergence trial hits and the difference of arm totals measure different
things from stock refills. For the common prefix before the first failures,
stock refills were 389 / 1,200 and 900 / 1,989.

## Observer and controls

- The [offline patch](observer.patch) intercepts the native capture before
  device creation. It computes real font advances, uses the stock timeline
  pilot view, 3456 × 2234 pixels, 1728 × 1117 points, 1/60 s input, pointer
  (−1, −1), four configured physics threads and no camera sweep. The game draws
  30 held tick-zero frames and 181 advancing frames per process. Step clocks
  are disabled and replaced by two zero fields. There is no presentation,
  upload, pixel comparison or new timing. Maps and unstreamed views were not
  exercised. The probe expects the streamed flight path.
- Only the trial decision in [grid invalidation](../../../src/landscape.rs)
  changes. Stock still uses [Changes::affects_grid](../../../src/terrain/edits.rs).
  Trial applies the same `extent + SHORE` arithmetic for positive-spacing Earth
  manual cuts on both journal tails. Other cuts retain their entire support,
  including 1.5-radius ejecta, round-ended trough distance, ghost halo and
  the original spacing cutoff. Manual cuts alone enter `manual_shores`.
  Grove invalidation, point queries, journal ordering, history, camera,
  quality and the 160-grid streaming algorithm stay in place.
- Each process checks 18 edit cases in both directions, including a real
  apron material change, rim, halo, spacing fade, trough middle and endpoint,
  mixed tails, removal and same-count replacement with a shared prefix.
  Each checks exact zero-spacing agreement too. For every excluded resident
  tile, regenerate independently from an empty scratch table before and after
  the edit. Compare all 121 positions and height/material/scar/biome samples
  by floating-point bits, including the ghost ring. Compare both fresh sets
  of 81 positions, normals, cover, material, scar and biome with the resident
  points. Check again on first trial admission of the retained patch.
  There were no sample failures.
- The two 394-byte [500](strike-500.kmr) and [250](strike-250.kmr) KMR inputs
  match the signed package's verification controls and the original profile
  by SHA-256. Each re-encoded identically. All 422 paired flight-state,
  physical journal and displayed journal digests matched. A suspended branch
  checkpoint at each held tick zero and ticks 33, 48, 103 and 181 reloaded
  and re-encoded byte-for-byte in each arm. All nonclock step fields and
  stock measured patch counts agree with [the original archive](../../encounters/profile-lunar/evidence.zip).
  Ordered frame payloads use SHA-256 of the complete KFR encoding in memory,
  plus counts, scenery/albedo/thumbnail revisions, capture flag and SHA-256
  of the light block. There are 418 matching pairs out of 422.

## Recheck the retained data

Run from the repository root with Python 3 and assertions enabled. The reducer
requires the exact observed rejection frames and fails on any unexpected result.

```sh
D=benchmarks/frame/shore-grid
python3 "$D/reduce.py" "$D/streams.tar.xz" target/shore/recheck
for table in frames failure charge life; do
    cmp "$D/$table.csv" "target/shore/recheck/$table.csv" || exit 1
done
```

[All frame rows](frames.csv) give physical/displayed counts, stock true edit
and shore-only evictions, canceled and pending entries, actual refills and
fraction of stock builds (empty at zero builds), both arms' builds, admissions,
level caps (255 means complete), emitted counts, maximum visible levels,
packet and interleaved demand equality, build histograms and residency.
[Streams](streams.tar.xz) contain checks, steps and full ordered events for
each process. `gen` is a newly generated grid, `admit` every accepted node
including residents, `hit` a retained grid's first use, `leaf` a visible tile.
Tile keys are body:face:level:x:y. Admission and leaf order matter.
Cache retain iteration order has no priority significance.

## Reproduce in a disposable checkout only

Use the pinned source and this benchmark directory. A sparse checkout with
`src native design tracker content examples benchmarks/air benchmarks/encounters/profile-lunar benchmarks/frame/shore-grid`
suffices. The observed setup was arm64 macOS 27.2.1 (26B131), rustc 1.101.0
(4fe83d837), cargo 1.101.0, Python 3.15.2. The instrumented executable SHA-256
was `ddef92531d3c7a90f0e723e67d391c84e9ac3797ae373afea9be793cf96b6d1b`.
The isolated checkout, binary, private build and logs used about 835 MiB.
Use a new run directory. The patch disables normal native rendering.

```sh
set -e
D=benchmarks/frame/shore-grid
git apply --check "$D/observer.patch"
git apply "$D/observer.patch"
RUSTC_WRAPPER= CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_PLAY_DEBUG=0 \
    cargo build --frozen --profile play --bin astral-explorers
mkdir -p target/shore
bash "$D/run.sh" "$D" target/shore/run1
python3 "$D/pack.py" target/shore/run1 target/shore/replay.tar.xz
python3 "$D/reduce.py" target/shore/replay.tar.xz target/shore/replay
for table in frames failure charge life; do
    cmp "$D/$table.csv" "target/shore/replay/$table.csv"
done
git apply -R "$D/observer.patch"
```
