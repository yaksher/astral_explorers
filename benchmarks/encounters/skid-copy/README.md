# Terrain copies in dense crashes

**23-skid-copy · Offline experiment.** Both arms use the dry crater
floor correction from `525f8ccf`, applied to the assigned tree as
`bb81ccd9` (model 457). The game keeps its ordinary storage. The
[patch](pages.patch) changes only terrain storage, tests and iteration.
It preserves edit order, schedule, threshold values and TER version 7.

## What actually copies

In the first 181 ordinary 500 m/s calls, the starting revision summed
over calls that **grew** was 200,528. Counting every call instead gives
202,948. The allocator probe found 204 outer journal clones containing
208,261 prior cuts, plus 43 substrate clones containing 947 cuts.
One request may commit several excavations or refit a stroke at the
same revision. Of the 204 outer copies, 201 happened while draining
accepted earthworks. The 4,885 marks in 202 drains therefore did not
each cause a fresh copy. Of 7,908 terrain handle clones, 11 were empty.
The instrumented whole-trial resets in `advance_trial` accounted for
60 handles. This counter covers only its two direct resets.

A terrain handle retains the outer journal by reference. A new mark
detaches it on the first write if other strong owners remain. The
weak terrain sampling caches reserve the old address. A lone writer
with a weak cache can move the journal into a different allocation
without cloning the vectors. In this window 241 of 246 shared writes
also had weak readers. There were **zero** weak-only detachments.
The 247th journal copy came from seeding the high-energy view on the
first skid. That view retains bowls, manual excavations and connected
water while omitting the skids. Subsequent edits to it can detach a
second journal.

Three rotating `Flight::clone_from` destinations after each natural
500 m/s call added 3,600 handle copies across 1,800 calls. Publication
itself cloned zero journals. Subsequent commits had the same journal
copy counts and payloads with or without these views. This tests the
flight part of publication with retained snapshots. No renderer or
mailbox contention was present. No TER encoding occurred in any
observed step. The example's hashes, final file and round trip are
outside the counters.

## Sharing pages and buckets

The candidate retains one outer snapshot identity. Cuts are ordered
in 64-record pages. A changed page detaches, including an older page
when an extension or newly connected pool reaches back. The existing
sparse maps keep an independent reference to each cell bucket.
Appending touches the same cells in the original order. Only buckets
being changed detach. Support and mesh invalidation skip identical
pages by reference and compare differing pages from the first cut.
Reused later pages cannot hide an earlier change.

Numbers below are decimal MB over the stated target windows. Payload
covers the live elements of cut, bucket ID and sealed-bound vectors
copied by actual clones. Allocation requests include the **full new
size** on growth. These metrics overlap. Neither measures memory bus
traffic or peak resident storage.

| Case | Targets | Outer clones | Vector payload, stock → pages | Edit allocations, stock → pages |
|---|---:|---:|---:|---:|
| 500 natural | 181 | 204 | 27.88 → 10.46 | 78.69 → 28.18 |
| 500 natural | 1,800 | 1,245 | 1,275.90 → 77.35 | 2,873.40 → 177.27 |
| 250 natural | 181 | 121 | 2.09 → 0.64 | 5.40 → 1.48 |
| 250 natural | 1,800 | 1,219 | 549.99 → 33.58 | 1,197.36 → 73.83 |
| 500 common | 181 | 201 | 10.25 → 3.38 | 25.42 → 7.17 |
| 500 common | 1,800 | 1,233 | 672.54 → 42.29 | 1,546.92 → 95.02 |
| 250 common | 181 | 120 | 2.52 → 0.88 | 6.60 → 1.96 |
| 250 common | 1,800 | 961 | 310.16 → 20.56 | 711.47 → 46.03 |
| Fly natural | 1,200 | 243 | 7.58 → 2.52 | 18.05 → 5.10 |
| Fly common | 1,200 | 304 | 6.72 → 1.81 | 16.18 → 3.66 |

Most remaining copy traffic at 500 m/s comes from the buckets that
receive new strokes. In 1,800 natural requests, cut elements dropped
from 771.40 to 3.65 MB. ID and bound elements dropped from 504.49 to
73.70 MB. Fresh edit allocation calls dropped from 308,252 to 80,354.
Buffer growth calls dropped from 35,078 to 34,440. The extra indirect
accesses, reference operations, smaller allocations on reload and
hot cell copies all matter for elapsed costs.

