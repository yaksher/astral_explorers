# Terrain queries during fragment skids

The offline `23-skid-cost` observer spans the dry-crater game at
`525f8ccf0a14e21313cb15b7510b9045006962ab`, stock recording model 457.
This predates the model 459 release. The observer preserves the ordered
stock candidate stream, including every eventual rejection. There are
no elapsed times in these tables.

## Result

**Keep the stock query path.** The short ordinary parked workloads miss
the screen of at least half of dense visits avoidable. With four workers,
the first 181 requests at 500 m/s have just **5.48%** of all bucket visits
eligible to skip. At 250 m/s the share is **13.14%**. The most interesting
exception is a late series of ground sweeps on one schedule. Counts alone
cannot establish the required 10% net saving on actual hot requests.

| Schedule | Case | Targets | All visits | Dense visits | Potential skips | % of dense | % of all |
|---|---|---:|---:|---:|---:|---:|---:|
| Natural | 500 | 181 | 5,742,569 | 1,420,000 | 314,556 | 22.15 | 5.48 |
| Natural | 250 | 181 | 2,027,204 | 857,026 | 266,457 | 31.09 | 13.14 |
| Natural | Fly | 1,200 | 3,287,795 | 3,249,939 | 622,057 | 19.14 | 18.92 |
| Common | 500 | 181 | 8,771,052 | 5,031,653 | 1,734,154 | 34.46 | 19.77 |
| Common | 250 | 181 | 1,465,874 | 253,556 | 135,751 | 53.54 | 9.26 |
| Common | Fly | 1,200 | 1,328,077 | 1,105,516 | 595,471 | 53.86 | 44.84 |
| Natural | 500 | 1,800 | 136,069,095 | 131,027,590 | 89,827,834 | 68.56 | 66.02 |
| Natural | 250 | 1,800 | 65,414,921 | 63,113,203 | 19,475,619 | 30.86 | 29.77 |
| Natural | Fly | 1,800 | 8,916,345 | 8,878,489 | 1,599,525 | 18.02 | 17.94 |
| Common | 500 | 1,800 | 197,245,705 | 191,656,291 | 67,051,322 | 34.99 | 33.99 |
| Common | 250 | 1,800 | 35,880,114 | 33,740,187 | 14,910,187 | 44.19 | 41.56 |
| Common | Fly | 1,800 | 1,641,733 | 1,417,439 | 716,529 | 50.55 | 43.64 |

### Where the work occurs

At 500 m/s the first complete group of skids and other edits forms during
target 31 on both schedules. At 250 the first groups form at 134 and 114,
and on fly at 824 and 926. The largest trial counts in each short prefix
therefore have little or no exposure. On natural 500 target 31 just 70
of 158,908 visits are avoidable. Target 32 has 297 of 173,684. The first
impact is already over by then.

On **natural 500 target 460** the flight advances from 7.672044 to
7.688710 s. Eight trials and zero pair casts conceal 13,790,698 bucket
visits. The 4,500,318 eight-ID tests would still run. Eleven overflow
markers lead to 10,909 fallback walks. Possible skips include 6,232,220
bend, 3,181,828 slope, 1,580,459 point and 11,179 tile-gather visits.
Of 11,005,686 total potential skips, 10,985,739 occur in the last
nonempty worker loops, zero on the serial path. This includes repeated
work in rejected trials. The five largest counts at targets 460, 462,
461, 464 and 468 contribute 46.87% of the full run's possible skips.
The long dense fraction stays between 68.56% and 69.24% at the four
worker settings. The common 500 schedule has a different trajectory
and stays below 35%.

For natural 500 over 1,800 requests, 6,861 tile overflows lead to 290,152
fallback walks. Of 121,842,679 reach rejections, 585,800 are in cached
lists outside the proposed filter. The count-only screen could avoid
89,827,834 visits with 2,809,349 group lookups. It saves no actual
distance calculations. The baseline still performs 10,457,322 slope
and 18,198,928 bend distance evaluations. Unchanged downstream work,
index reads and copies could offset any gain.

### Mutation and control costs

