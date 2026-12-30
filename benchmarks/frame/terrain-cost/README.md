# CPU terrain preparation during two Saturn V impacts

[Predeclared plan](PLAN.md) · [Candidate](candidate.patch) ·
[Observer](observer.patch) · [Build procedure](build.sh) ·
[Frozen SHA-256 values](identity.txt) · [Metal checkpoints](controls.csv)

**Blocked on timing.** This is an offline experiment against model
455 at `517a4c4c`. The renderer, simulation and installed builds retain
their original behavior. Both impact speeds and the unmodified flight
passed the correctness checks. There is no speedup estimate yet.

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

## Remaining measurements

At 23:52:43–46 UTC on 29 December 2026 the Mac was on AC with 102 GiB
free and no thermal or performance warnings. Three one-second samples
showed `mediaanalysisd` using 266.1%, 303.8% and 320.4% CPU alongside
a Rust compiler at 75.2%, 99.5% and 99.8%. Six lock processes were
present. The quiet-host check failed before any comparative launch.
The local `readiness-1.log` SHA-256 is
`878105c769d46277e1b2fbac6b8e7c373eecca610c34a6d949929de64fe8c113`.

Only after a new exclusive grant, use the retained checkout and the
verified arms above. Obtain a fresh preflight with no competing work,
nominal thermals, low power off, AC and more than 2 GiB free. Check
the output before proceeding. These commands use no account data.

```sh
terrain_host_check() {
    date -u
    pmset -g batt
    pmset -g therm
    pmset -g custom
    df -h .
    ps -A -o pid,ppid,etime,comm | grep -E 'lockf|cargo$|rustc$|astral-explorers$|mediaanalysisd' || true
    top -l 4 -s 1 -o cpu -n 18 -stats pid,command,cpu
    date -u
}
terrain_host_check | tee "$e/preflight.log"
```

Set `TERRAIN_START_UTC` to the authorized ISO 8601 time with the
`+00:00` offset, 15–120 seconds ahead. Allow 350 seconds from that
instant. The following one-shot driver checks identity before and after,
refuses to overwrite a series, uses fresh data directories and never
replaces a failed process. Record postflight even on failure.

```sh
(
    set -eu
    test -n "$TERRAIN_START_UTC"
    mkdir "$e/series"
    cp "$e/preflight.log" "$e/series/preflight.log"
    trap 'terrain_host_check > "$e/series/postflight.log"' EXIT
    python3 -Bu "$d/run.py" "$e" reserved "$TERRAIN_START_UTC" \
        > "$e/series/run.log" 2> "$e/series/run.err"
)
```

After release of the window, reduce a complete series twice.

```sh
python3 -B "$d/results.py" "$e" "$e/result"
python3 -B "$d/results.py" "$e" "$e/repeat"
diff -r "$e/result" "$e/repeat"
```

Report the paired p95 and p99, order splits, stalls, peaks, totals and
fixed frames including 500 m/s frame 32. Apply the [gates](PLAN.md)
separately at each speed. Keep the flight control separate. Even a
positive pilot needs independent confirmation. The additional CPU
column subtracts step CPU from callback CPU per frame. It includes
other drawing work and has no decision threshold.

The reducer was checked on the [previous pilot archive](../shore-time/evidence.zip)
by supplying its extracted directory as the first argument. All 1,728
previous process, summary, peak and pool rows reproduced exactly after
excluding the new diagnostic and additional frame 32 fields. The first
draft omitted that diagnostic from the summary loop. The final reducer
reports nine spans for each case. This exercise uses historical data only.