## Coverage and accounting

[Totals](totals.csv) compare `base1` with `paged1`. Four-worker and
one-worker terrain counts agree. The [per-stream checks](equality.csv)
matched every clock, work field and state digest across the two arms
and both worker settings. Natural requests add 1/60 s to the returned
epoch once. Common requests refill each target on the original grid.
Parked starts after one seating step. Fly starts at zero and pitches
on tick 120. The two 1,800-target schedules produce different physical
histories. Within a schedule we require exact equality.

* Both arms matched the independent crater-coast windows over 10,804
  calls plus 5,400 natural calls with rotating views. Every endpoint
  TER matched and survived decode/re-encode. Fly had no edits or terrain
  allocations in its first 600 targets under either schedule.
* The ordinary test pins matched all 620 pair and 147 ground calls
  per worker setting including 8 km/s, opposed 16 km/s, misses, 3 m/s
  pairs and slow ground contacts. [Original output identities](controls.sha256)
  cover table rows and 147 ground flight payloads. In this export
  terrain is a separate world field. Ground compares edit counts and
  serialized flights. The Saturn streams include TER in every digest.
* Focused checks passed 93 tests on stock and 95 on pages at each
  worker setting. Two timing tests stayed ignored. These cover
  unchanged-revision extensions, eviction, reflooding, restores,
  supports, pending impact energy, releases and floor retries. Added
  cases check a refit on an earlier page while a later page remains
  shared, branching appends and remote flooding of a full page and
  high-energy view while preserving a dry snapshot.
* The [probe](probe.rs) uses actual Clone hooks and a System allocator
  wrapper with thread-local scope flags plus shared atomic counts. It
  drains at joined step boundaries. `edit_*` covers append and extension
  from before detachment through grid and flood updates. The `cow_*`
  and `sub_*` columns are overlapping subsets for outer or substrate
  journal make_mut and substrate work respectively. The page and cell
  detachments inside append are included in edit counts. `seeded`
  counts first-skid initialization, even when the prior history was
  empty. `shallow_bytes` estimates struct, handle table and occupied
  entry bytes, excluding hash-table slop and reference-count headers.
  `grow_moved` records the old allocation size when realloc returns
  another address. A move need not physically copy that many bytes.
  Addresses, unrelated worker scratch and whole-step allocations can
  vary. Never infer a timing result from these counts.

## Reproduce the untimed checks

Use a fresh isolated checkout of the measured baseline with this
benchmark directory present. Start in the checkout root. The build
helper exports the one primary target before entering each temporary
source tree, refreshes this crate under the shared lock, checks Cargo's
reported source paths and pins before unlock. The live game source and
private user data are never inputs. The original [pins](pins.sha256)
and raw exports live in `dist/23-skid-copy/` under `wt-b23749d4-cdc`.

```sh
d=benchmarks/encounters/skid-copy
bash "$d/build.sh" base1 observe
bash "$d/build.sh" paged1 observe pages.patch
bash "$d/build.sh" stock-tests tests
bash "$d/build.sh" paged1-tests tests pages.patch
for arm in base1 paged1; do python3.14 -B "$d/run.py" "$arm"; done
for arm in stock-tests paged1-tests; do python3.14 -B "$d/run.py" "$arm" --tests; done
python3.14 -B "$d/compare.py" dist/23-skid-copy/check
```

To repeat just the reduction on retained data, give `compare.py` a new
output directory. The independent reference option used here was
`--reference ../wt-90e808c5-73e/dist/20-crater-coast/after/windows`.
Compare `controls.sha256` and `equality.csv` exactly. Replay with the
same build to compare counters, allowing the process-dependent fields
above. This tests storage equivalence on existing trajectories. It
does not establish trajectory accuracy.

## Release checks

The [release plan](PLAN.md) uses a different pair of pins built without
allocation probes or added library counters. Their private source
trees differ only in the four terrain files of the candidate. Each
matches its corresponding test source tree apart from the new example.
All 28 clock-disabled release launches matched, including each of 11,284
accepted calls per arm and worker setting. The [release checksums](release.csv)
cover the same six Saturn schedules plus eighty 0.5 m/s nose drops of
six requests each on Earth. The four retained snapshots per Saturn case
and one slow snapshot agreed in survey, mesh, TER encoding and restore.
These reads run after the simulation so an old branch can outlive later
writes.