Stock natural 500 ends at 12,742 records after 10,728 in-place extensions
that do not increment the record count. Its 20,005 handle copies coexist
with 1,245 outer journal copies covering 9,641,419 records and 47 further
substrate copies. The observed 2,873,395,664 requested edit bytes come
from the copy owner. A by-value table for the 1,174 sealed groups would
occupy 901,632 bytes at the end and add 693,333,504–694,284,288 copied
payload bytes across the run. This is a reason to evaluate any future
index alongside bucket sharing.

The [small-craft and ground controls](controls.csv) have no skid visits.
Ground oblique alone visits 2,250,909 non-skid IDs and calls the slope
sweep 168,642 times. Neither this filter nor a larger mutable tail can
reduce those visits. Both slow lunar cases, slow pairs, clear passes and
warp checks retain the original published states and work.

## What was counted

The [overlay](overlay.py) wraps each full request, including rejected
trials, refinements and speculative claims. It excludes setup, comparison,
digest and file output. It reuses the Saturn example and the accepted
`565f9873` crater-coast observer. Ticks start at zero after the seating step
for parked stacks and at launch for fly. Natural requests add 1/60 s to
the returned epoch. Common requests increment the previous target by
1/60 s and repeat it after short advances. All calls within the target
prefix count, including call 1 after call 0. At equal tick counts the
two schedules can have different physical histories and endpoints.

* The [per-request table](calls.csv.gz) includes the clock, state and
  encounter work with four workers. The [totals](work.csv) retain distinct
  worker counts, schedules and lanes. Short prefixes end before target 181
  (1,200 for fly). The 1,800-target totals include those prefixes. The
  [peaks](peaks.csv) are the first maxima by counter within each prefix.
  A peak by work count need not be a slow call.
* The [probe](probe.rs) counts serial work by execution context, including
  the interval delegated to the pool. `workers` sums all parallel worker
  loops, including the inline loop. `last` takes only the last nonempty
  loop to register after work in each scope. `all` adds serial and workers.
  Last is a subset of workers. Its registration order can differ from
  the return order. No loop time, waits or slack were measured. Cache
  locality and speculative claims can change with thread scheduling.
* A bucket visit is one ordered ID actually consumed after the original
  eight-ID bounds tests. `blocks` counts evaluated bounds, `passed` the
  successes, and `tail` the visits in stock unsealed runs. Early stops can
  consume fewer than eight IDs from a successful run. `tile_ids` covers
  gathering the 4 m tile, `point_ids` direct walks including fallback,
  and `cached_ids` successful tile lists that bypass the bucket. Overflow
  occurs at the 17th possible ID. Its cached marker can cause many more
  full fallback walks. `rejected` counts actual negative `may_reach` results
  including `cached_rejected` on those short lists. Slope and bend counts
  include calls returning before a grid walk. Distance counts include
  each center or offset actually tested inside their respective sweeps.
* `pushes` and `extensions` count changes to the outer log. `id_writes`
  and `seal8` include bucket writes in the high-energy substrate. They
  exclude cloning. [Copy counts](copies.csv) are a separate join to the
  `23-skid-copy` owner's **base1** data, checked by the full common key,
  digest, TER length, pushes and extensions for every call. Its
  `bb81ccd9` inputs differ from `525f8ccf` only in desktop editor tests
  among source, examples, content, build script and Cargo files.
  `journal` and `prior` count actual outer journal clones and copied cuts.
  `substrate` and `sub_prior` include seeding. Handles include empty and
  child handles. Requested edit bytes include growth. The three copied
  vector payload sizes are separate overlapping measures of copy work.

## Screening a sealed group

Dense means **at least 80 IDs in one bucket at lookup**, enough to leave
16 newer IDs after a complete group of 64. Groups follow bucket order,
including gaps between global IDs. Every ID in a group must have at least
16 newer records in the journal, so an extension cannot change a grouped
stroke. The remainder, including any incomplete group and mutable tail,
is always retained. No cache is keyed by a record count or shared across
branches. Non-skids and flood walks stay untouched.

