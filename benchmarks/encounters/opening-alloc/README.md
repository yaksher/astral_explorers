# Repeated damage copies at first contact

**23-opening-alloc · Offline allocation counts, model 457, dry correction
`525f8ccf`.** A trial already owns a copy of each fragment. Refreshing
the fragment's crush history normally replaces its vector of folds,
even when the destination has room for exactly that many folds. The
[private patch](reuse.patch) reuses that one allocation, copies every
fold eagerly and clones the forming set. The game remains unchanged.
There are no elapsed measurements or frame-rate estimates here.

## Whole-step result

The [plan](PLAN.md) at `728a9ace` preceded the observer. For each of four
181-target windows, take the two largest positive trial counts and two
largest positive cast counts from the [saved ranks](../copy-targets/ranks.csv)
at `6b190fb2`. Break ties toward the earlier tick. Deduplicate within
each window. Including all positive ties at each cutoff gave the same
14 targets across the four windows. These are work peaks. No elapsed
times entered selection.

The table counts every allocation, zeroed allocation and reallocation
request during the selected steps, including retries and worker activity.
The last two columns show the **net reduction in requested bytes**.
A reallocation charges its full new size.

| Schedule | Peak targets | Requests on 1 worker | Requests on 4 workers | Bytes saved on 1 | Bytes saved on 4 |
|---|---|---:|---:|---:|---:|
| Natural 500 m/s | 0, 31, 32, 39 | 26,539 → 15,573 | 30,708 → 18,948 | 20.89% | 21.48% |
| Common 500 m/s | 31, 32, 33 | 26,518 → 15,977 | 30,673 → 19,410 | 23.53% | 23.62% |
| Natural 250 m/s | 0, 1, 64 | 4,597 → 3,715 | 4,960 → 4,048 | 7.78% | 7.84% |
| Common 250 m/s | 0, 1, 65, 80 | 6,951 → 4,943 | 7,678 → 5,572 | 11.43% | 11.47% |
| Combined | 14 | 64,605 → 40,208 | 74,019 → 47,978 | 18.32% | 18.76% |

With one worker the whole reduction equalled the matching buffer's
24,397 requests and 5,156,032 bytes. With four workers it accounted for
25,981 requests and 5,581,168 bytes of the stock measurement. Other
requests fell by 60 and 35,336 bytes, all in parallel claims. The
number of matching copies itself varied from 25,981 to 25,987. Claim
order and work past an early stop can vary with the observer. Credit
only the exact-fit site with eliminating its requests. The
[full comparison](comparison.csv) keeps both totals and the signed
difference elsewhere. Across all 181 natural 250 targets, for example,
other requests rose by 72,096 bytes at four workers. The whole case
still fell from 61,877,973 to 52,909,061 bytes.

The [screen](screen.csv) uses the same measure at both worker counts.
Exact matches alone crossed 20% of requests for both 500 schedules and
common 250. Natural 250 fell short at 882/4,597 and 912/4,960. Only
the 500 schedules also crossed 20% of bytes. The next column pair
ranks remaining scopes by the smaller of their two shares. Even the
entire ground advance path at common 500 reached only 19.60% of bytes
on one worker, versus 20.35% on four. Broad method scopes can include
multiple buffers. They are upper bounds for any one buffer within them.

### What survives a trial

A warm destination is eligible only when its capacity equals the
nonempty source length. Empty, growing and shrinking requests still
use the ordinary full clone. Fresh fragments and the piloted ship's
`Ground.crush` stay on their original paths. On both worker settings
20 cold fragment requests and 20 differently sized refreshes remained
in the 14 targets, totaling 23,800 bytes. Counting all of them,
fragment crush requests fell from 24,437 and 26,021 to 40 each.
Matching requests fell to zero. The test checks the exact capacity,
mutates both sides independently, discards a mutation, copies again
and exercises a forming set spanning multiple words. The fragment
copy method also applies to warm presentation copies. No publication
or renderer cost was measured.

The largest matching destination in the peak group was 2,176 bytes.
Both arms assert that after every measured warm copy the vector's
capacity equals the source length, even on a miss. No extra capacity
is reserved. The observer also tracks allocations live at each joined
boundary. Both arms had the same maximum for every parked run. At
four workers the maxima in table order were 2,556,221, 1,621,429,
1,272,086 and 1,331,072 bytes. Individual boundaries sometimes differ,
as the [coverage table](coverage.csv) records. The count follows the
origin of each still-live allocation. Reusing one keeps its previous
origin. A zero at `fragment.fit` in the trial allocation table does
not imply an empty damage buffer.

### Where the requests occur

The [phase and disposition totals](distribution.csv) give mutually
exclusive rows **within each dimension**. Here are requested bytes on
the 14 targets across the four-worker runs.

| Innermost phase | Stock | Reuse |
|---|---:|---:|
| Snapshot | 9,481,215 | 4,409,775 |
| Advance | 69,824 | 69,552 |
| Retry and claim reset | 573,072 | 66,064 |
| Floor prediction | 4,640,656 | 4,618,176 |
| Sweeps and proxies | 521,152 | 521,152 |
| Response | 11,542,864 | 11,527,560 |
| Terrain edits | 1,553,848 | 1,553,848 |
| Other | 1,559,371 | 1,559,371 |
| **Whole steps** | **29,942,002** | **24,325,498** |

The same 14 targets include 353 accepted and 763 discarded pair
trials, 213 forward advances and 24 additional internal resets.
Four-worker allocation requests in accepted attempts fell from 23,873
to 13,833 and in discarded attempts from 42,599 to 26,598. A further
7,547 requests in each arm occurred outside classified attempts.
A shorter replay has its own disposition. Work in a reset segment
inherits a rejection by its enclosing trial. Within an attempt, the
label describes its outcome, including any parallel work it had to
undo. The observer does not label each speculative piece separately.