From the original retained data, compare all six binaries and recheck
the release captures without running a simulation. Choose a fresh file
for the second reduction.

```sh
d=benchmarks/encounters/skid-copy
x=dist/23-skid-copy
(cd "$x" && shasum -a 256 -c "../../$d/pins.sha256")
python3.14 -B "$d/verify.py" "$x/rechecked.csv"
cmp "$d/release.csv" "$x/rechecked.csv"
python3.14 -B "$d/test_reduce.py"
```

In a separate reproduction, build `stock-release release` and
`paged-release release pages.patch` with the same helper as above.
Use `python3.14 -B "$d/series.py" check --arm stock-release` and
then `--arm paged-release`. These commands disable the stopwatches.
Fresh binary hashes can differ. Timing needs a new explicit reservation.

The first host preflight on 31 December at 19:44:06 UTC stopped the
pilot before any launch. CPU idle was 68.46%, 66.40%, 69.17% and
72.45%, below the prescribed 85% in all four samples. The indexer
`mds_stores` reported 245.8% CPU. AC power, thermal warnings, free
space, pinned hashes and strict signature checks passed. The retained
`preflight1/preflight.log` has SHA-256
`780f016f42af346916d183276766426d7679ed4cfe09bf2e7bff777428c64232`.

A second reservation after the queued builds and a new clearance
also stopped at preflight, 19:51:17–19:51:22 UTC. The four samples
were 63.30%, 69.30%, 65.30% and 67.96% idle. Multiple index workers
were active. The same identity, signature, power, thermal and space
checks passed. The retained `preflight2/preflight.log` has SHA-256
`d8452592c90f1bffe0d1b4da88eafcc634e75958af87241239c9aee5f83c26e1`.

**Zero timed launches.** There is no evidence of elapsed savings or
a regression in the opening peaks, late calls, publication, reads or
reloads. Keep the patch offline. The empty 600-target fly prefix and
zero-edit drops check behavior only. They cannot bound the cost of
the additional indirections.

### Reuse the frozen pins

Work in the **original** worker checkout. Both release source trees,
the six pins, Cargo logs, raw controls, probe overlays and both host
screens remain under `dist/23-skid-copy`. For the two test trees and
two observer trees, `source.sha256` covers regular files in each build
copy. Reuse the matching stock or paged release tree's identical files
and take changed observer files from the arm's `instrumented/` folder.
These source copies are unnecessary for running the existing pins.

First verify the retained inputs without building or running any
game process. Keep the ID of each historical check, including failed
ones. Run the lightweight host check when the existing builds have
cleared. Wait for quiet indexing and no competing jobs.

```sh
# Start at the root of the original 23-skid-copy worker checkout.
d=benchmarks/encounters/skid-copy
x=dist/23-skid-copy
(cd "$x" && shasum -a 256 -c "../../$d/pins.sha256")
python3.14 -B "$d/series.py" order | cmp - "$d/order.csv"
python3.14 -B "$d/verify.py" "$x/next-check.csv"
cmp "$d/release.csv" "$x/next-check.csv"
bash "$d/host.sh"
```

Only after a new reservation is authorized, confirm that `$x/series`
is absent. Keep both earlier attempts in `preflight1/` and
`preflight2/`. In the same interactive terminal run
`bash "$d/reserve.sh"`. It queues on the shared lock. At acquisition,
tell the coordinator the UTC deadline, checks and pin identities.
Wait for explicit clearance under that lock. Enter `GO` only upon
clearance within 119 seconds. Any other input or timeout releases it.
The wrapper verifies both binaries, signatures, example, patch and
order, then takes fresh idle, power, thermal, process and disk readings.
The guard requires the four scored idle samples and a fresh directory.
Never run `series.py reserved` directly. On failed preflight tell the
coordinator immediately and retain the log without another launch.

The wrapper releases the lock at exit. Report the release immediately
even if a launch or postflight failed. Preserve the entire `series/`
directory. On a complete qualified series, run
`python3.14 -B "$d/reduce.py" "$x/results"` to verify every launch and
write the process, read and paired tables. Keep all 72 launch IDs from
[order.csv](order.csv) with `series/runs/<ID>/{calls,reads}.csv`.
