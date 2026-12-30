# CPU terrain preparation during two Saturn V impacts

[Predeclared plan](PLAN.md) · [Candidate](candidate.patch) ·
[Observer](observer.patch) · [Build procedure](build.sh) ·
[Frozen SHA-256 values](identity.txt) · [Metal checkpoints](controls.csv)

**Keep this version offline.** The trial reduced full-frame p95 by
6.92% at 500 m/s and 13.05% at 250 m/s. Both speeds improved in all
12 pairs, but the [plan](PLAN.md) required at least 10% at each speed.
Frame 32 still exceeded 33.33 ms in every 500 m/s launch. This experiment
uses model 455 at `517a4c4c`. The game and installed builds are unchanged.

## Paired Metal results

These are offscreen wall times with one frame in flight. Each arm's
milliseconds are medians of 12 process measurements. Savings are the
median of the 12 **paired** percentage changes. That can differ from
dividing the two reported medians. The last column splits savings by
launch order, six pairs each. Intervals use 10,000 whole-pair bootstrap
draws with seed 9959.

| Scene | Metric | Stock → trial (ms) | Saving (95% interval) | Stock first / trial first |
| --- | --- | ---: | ---: | ---: |
| 500 m/s | p95 | 22.62 → 20.96 | 6.92% [5.58, 7.85] | 7.29% / 6.39% |
| 500 m/s | p99 | 30.04 → 29.56 | 3.53% [1.83, 5.60] | 3.14% / 3.66% |
| 500 m/s | Total | 3,039.56 → 2,967.16 | 2.95% [0.82, 3.57] | 1.48% / 3.25% |
| 250 m/s | p95 | 22.63 → 19.61 | 13.05% [12.59, 13.54] | 13.30% / 12.81% |
| 250 m/s | p99 | 24.15 → 21.26 | 11.37% [9.62, 13.44] | 12.63% / 10.27% |
| 250 m/s | Total | 3,122.97 → 2,892.13 | 5.89% [5.60, 8.02] | 5.69% / 6.42% |
| Lune | p95 | 8.47 → 8.49 | 0.62% [−1.17, 2.48] | 0.62% / 1.31% |
| Lune | p99 | 9.13 → 8.88 | 0.41% [−1.32, 5.50] | 2.45% / −0.16% |
| Lune | Total | 1,470.38 → 1,471.08 | −0.15% [−1.09, 0.11] | 0.04% / −0.67% |

The [process measurements](process.csv) use nearest ranks 172 and 180
of 181 advancing frames. [Paired results](screen.csv) include all spans.
Step columns retain their native `_ns` names after conversion to ms.
The Lune control gives no clear full-frame change. The clocks overlap.

### Stalls and fixed frames

[Strict threshold misses](stalls.csv) count 2,172 frames per arm per
scene. Each peak is the worst single frame, with its block and index.

| Scene | Above 16.67 ms | Above 33.33 ms | Stock peak (ms, block/frame) | Trial peak (ms, block/frame) |
| --- | ---: | ---: | ---: | ---: |
| 500 m/s | 989 → 857 | 14 → 12 | 43.53 (1/32) | 40.23 (1/32) |
| 250 m/s | 1,192 → 1,105 | 0 → 0 | 26.60 (9/169) | 23.01 (7/45) |
| Lune | 0 → 0 | 0 → 0 | 11.56 (8/139) | 10.51 (8/66) |

At 500 m/s frame 32 was the peak in all 24 processes. Both additional
stock misses above 33.33 ms were at frame 33. At 250 m/s the stock
peak was frame 169 in 11 of 12 runs. The trial peak moved to frame 0
in eight runs and never fell at 169. The median paired reduction in
misses above 16.67 ms per run was 13 [2, 15.5] at 500 m/s and
6 [2.5, 12.5] at 250 m/s.

| Scene, frame | Full stock → trial (ms) | Full saving (95% interval) | Callback wall saving |
| --- | ---: | ---: | ---: |
| 500, 32 | 37.76 → 36.59 | 3.01% [0.89, 5.08] | 3.47% |
| 500, 37 | 23.16 → 21.83 | 5.96% [3.42, 7.61] | 12.35% |
| 500, 38 | 22.46 → 20.51 | 8.36% [7.53, 8.87] | 14.72% |
| 500, 39 | 21.65 → 19.81 | 8.27% [5.49, 9.68] | 15.22% |
| 250, 98 | 20.53 → 18.67 | 8.95% [7.95, 9.38] | 15.92% |