For a visited, grouped skid, bin each axis of the entire endpoint box
expanded by half-width plus 0.101 m. Independently bin the query box at
its actual reach (including the longer span for bend). Round lower and
upper coordinates outward before taking signed 4 m bins, then clamp to
the bucket's 16 bins on each axis. Exterior coordinates stay in the edge
bins. Disjoint bins along any one axis mark a potential skip. The
observer asserts each such skid fails the original reach predicate before
passing the ID to the game anyway. The additional millimetre covers
roundoff beyond the stock 0.1 m arc allowance for these finite sites.
This screen does not change the flood traversal or its connectivity test.

The [independent mask test](test_screen.py) constructs lower-prefix and
upper-suffix masks and intersects six words. It checks low-bit-first order
against the scalar screen, signed edges, stroke caps and non-skids.
Keep the existing eight-ID tests and intersect their passing runs with
that mask. Compute a mask lazily only on the first original visit to a
group. `groups` counts such lookups, `grouped_ids` the visits they cover,
`avoid` the ones they could skip, `seal64` the group constructions.
Materializing both directions would cost 3 × 2 × 16 × 8 = **768 bytes
per group**, before metadata, growth and copies. The scalar observer does not allocate such an index.

The [reducer](reduce.py) independently rebuilds bucket occupancy for each
record prefix from the final TER bytes. A merged stroke never grows past
the original 24 m reservation. Longer strokes cannot be extended. Each
request must have exactly the same number of newly sealed groups as that
reconstruction. The high-energy substrate stays below 80 bowls. Multiplying
each request's actual outer clone count by the complete group payload at
entry and exit gives lower and upper bounds on *additional* copy bytes
if tables were stored by value and clone sites stayed unchanged. Existing
copied bounds and these hypothetical mask bytes are separate quantities.

## Reproduce

Use this project Mac's linked worktrees, stock parts and the shared target
in AGENTS.md. Supply fresh names. The build script takes the project lock,
forces project inputs dirty and verifies and pins one private play-profile
library test executable. The scripts require Python 3.10 or later.
The reference and copy folders are read-only. Existing captures can be
reduced again without running the game by using a fresh output directory.

```sh
r=benchmarks/encounters/skid-cost
d=dist/23-skid-cost
a="$d/repeat"
w=../wt-90e808c5-73e/dist/20-crater-coast/after/windows
c=../wt-b23749d4-cdc/dist/23-skid-copy/base1
python3 -B "$r/test_screen.py"
/bin/bash "$r/build.sh" repeat
python3 -B "$r/run.py" "$a" "$w" 4 1 2 5
python3 -B "$r/reduce.py" "$a" "$w" "$c" "$d/reduced" 4 1 2 5
```

Compare the [input and result hashes](checks.csv) for each set of
`windows.csv`, opening starts and first and final TER bytes.
`queries.csv` is expected to vary with worker scheduling.

The captured test executable in `wt-6cf107c9-af9/dist/23-skid-cost/measured`
has SHA-256 `0ac6b1cd89b4b23012e311aa4f4464ce3456acb4627c0bf6c07ff79178f65de0`.
Rust 1.101.0 on arm64 macOS produced it under the project lock. Only the
pre-existing atomic deprecation warning appeared. Each worker count
matched all 10,804 accepted Saturn requests, first and final terrain and
opening starts, plus 147 ground snapshots and 620 small-craft rows.
All 66 focused tests passed at each setting. These include signed tile
corners, overflow, dense walks, extensions without a revision, independent
branches, reload, wet connections and the dry interior. The timing test
stayed ignored. These are checks on the observer and original simulation.
The screen did not deploy a mask, change worker dispatch, mutate saves
or qualify an index for simultaneous old and new snapshot readers.

## Linking the separate release pilot

The [offline join](exposure.py) matched the [clock-disabled release controls](release-check.csv)
from both stock and paged storage at four workers. Both cover all six
schedules and 10,804 requests. These are the copy owner's separate release
pins `060dfbf6` and `140c69c1`. Their verification checks every call's
physics workload, epoch and digest against the instrumented trajectory.
The timing arms have a rotating set of three retained views. Their
observation boundary excludes the query counters.

