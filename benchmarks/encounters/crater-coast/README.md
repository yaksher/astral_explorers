# Saturn V over dry impact bowls

`20-crater-coast` compared model 457 on `e786fb05` and the game sources of
`525f8ccf` on the project Mac. The [landing tests](../../../tracker/20.md#landing-in-dry-impact-bowls-and-entering-connected-pools)
show that the launch site loses its unintended pool. The new surface also
changes the breakup, subsequent skids and solver work. **These counts do
not establish a speedup.** A second call schedule
exposes a lasting debris contact that needs investigation.

## Ordinary requests

Start from the [Saturn example](../../../examples/saturn_crash.rs) with
its clock disabled. Each request advances to the current epoch plus
1/60 s and accepts an early return. Both parked cases begin after one
seating step. The fly case starts at zero and pitches on tick 120.
Ticks start at zero. Baseline work, event markers and full state match
all 1,562 Saturn rows of `23-crash-records` (`4e203e94`). One and four
workers give identical files within each arm. The independent four-worker
[observer](windows.rs) matches every corresponding digest, and a repeat
of all eight repaired observer runs matched byte for byte.

| Case and calls | Trials | Refinements | Casts | Starts | Terrain records | Final epoch (s) |
|---|---:|---:|---:|---:|---:|---:|
| Parked 500, 181 | 3,340 → 3,356 | 1,088 → 1,417 | 31,394 → 13,094 | 1,594 → 739 | 454 → 2,662 | 3.017016 → 3.022044 |
| Parked 250, 181 | 2,204 → 1,921 | 506 → 338 | 10,295 → 4,828 | 466 → 241 | 875 → 339 | 3.026520 → 3.026571 |
| Fly, 1,200 | 4,379 → 4,317 | 799 → 802 | 29,942 → 29,564 | 316 → 315 | 468 → 468 | 19.994959 both |

The 500 m/s short call moves from 0.350350 to 0.355377 s on tick 20.
At 250 it moves from tick 39 to 40. Fly shortens on tick 632 in both
arms. Its physical digest first changes at 1120, work at 1122, and a
0.3872 m/s pair start on stock tick 1173 is absent in the new trajectory.
In the 1,800-call extension at 250, repaired tick 993 advances just
69.7 ps at 16.559904 s. Tick 994 advances the full interval. Every
observed call moved forward, all bodies agreed on time, and no encounter
limit fired.

| Case | Peak trials @ tick | Peak casts @ tick | p95 trials | p95 casts |
|---|---:|---:|---:|---:|
| 500 | 177 @ 32 → 157 @ 31 | 2,213 @ 32 → 1,240 @ 0 | 55 → 76 | 1,047 → 399 |
| 250 | 57 @ 45 → 32 @ 0 | 853 @ 0 → 732 @ 0 | 32 → 24 | 219 → 117 |
| Fly | 108 @ 760 both | 2,896 @ 633 both | 16 both | 96 both |

### Opening contact

The first impact of parts 99/99 agrees in time, point, speed and impulse.
The first saved bowl also agrees exactly, with radii 7.956510 and
6.097939 m respectively. The two arms already differ in physical state
and contact history by the end of tick zero.

* At 500 m/s the first hit is at 0.018687239 s, closing at 411.000558 m/s.
  Two starts match. The third, bodies 2/3, moves from 0.019671516 to
  0.019949671 s. This call goes from 196 to 111 starts, 72 to 48 trials
  and 1,467 to 1,240 casts. The next bowl moves and one skid disappears.
* At 250 m/s the first hit is at 0.020681675 s, closing at 205.526732 m/s.
  The second, bodies 1/6, moves from 0.021901814 to 0.022307802 s.
  This call goes from 154 to 94 starts, 44 to 32 trials and 853 to 732
  casts. The entire one-bowl terrain record still matches.

A diagnostic requests 1/100 through 100/100 of that first tick, each
from a fresh copy of the prepared pair. The first saved edit appears at
14/100 and 27/100. State first differs at 19/100 and 33/100, respectively.
Both arms then have one bowl and zero immersed bodies at the endpoint.
These independent requests show sensitivity after excavation. They cannot
locate the first internal force change in the unsplit call.

## Equal simulation targets

A separate four-worker run adds 1/60 s to the previous **target**.
After any shortened call it immediately requests the same target again.
Thus 1,800 targets cover exactly 30 nominal seconds on both arms. Changing
the post-impact request boundaries changes the physical paths themselves.
The [table](work.csv) gives disjoint 0–3, 3–10 and 10–30 s windows, the
opening request, original case lengths and full totals on both schedules.
Each peak is for a single accepted request, including any retry to complete
the target. Its location is tick/call. Work categories overlap. Starts
count the root collision batch, not wheel or ground reactions.

| Case | Requests | Trials | Casts | Peak trials | Peak casts | Starts | Records |
|---|---:|---:|---:|---:|---:|---:|---:|
| 500 | 1,801 → 1,802 | 8,960 → 7,184 | 41,829 → 21,268 | 214 → 173 | 2,129 → 1,445 | 1,688 → 1,730 | 6,841 → 7,532 |
| 250 | 1,802 → 1,801 | 6,417 → 5,566 | 18,383 → 5,954 | 50 → 37 | 1,004 → 732 | 736 → 291 | 5,576 → 4,568 |
| Fly | 1,801 both | 3,801 → 2,908 | 24,995 → 23,008 | 77 both | 2,035 both | 282 → 255 | 927 → 414 |

### Journal pressure

At 500 m/s after 181 ordinary calls, stock has 49 bowls and 405 skids.
The repair has 44 bowls and 2,618 skids within 248.02 m of the pad. It
ends the 1,800-call run at 49 bowls and 12,693 skids, 839,804 encoded
bytes, or 77.8% of the 16,384 slots. Peak additions per request rise
from 46 to 51. No sampled journal on either clock reaches capacity.
None contains a manual cut or extends 1.7 km from the pad, even counting
both stroke endpoints and the full outer rim. The 14 km wet seed cannot
start a connected flood walk here. Repaired endpoints have no positive
immersion. These observations do not count attempted edits or hidden
speculative work.

A separate cost risk is copying the growing journal.
[Earthworks](../../../src/ground_damage.rs) clones the live terrain for
the batch. The first write to the shared [journal](../../../src/terrain/edits.rs)
can clone cuts and sparse grids. For each request that increases the
record count, `prior_records` adds its starting count once. At 500 m/s
it rises from 20,939 to 200,528 across the original 181 calls, and from
4,017,450 to 9,224,484 across 1,800 ordinary calls. On the equal-target
30 s run it rises from 3,422,347 to 5,030,824. This proxy omits extensions
without growth, multiple batches and index sizes. It does not measure
allocated bytes or wall time.

### Late contacts at 500 m/s

The ordinary run parks all 33 repaired fragments by 30 s. Both arms
produce no more starts during the next 5,400 ordinary requests. On the
equal-target run a different result persists to 120 s. The repair still
has 29 of 31 fragments parked, and two keep colliding. The journal
stays at 7,532 records after tick 1293. Stock has 29 of 30 parked and
no new starts after 10 s.

The [test-only follow-up](late.rs) on the complete `525f8ccf` tree matched
all 7,202 request rows on clocks and the exported counters, plus final
terrain bytes. [All 4,136 starts after 10 s](follow.csv) belong to bodies
10 and 11. Closing speeds span 0.25005–0.97795 m/s. Reported losses sum
to 9.535 MJ. During 30–120 s, the repair adds 3,276 starts, 10,657 trials
and 9,491 casts. Stock adds no starts, 5,401 trials and zero casts.

For this pair only, each publication from its first observed late start
checks every current convex solid pair using the engine's static support
query. Of 6,594 samples, 3,437 exceed the strict 0.05 mm slop. The worst
reported depth is **0.050065263 mm at tick 4820**, an excess of 65.3 nm
on the scale of the query's 50 nm tolerance. Keep the strict check open.
A missing witness outside the support band is recorded as infinity.
The samples do not bound motion within a request. Investigate repeated
near-rest impulses independently. The loss counter alone cannot determine
the energy source or attribute the behavior to a change in the pair solver.

## Reproduce

The Mac worktree `wt-90e808c5-73e` retains separate, private
`dist/20-crater-coast/{before,after}` folders. The two play-profile
observer executables have SHA-256 prefixes `1535336b` and `97b30d03`.
Each has its generated driver, compiler paths and pins. The initial
repair capture precedes only two binary-test constructor fixes in
`src/trees.rs` and documentation. Verification checked the Git blobs of
all 623 source inputs. The later `late/tests` harness (`2907a926`)
includes those fixture fixes and reruns the eight independent tests,
43 adjacent tests and eight ground cases on the exact repair tree.

With the retained folders, run the following commands from this checkout.

```sh
r=benchmarks/encounters/crater-coast
d=dist/20-crater-coast
out="$(mktemp -d "$d/check.XXXXXXXX")"
python3 -B "$r/compare.py" "$d/before" "$d/after" "$out/work.csv"
python3 -B "$r/follow.py" "$d/after/long-common-500" "$d/late/replay" "$out/follow.csv"
cmp "$r/work.csv" "$out/work.csv"
cmp "$r/follow.csv" "$out/follow.csv"
```

For fresh runs, use an isolated source archive per arm. Follow AGENTS.md
for the shared Cargo target, set private HOME, XDG and scratch paths,
select stock parts and keep the project lock across each build and pin.
Use the unmodified clock-free `driver.rs` and `markers.rs` from
`23-crash-records` or their retained copies. The driver must come from
the same Saturn example as the tested sources. The commands below add
only observer files in the scratch archive. Under the lock, touch
`build.rs`, `src/lib.rs`, `native/portrait.h` and the new example,
run `cargo build --frozen --profile play --example coast_counters`,
check the project compiler inputs for freshness and copy
`$CARGO_TARGET_DIR/play/examples/coast_counters` to a new pin before
releasing the lock.

```sh
python3 -B "$r/observe.py" prepare "$archive/examples" "$d/before/driver.rs" "$d/before/markers.rs"
```

After pinning, use a fresh output folder as `arm`. Run the clock-free
marker and work controls below. Compare baseline CSVs with `records.py`
from `4e203e94` and check the one-worker and four-worker files within
each arm. Leave `CRATER_MODE` unset for the marker controls.

```sh
for n in 1 4; do
    export ASTRAL_PHYSICS_THREADS="$n"
    folder="$arm/saturn-$n"
    mkdir "$folder"
    for case_id in 500 250 fly; do
        set -- parked "$case_id" 181
        if test "$case_id" = fly; then set -- fly 120 1200; fi
        CRASH_MARKERS="$folder/$case_id-markers.csv" "$pin" "$@" > "$folder/$case_id-work.csv"
        cut -d, -f1,4 "$folder/$case_id-markers.csv" > "$folder/$case_id-trace.csv"
    done
done
diff -qr "$arm/saturn-1" "$arm/saturn-4"
python3 -B "$r/observe.py" capture "$pin" "$arm/windows"
for mode in natural common; do
    folder="$arm/long-$mode-500"
    mkdir "$folder"
    CRATER_MODE="$mode" CRATER_DIR="$folder" "$pin" parked 500 7200 > "$folder/windows.csv"
done
```

`windows.csv` includes each accepted endpoint, simulation times, work,
roster and terrain counts. `first.ter` and `starts.txt` capture the full
opening request. `last.ter` captures the final terrain. To collect the
original endpoints in `detail-{500,250,fly}`, repeat the natural invocation
with the shorter marker arguments. Prefix mode uses independent probes
and only its CSV contains their endpoints.

For the late support check, install [late.rs](late.rs) in the repaired
archive as `src/intercraft/late.rs`. Append the following hook only in
that archive's `src/intercraft.rs`.

```rust
#[cfg(test)]
#[path = "intercraft/late.rs"]
mod late;
```

Pin the fresh play-profile library test harness under the same lock.
With four workers and a new, empty `replay` directory, use
`CRATER_DIR="$replay" "$lib" --ignored --exact flight::intercraft::late::parked_follow`.
Run `follow.py` with the fresh long common run and replay. The archived
`accepted.csv` covers every request. `events.csv` contains late collision
starts and `gaps.csv` follows each observed pair after its first late
start, even on subsequent requests with no new start.