The calling thread's CPU time after the step fell at p95 by 16.54%
[14.43, 18.61] at 500 m/s and 25.95% [25.08, 26.54] at 250 m/s.
This diagnostic subtracts step CPU from callback CPU on each frame and
includes other drawing work. The trial combines four shortcuts, so this
pilot cannot assign savings to a particular one. On 500 m/s frame 32
that CPU time fell from 5.18 to 4.37 ms. Step and publication still
took 23.00 ms of the 27.37 ms median callback wall time, with a paired
step wall saving of 0.56% [−0.80, 3.07]. The frame's long step remains.

No overall fixed frame lost over 5% in full or callback wall time.
Four overall p99 losses crossed the 5% warning threshold. Step CPU
lost 5.44% at 500 m/s, 6.86% at 250 m/s and 6.88% on Lune. Lune
step wall lost 6.78%. These four stock medians ranged from 0.082 to
0.106 ms and all four intervals included zero. The 250 m/s step CPU
result varied from a 3.70% gain with stock first to a 13.07% loss with
trial first. Keep these warnings separate from the missed p95 target.
This small sample cannot establish a reliable change in those step tails.

## Observed parity

The observers agreed on all 633 callbacks, including the first cold
draw and 29 more held views per case. The table counts work in **each**
arm. Advancing frame 0 reaches tick 1. Posts include the ghost ring.

| Scene | All grids | Grids during 181 advancing frames | Direct post comparisons | Advancing frames with deferral |
| --- | ---: | ---: | ---: | --- |
| Parked 500 m/s | 7,779 | 5,130 | 941,259 | 37, 38, 39 |
| Parked 250 m/s | 11,991 | 9,342 | 1,450,911 | 98 |
| Lune flight | 2,350 | 19 | 284,350 | None |

All four advancing frames that deferred a tile generated exactly 160
grids with zero slots left. The ordered stream hash includes the deferred
tile. At 500 m/s frame 32, each arm generated 97 grids, admitted 2,878
patch visits, drew 1,194 leaves, invalidated four groves and dropped
77 grids. Both had 2,934 resident grids, 63 slots left and displayed
terrain revision 17. The flight control had no edits.

The ordinary releases matched every nonclock row. They also matched
the full recorded frame, Metal PNG and independent replay PNG at the
five named impact frames and all three frame 180 endpoints. The endpoint
bytes also matched the corresponding observers. All runs used an Apple
M3 Max with 36 GiB on macOS 27.2.1, offscreen 3456 × 2234 at 4× MSAA.
These are eight pixel comparisons. The intervening frames have packet
checks only. Other GPUs and interactive playback remain untested.

Both ordinary guided missions landed at 0.35 m/s with 8.5% fuel and
4.69 g peak load. The trial passed 52 library and 37 desktop tests.
Two timing-only tests stayed ignored. This covered apron edits, signed
cells, overfull buckets, cone edges, distant clusters, restored cuts,
ghosts, camera cuts, grid replacement, mixed LOD and recorded steps.

## Work removed

The trial keeps every stock cache eviction and pays for every admitted
grid. It never retains a retired patch. It makes four changes upstream of
projection. The paths can be checked separately.

1. **Natural relief on the Earth apron.** Inside the 300 m boundary the
   plateau multiplier is zero. Even if each filtered hill contributes
   its full negative amplitude, the coast signal is at least
   `0.42 − 300 / 68000 − (15000 + 5200 + 1750 + 540 + 160 + 41) / 120000`,
   which is positive. The island blend and beach weights are zero too.
   The mesh can start from a flat bed without the relief noise bands.
   Climate, every cut and the manual shoreline still run. This shortcut
   is independent of edit history. Points outside the apron and the exact
   boundary use the full field.
2. **Cut candidates.** For Earth spacing up to 2 m and at least 16
   journal entries, use a separate draw-local table of 128 four-metre
   cells, up to 64 ordered IDs each. Four metres divides the 64 m
   journal pitch and every doubled pitch, even at negative indices.
   Reuse the existing conservative cell gather, including the full
   impact rim and the padded trough box. The render table belongs to
   a single borrowed snapshot. A slot collision replaces the complete
   entry. Overflow or an unsafe coordinate falls back to the original
   walk. Never reuse depth or scar across samples. Keep the existing
   16-ID contact specialization, zero-spacing evaluation and overflow
   rule. No new persistent terrain state.