Natural 500 target 31 is unusual. In the earlier four-worker data it
ranked first by requested step bytes (2,936,748) and 112th by terrain
bytes (258,808). The split observer saw 3,174,500 step bytes there,
second to 32 at 3,230,880, with the same 258,808 terrain bytes.
The trial measured 2,313,420. At 31, exact matches accounted for
3,879/10,026 stock requests. At 0 it was only 246/2,404. The
[comparison](comparison.csv) includes the trial and cast selections,
their inclusive sets, the remaining targets and individual rows for
0/31/32/39 at 500 and 0/1/64/65/80 at 250 under **both** schedules.

## Controls and scope

Each arm matched work, epochs, collision counts, ordered event and
ship digests, terrain revision and encoded length on 1,452 parked
calls and 4,802 fly calls. The saved digest includes every ship, its
debris, ordered starts and TER bytes. Final TER streams also matched
byte for byte and round-tripped. Parked starts after seating. Natural
adds 1/60 s to the returned epoch. Common refills the deadline from
the previous grid point, giving extra calls at 20 for 500 and 40 for
250. Fly pitches at 120 and runs 1,200 targets, with an extra common
call at 632. The first 600 fly targets had zero edits and exactly 640
requests for 9,874,624 bytes in every run. Each one-worker stock call
reproduced its previous step request and byte totals. All terrain edit
counts and bytes matched the previous observations at both settings.

[Control records](evidence/controls.csv) cover 620 small-pair and 147
ground steps per arm and worker setting, including 8 km/s, opposed
16 km/s, misses and slow contacts. A separate test pin runs one variant
per process with an explicit stock fallback. Both match the
[169 historical files](../skid-copy/controls.sha256). New exports also
matched across all 22 scenes, including ordered contact and ship
digests and actual per-step TER bytes. Five focused capacity, roster,
cutoff and replay checks passed on the candidate at each setting.

The [probe](probe.rs) logs global allocator events in 131,072 fixed
slots, including events on threads without a tag. The largest step
used 32,687 slots, including releases and destination markers. Thread
local tags follow parallel claims. The four-worker stock peaks include
56 untagged requests for 37,648 bytes. No allocator callback formats
text or allocates. Joined steps close the gate, verify independent
totals, then reduce pointer lifetimes and write tables. Reallocation
releases the old charge and records the new size. Live and peak sizes
cover requested blocks observed since the first measured call. They
exclude untouched setup storage, allocator overhead, the observer,
and any transient overlap inside the allocator. They cannot measure
resident memory. Sites use clone fields, source lines for heap spills
and tagged method scopes elsewhere. Only the selected vector gets an
explicit destination-capacity check. Every observed warm source held
its forming set inline.

## Reproduce offline

Run from the repository root, with a fresh output directory. The
[portable evidence](evidence/manifest.csv) contains both arms' call,
site, attempt and retention tables in compressed CSV form. The reducer
reconstructs their original file hashes and checks each call against
the [immutable projection](../copy-targets/calls.csv.xz).

```sh
d=benchmarks/encounters/opening-alloc
x=dist/23-opening-recheck
mkdir -p dist
python3.14 -B "$d/test_report.py"
python3.14 -B "$d/report.py" "$x"
for file in comparison coverage screen distribution
do
    cmp "$d/$file.csv" "$x/$file.csv" || exit 1
done
```

Each output arm contains `calls.csv`, `sites.csv`, `account.csv` and
`combined.csv`. In `account.csv`, outer is the first non-generic phase
including its children. Phase is the innermost category. Lane and
status are independent partitions of the same total. Never add across
partitions. Growth bytes count the full reallocation size. Moved bytes
are the smaller size when the allocator changed the address. In the
raw sites tables, copies count warm refreshes, prior sums destination
capacities in bytes, copied sums source payload and largest is the
maximum individual refresh. In the raw attempts tables, kinds 1, 2
and 4 are pair trials, forwards and internal segments respectively.

### Fresh private observations

The [pins](evidence/pins.csv) identify the initial field screen, the
stock and trial observers with matching capacity checks, and the
separate control binary. Only the latter three enter the comparison.
Use a fresh worker checkout with a fresh `dist/23-opening-alloc`
directory and coordinate the shared target. The build helper archives
`525f8ccf` privately, checks content, refreshes the crate under the
project lock and pins before unlock. All execution below is untimed.

```sh
d=benchmarks/encounters/opening-alloc
x=dist/23-opening-alloc
bash "$d/build.sh" grants stock
bash "$d/build.sh" reuse trial
bash "$d/build.sh" controls tests
python3.14 -B "$d/run.py" "$x/grants" "$x/observed"
python3.14 -B "$d/run.py" "$x/reuse" "$x/candidate"
python3.14 -B "$d/run.py" "$x/grants" "$x/fly-stock" --cases natural-fly common-fly
python3.14 -B "$d/run.py" "$x/reuse" "$x/fly-reuse" --cases natural-fly common-fly
python3.14 -B "$d/controls.py" "$x/check" "$x/controls.csv" --run "$x/controls"
python3.14 -B "$d/pack.py" "$x" "$x/evidence"
python3.14 -B "$d/report.py" "$x/summary" --evidence "$x/evidence"
```

Four-worker claim counts and allocator addresses may vary on replay.
Keep differences in a new series. The study does not qualify a timing
window, change any live source or replace the pending terrain pilot.
