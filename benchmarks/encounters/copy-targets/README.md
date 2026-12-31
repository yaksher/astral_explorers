# Which crash targets benefit from shared terrain pages?

**23-copy-targets · Offline counts on model 457.** Terrain page sharing
reduced the bytes requested by edits on both parked Saturn V collisions.
The largest share came from repeated edits well after the first burst.
In each 1,800-target parked case, the 18 targets with the most trials
accounted for less than 0.14% of the reduction. Selecting by casts
instead gave less than 0.26%. These counts establish where allocation
changed. They cannot establish elapsed savings, stall severity or frame
rate. The [storage change](../skid-copy/pages.patch) remains offline.

## Where the reduction occurred

Each number below is **stock minus pages**, in requested edit bytes.
Opening, middle and late partition the run. The first 181 overlap the
first two columns. Edit request counts, requested bytes and cloned
payloads agreed at one and four workers. Reallocation moves varied.

| Case | 0–59 | 60–599 | 600–1799 | First 181 | Full 1,800 | Late share |
|---|---:|---:|---:|---:|---:|---:|
| Natural 500 | 3,568,464 | 738,507,060 | 1,954,047,872 | 50,515,192 | 2,696,123,396 | 72.48% |
| Common 500 | 2,442,916 | 335,516,148 | 1,113,935,640 | 18,247,400 | 1,451,894,704 | 76.72% |
| Natural 250 | 1,656 | 184,587,720 | 938,944,008 | 3,923,312 | 1,123,533,384 | 83.57% |
| Common 250 | 1,656 | 192,365,424 | 473,074,168 | 4,635,096 | 665,441,248 | 71.09% |
| Natural fly | 0 | 0 | 20,326,184 | 0 | 20,326,184 | 100% |
| Common fly | 0 | 0 | 13,059,004 | 0 | 13,059,004 | 100% |

The [phase totals](phases.csv) include both arms, allocation and growth
counts, cut and index payloads, full-step requests, and the number of
targets where pages requested fewer or more bytes. Each schedule has
its own trajectory. Natural adds 1/60 s to the last returned epoch.
Common advances the previous deadline by 1/60 s and refills it after
a short advance. Parked starts after seating. Fly pitches at 120.
Common 500 has two calls at 20 and 1543, common 250 at 40, and common
fly at 632. All four extra calls count toward the original targets.

## The opening collisions

Rank each window separately by summed trials, casts, stock query visits
and potentially skippable visits. Take the largest 1%, rounded up, with
earlier target first on ties. This selects **one** of 60, **two** of
181, six of 540, 12 of 1,200 and 18 of 1,800. The [ranks](ranks.csv)
give exact ticks, scores at the cutoff, ties, and reductions for the
selected targets and the rest. Each pair below is the reduction within
the first 181, followed by the corresponding **stock edit bytes on those
same two targets**. Request counts include growth.

| Case | Trials, targets | Saved / stock | Requests, stock → pages | Casts, targets | Saved / stock | Requests, stock → pages |
|---|---|---:|---:|---|---:|---:|
| Natural 500 | 31, 39 | 276,660 / 459,032 | 577 → 464 | 0, 32 | 93,216 / 162,844 | 258 → 266 |
| Common 500 | 31, 32 | 380,672 / 646,820 | 930 → 829 | 31, 33 | 367,056 / 594,556 | 849 → 707 |
| Natural 250 | 0, 64 | 744 / 11,868 | 64 → 84 | 0, 1 | 1,168 / 5,132 | 14 → 24 |
| Common 250 | 80, 65 | 9,932 / 42,012 | 176 → 160 | 0, 1 | 1,168 / 5,132 | 14 → 24 |

Natural 500 target 31 led the opening by trials. It saved 147,404 of
258,808 edit bytes. The four-worker stock **whole step** requested
2,936,748 bytes there. Target 0 led by casts and saved only 536 bytes,
with requests rising from 35 to 54. Common 500 target 31 led both
rankings and saved 222,456 bytes. At both 250 schedules target 0 led
both rankings and saved 1,168 bytes. Natural 250 target 64 requested
424 extra bytes. The patch sometimes trades fewer bytes for more calls.