3. **Grid invalidation.** For each populated body cache, find the largest
   fade diameter on the removed and added journal tails. A sample spacing
   at least that large cannot respond to any changed stamp. Finer grids
   still use the original full test with their ghost halo and 8 m Earth
   margin. Use the existing unit patch centre. Grove invalidation keeps
   its independent zero-spacing test.
4. **Damage detail.** Enclose consecutive groups of 16 cones in body-fixed
   spheres. A sphere includes every member's centre distance plus its
   extent and 64 double epsilons of slack in body radii. If the point is
   farther away than this bound plus the current detail distance and any
   positive padding, the triangle inequality rules out an improvement.
   Member resolutions are nonnegative. Keep the order of all remaining
   checks, and the original unmodified base in each scale calculation.
   With fewer than 16 regions use the full list. An already fine enough
   clamped base also settles a split or an unmorphed leaf directly.
   The tests retain an ungrouped scalar search for comparison.

The [earlier pilot](../shore-time/) avoided some physical grid builds
at the original stream charges. Its patch is absent here.

## Reproduction

Use a clean task-specific worktree with the build inputs of `517a4c4c`
and these benchmark files. On the project Mac use the shared Cargo
target. The build helper derives it from Git, holds the common lock,
forces fresh crate builds and pins each executable. Use a fresh output
location. If a build fails, its diagnostic source and logs remain for
inspection. The following commands perform untimed checks only.

```sh
d=benchmarks/frame/terrain-cost
e=dist/51-terrain-cost
sh "$d/build.sh" base
sh "$d/build.sh" trial
for arm in base observe-base trial observe-trial; do
    python3 -Bu "$d/run.py" "$e" "$arm" || exit 1
done
python3 -B "$d/run.py" "$e" pin > "$e/new-identity.txt"
python3 -B "$d/controls.py" "$e" > "$e/new-controls.csv"
cmp "$d/controls.csv" "$e/new-controls.csv"
```

The [fixture helper](fixtures.py) reruns the independent parked example
and its recorded, restored and replayed sessions. For the tick-zero
snapshot comparison it constructs the second roster with
`Session::recorded`. A live `Session::new` now randomizes pilot appearance.
The prior check failed its snapshot equality gate for this reason.
The two regenerated inputs match model 453's bytes outside the model
number and checksum. All 364 model 455 states matched the parked example.
Use the checked-in `lune.kmr` unchanged.

The observer compares all generated surface fields with direct cold
samples by bit pattern. Each callback logs the serialized physical state,
both terrain journal hashes, the complete encoded frame, the lights and
packet metadata. Each ordered stream event has one byte each for kind,
body, face and level, then little-endian u32 X and Y. The event counts
are generation, admission, visible leaf, deferral, grove invalidation and
grid eviction. The stream hash also captures their interleaving. Timed
releases contain none of this instrumentation.

Stock Metal control checks caught an error in the initial test harness.
The native offscreen `hitch` field is derived from elapsed time and can
differ even between two identical stock processes. The corrected harness
checks it against its own 33.33 ms threshold, allowing the printed
six-decimal rounding tie. All nonclock fields must still match. Every
stock row was rechecked before the comparison. The original timing gates
and order remain unchanged.

An early apparently fresh shared Cargo result was excluded. The final
pins have explicit local library and executable compilations, with Rust
1.101.0, release optimization level 3, ThinLTO, one codegen unit and
no profile feedback. The original stock checks used separate locked
builds for the ordinary executable and the fixture and observer. The
helper combines those under one lock. The first draft also needed a
borrow fix in the neighborhood lookup. The final patch replaces a stale
slot before borrowing the IDs. Only this version generated trial data.

## Verify the retained arms without a build

Use the root of worktree `wt-d28b0869-862` for the original controls.
The ignored `dist/51-terrain-cost/` contains the pinned releases,
compiler logs, source diffs, fixture sources, recordings, tests,
Metal controls and preflight. The audit checks absolute local source
paths in Cargo dependency files. The final manifest SHA-256 is
`977bd325a2849691a8aa1a17f1121b8fbab05a0e2953863bafbdf391b9f3feca`.
Its first four binary hashes begin with `d969f943`, `7e7ac60e`,
`f7728c37` and `b93c49fc`. The last two include the observer.
Rebuilds have their own paths and timestamped control logs. Review any
new manifest separately and retain the original pins.

```sh
d=benchmarks/frame/terrain-cost
e=dist/51-terrain-cost
shasum -a 256 "$d/identity.txt"
python3 -B "$d/run.py" "$e" verify
python3 -B "$d/controls.py" "$e" | cmp - "$d/controls.csv"
```