The [storage bounds](storage.csv) consider adding the masks to the
separate paged experiment while keeping its bucket clone sites unchanged.
The copy owner's `totals.csv` reports how many 48-byte bounds and how
many buckets were copied. Each copied bucket has at most seven eight-ID
bounds outside complete groups of 64. Subtract up to seven per bucket
before rounding up to a group count for the lower bound. Rounding the
total number of bounds down to whole groups gives the upper bound. These
counts apply to the original copy operations alone, excluding vector
reallocation, initial table construction and memory retained by readers.

At 500 m/s over 1,800 ordinary requests the paged arm copied 24,328 buckets
and 54,582,528 bytes of bounds. Carrying masks in those buckets would add
**92.82–109.17 MB** alongside the paged arm's 77.35 MB of copied vector
payload. This is below the equivalent 693.33–694.28 MB addition with
stock storage. Across the first 181 ordinary requests the paged estimate
is still 12.54–14.54 MB, close to the 14.98–15.22 MB stock estimate.
These are hypothetical byte counts. Neither release binary contains
those tables.

To check the join without taking any measurements, use the owner worktree
and a new output directory. [Unit tests](test_exposure.py) use synthetic
durations, including a second call to the same target, and reject a
missing retry, changed work or a bad final state.

```sh
r=benchmarks/encounters/skid-cost
python3 -B "$r/test_exposure.py"
python3 -B "$r/exposure.py" ../wt-b23749d4-cdc dist/23-skid-cost/check-release
```

### Comparison rules

Only a released, qualified series can supply elapsed costs. Require the
frozen order `378108b7`, six launches per arm and case, the same per-call
epochs and work and the same final digest. The clocked runs omit all
intermediate digests. The 480-request slow drop has no corresponding skid
workload. Common fly is a check-only series. The remaining five scenarios
can be joined to their own four-worker query observations.

For each launch sum all requests for the same target before computing
any rank. Keep step and step plus publication separate. Rank by median
elapsed cost across the six observations for that target, breaking ties
by earlier target. Compare the opening prefix and full 1,800 targets.
Report all targets, ordinary targets without dense visits, targets with
at least one dense visit, those with at least one million possible skips,
the slowest 1% rounded up, and both single peaks by time and possible
skips. Groups overlap. Preserve every observation above 1/60 and 1/30 s
in the corresponding counts. No pooled timing from the observer or
per-visit time extrapolation is valid. The paired pilot measures storage.
It can locate hot requests and cannot attribute their time to queries.

### Timing disposition and retained inputs

The copy owner reported that both host checks stopped before any clocked
launch. **Elapsed costs and savings remain unmeasured.** No query trial
or calibration was started. The [comparison rules](#comparison-rules)
and [join](exposure.py) were frozen in `c2741b2c` before any timed data
was available. A future run must first pass the copy owner's host and
series checks. Only after its release, supply the qualified `runs`
directory to the following offline command. It reads existing CSVs and
writes a new output directory. It does not run an executable.

```sh
python3 -B benchmarks/encounters/skid-cost/exposure.py ../wt-b23749d4-cdc \
    dist/23-skid-cost/qualified-join --released "$qualified_runs"
```

Keep the original order file (SHA-256
`378108b7d8cbe5eb68423bbc1518956f9adb374f8dd2b9fd3a3ca669a1584dd8`),
the stock and paged pins checked in `exposure.py`, and the copy owner's
`totals.csv` (`c8bdc9c0`). The four-worker query table has SHA-256
`0794d8c1cb323717a167a5855d7847d9fac2df06285e31807d3ac8de017d3ca2`.
Use only the model-457 inputs documented above. Different drivers,
schedules or game versions require fresh alignment checks.

In `wt-6cf107c9-af9/dist/23-skid-cost`, the retained manifest
`SHA256SUMS` (`f959c1c9`) verified all 996 listed inputs and outputs.
The folder contains 107,136,970 bytes including that manifest. The raw
streams are under `measured/{4,1,2,5}`. The 14-file source overlay and
pinned Git archive reproduce every entry in the 627-file source manifest.
The checked-in reductions and both release check tables reproduced byte
for byte. Generated source scratch and duplicate reductions were removed.