Over all 1,800 targets, the 18 busiest by trials and by casts give
the following reductions. Each denominator is the **full case
reduction** from the first table. Groups can overlap.

| Case | By trials | Remaining 1,782 | By casts | Remaining 1,782 |
|---|---:|---:|---:|---:|
| Natural 500 | 2,914,856 | 2,693,208,540 | 813,920 | 2,695,309,476 |
| Common 500 | 2,028,684 | 1,449,866,020 | 844,308 | 1,451,050,396 |
| Natural 250 | 704,836 | 1,122,828,548 | 2,914,184 | 1,120,619,200 |
| Common 250 | 154,984 | 665,286,264 | 32,652 | 665,408,596 |

For example, the natural 500 trial selection saved 2,914,856 of
4,016,928 edit bytes (72.56%). That same numerator was 9.30% of the
31,347,413 stock step bytes on those targets at four workers, and
0.108% of the 2,696,123,396 edit bytes saved over the case. These
denominators answer different questions. Step allocations include
other worker scratch and vary between observations.

### Ties

The [group totals](groups.csv.xz) include top, rest, everyone exactly
at the cutoff, everyone at or above it, and everyone below it.
`tie_min` and `tie_max` in the ranks also give the extreme reductions
possible when filling just the required slots from that tie.

* Natural 250 over 1,800 targets selects three of five tied at 21
  trials. Taking all five changes 704,836 bytes across 18 targets to
  1,056,136 across 20.
* Natural 500 late selects four of 64 tied at six trials. The chosen
  12 save 30,681,444 bytes. Other tie choices span 26,328,464 to
  39,518,748. Including all ties gives 225,164,500 across 72 targets.
* Common 250 late has **zero casts on all 1,200 targets**. Choosing
  the earliest 12 saves 10,352,432 bytes. Any 12 span 0 to 18,302,932.
  All ties give the entire 473,074,168. No cast peak exists there.

## Dense queries and ordinary late edits

The stock query observer at four workers placed natural 500 targets
460, 462, 461, 464 and 468 first by potential skips. Together they
had 42,106,172 of 89,827,834 possible skips (46.87%) and
10,519,472 of 2,696,123,396 saved edit bytes (0.39%). At one worker
the first five were 460, 462, 464, 468 and 469, saving 10,559,704
bytes. The top 18 by either query measure had zero overlap with the
top 18 by either trials or casts on natural 500 at both settings.
Natural 250 had one or two shared targets, depending on measure and
worker count. [Intersections](overlap.csv) show both raw overlaps and
those with positive scores for both measures. Zero-score ties can
produce arbitrary intersections.

To isolate routine late targets, remove the union of all four late
top groups including every **positive** cutoff tie. Leave zero scores
in place. At four workers the remaining totals were as follows.

| Case | Remaining / 1,200 | Requesting fewer bytes | Saved / late savings |
|---|---:|---:|---:|
| Natural 500 | 1,111 | 534 | 1,693,083,928 / 1,954,047,872 |
| Common 500 | 1,161 | 588 | 1,084,344,616 / 1,113,935,640 |
| Natural 250 | 1,169 | 506 | 894,181,140 / 938,944,008 |
| Common 250 | 1,174 | 390 | 445,982,276 / 473,074,168 |

Every saving in those four remaining groups still coincided with at
least one dense bucket visit. A dense visit alone does little to
isolate the largest reductions. Across the entire natural 500 run the
largest reduction was at target 646, a member of the six-trial tie
excluded above, with no casts and 10,288 visits. Edit
bytes fell from 8,195,520 to 149,112. The one-worker results are
separate. In particular, common 250 outside the late groups saved
446,524,380 bytes there.

## Accounting and controls

The [allocator probe](../skid-copy/probe.rs) counts fresh requests
(`edit_alloc`) and reallocations (`edit_grow`). Their sum is
`requests`. `edit_requested` includes the entire new size on growth.
The stream does not split that total into fresh and growth bytes.
`grow_moved` records the smaller of the old and new sizes when the
address changes. Cut, ID and bound payloads count live elements on
actual clones. Index bytes equal ID plus bound bytes. The payloads and
allocation requests overlap and cannot be added. Neither metric
measures physical copies or peak resident memory.