## Timing procedure

At 23:52:43–46 UTC on 29 December 2026 the Mac was on AC with 102 GiB
free and no thermal or performance warnings. Three one-second samples
showed `mediaanalysisd` using 266.1%, 303.8% and 320.4% CPU alongside
a Rust compiler at 75.2%, 99.5% and 99.8%. Six lock processes were
present. The quiet-host check failed before any comparative launch.
The local `readiness-1.log` SHA-256 is
`878105c769d46277e1b2fbac6b8e7c373eecca610c34a6d949929de64fe8c113`.

On 30 December 2026 a new exclusive window opened. The original plan
`f46548a4`, harness `00194041`, [order](../shore-time/order.csv),
controls and both ordinary releases remained fixed. The shared
`astral-flight-round.lock` covered the identity check, controls,
preflight, timed series and postflight. No builds or competing game
processes appeared in either host check. The final two idle samples
before the run were 94.66% and 93.70%, then 95.13% and 95.82% after it.
Both checks showed AC, 89 GiB free and no thermal or performance warnings.

The one series started at 00:18:09 UTC and completed in 224.55 seconds,
within the 350-second limit. The lock was released at 00:21:57 UTC.
All 72 processes matched the frozen order and controls, including
nonclock fields and endpoint KFR and PNG bytes. Each reported nominal
thermals and low power off. Each used a private home and four physics
workers. All 13,032 advancing frames remain in the raw logs. Each
launch excluded its first 30 held callbacks. No runs were replaced.
Timed endpoint copies were hashed and released after equality checks.

The following documents the one-shot invocation inside the lock.
Keep the original series intact. The slot is closed. Any separate
measurement needs a new grant, a fresh destination and a quiet
preflight. These commands use no account data.

```sh
terrain_host_check() {
    date -u
    pmset -g batt
    pmset -g therm
    pmset -g custom
    df -h .
    pmset -g | grep -E 'powermode|powernap' || true
    ps -A -o pid,ppid,etime,comm | grep -E 'lockf|cargo$|rustc$|sccache$|astral-explorers$|saturn_crash|mediaanalysisd' || true
    top -l 4 -s 1 -o cpu -n 14 -stats pid,command,cpu
    date -u
}
mkdir "$e/series" && terrain_host_check | tee "$e/series/preflight.log"
```

The operator checked preflight before proceeding. The driver verified
identity before and after. The requested UTC start was 16 seconds
ahead when scheduled.

```sh
(
    set -eu
    test ! -e "$e/series/run.log"
    TERRAIN_START_UTC=$(date -u -v+16S "+%Y-%m-%dT%H:%M:%S+00:00")
    echo "$TERRAIN_START_UTC" > "$e/series/start.txt"
    trap 'terrain_host_check > "$e/series/postflight.log"' EXIT
    python3 -Bu "$d/run.py" "$e" reserved "$TERRAIN_START_UTC" \
        > "$e/series/run.log" 2> "$e/series/run.err"
)
```

## Reproduce the measurements offline

The two independent reductions after release matched on all six output
files. In the original worktree, check the [local ledger](measurement.sha256).
Its last digest covers the concatenated per-launch hashes in launch
order. These include the timed KFR and PNG hashes. This step and the
reducer require no Metal or compiler.

```sh
d="$PWD/benchmarks/frame/terrain-cost"
e=dist/51-terrain-cost
(
    cd "$e" || exit 1
    cat series/runs/??/hashes.txt | shasum -a 256 -c "$d/measurement.sha256"
)
diff -r "$e/result" "$e/repeat"
for f in screen stalls process; do
    cmp "$e/result/$f.csv" "$d/$f.csv" || exit 1
done
# Optional fresh reduction to a new path
python3 -B "$d/results.py" "$e" "$e/new-result"
diff -r "$e/result" "$e/new-result"
```

The original `result/` and `repeat/` include full-precision paired
estimates and order-specific intervals in `summary.csv`, plus peak
distributions in `maxima.csv` and pooled counts in `pooled.csv`.
Only the matched per-process estimates enter the decision. The raw
captures, clocks and machine logs stay local.

The reducer was checked on the [previous pilot archive](../shore-time/evidence.zip)
by supplying its extracted directory as the first argument. All 1,728
previous process, summary, peak and pool rows reproduced exactly after
excluding the new diagnostic and additional frame 32 fields. The first
draft omitted that diagnostic from the summary loop. The final reducer
reports nine spans for each case. This exercise uses historical data only.