Natural 500 across 1,800 targets cut edit requests from 343,330 to
114,794, including growth from 35,078 to 34,440. Cut payload fell
from 771,404,080 to 3,654,720 bytes. Index payload fell from
504,491,612 to 73,695,320. Over just the first 181 the index change
was much smaller, 11,148,072 to 9,799,384 bytes. The group tables
retain every component and both worker counts.

Fly had measured zero edit bytes in both arms through target 599.
By target 1199 natural and common had saved 12,947,176 and 12,525,384
bytes respectively. Over the full runs, 23 natural and 18 common
fly targets requested more bytes on pages. The [slow controls](controls.csv)
lack an edit allocator probe. Blanks mean unavailable. The release
checks matched all 480 requests from 80 fresh 0.5 m/s drops with no
edits. All 480 tie at zero trials and casts. The independent pair,
tank, slow ground and landing controls matched 10, 10, 4 and 120
calls per worker with no bucket visits. Ground tick IDs start at one.
Their table hashes cover motion and work, with separate ground flight
payloads checked against [the original identities](../skid-copy/controls.sha256).

## Reproduce offline

Use Python 3.10 or newer with the standard library. The portable
[per-call projection](calls.csv.xz) keeps both arms, both worker
counts, all four retries per worker, original clocks and digests.
The scripts take no timings. Choose a fresh directory.

```sh
d=benchmarks/encounters/copy-targets
out=dist/23-copy-targets
mkdir -p "$out"
run=$(mktemp -d "$out/review.XXXXXXXX")
(cd "$d" && shasum -a 256 -c SHA256SUMS)
python3 -B "$d/test_targets.py"
python3 -B "$d/targets.py" "$run/tables"
for f in phases ranks overlap; do cmp "$d/$f.csv" "$run/tables/$f.csv"; done
python3 -B -c 'import lzma, pathlib, sys; assert lzma.open(sys.argv[1]).read() == pathlib.Path(sys.argv[2]).read_bytes()' "$d/groups.csv.xz" "$run/tables/groups.csv"
```

`targets.csv` in that output exposes all 21,600 target rows. The
[reducer](targets.py) first joins retries by numeric target. In the
ranks, `of_group`, `of_group_step`, `of_phase` and `of_case` divide
the same saved edit bytes by selected stock edit bytes, selected stock
step bytes, phase savings and full case savings respectively. Fractions
retain exact integers. An empty fraction has a zero denominator.
Additional groups cover targets outside all four positive top sets,
their dense subset, targets without casts or dense visits, at least
one million potential skips, and the five largest positive skip counts.

### Raw sources

The optional [importer](capture.py) reads the original
[copy pins](../skid-copy/pins.sha256) from `bb81ccd9`, including
`408695a8` and `59847f81`, and the `0ac6b1cd` query pin based on
`525f8ccf`. The only difference in game source between those two base
revisions is editor tests. The [input hashes](streams.csv) identify
each stream. Query reports are pinned to `c2741b2c`. One worker uses
serial observations with an empty pool. Four workers use serial plus
worker counts, excluding the overlapping last-loop subset. The query
observer ran separately on stock storage. The matched rows establish
trajectory alignment only. Actual query counts can vary with cache
locality and scheduling. Neither arm contains the proposed skip table.

For a raw recheck, point `copy` at the retained `dist/23-skid-copy`,
`query` at `dist/23-skid-cost/measured` and `reports` at
`benchmarks/encounters/skid-cost` from the query study. Reuse the
fresh review directory above. No builds or launches are needed.

```sh
python3 -B "$d/capture.py" "$copy" "$query" "$reports" "$run/import"
cmp "$d/streams.csv" "$run/import/streams.csv"
cmp "$d/controls.csv" "$run/import/controls.csv"
python3 -B -c 'import lzma, sys; assert lzma.open(sys.argv[1]).read() == lzma.open(sys.argv[2]).read()' "$d/calls.csv.xz" "$run/import/calls.csv.xz"
```

All 10,804 calls per worker matched by target, call, start, request,
end, work, edit revision, state digest and TER size before aggregation.
Final TER hashes, published copy totals and the four-worker query
table matched. One-worker query counts come from the separately pinned
raw captures. No timing authorization or change to the earlier
[pilot](../skid-pilot/) follows from this analysis.
