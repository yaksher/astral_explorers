# Repeated collision work on two Saturn Vs

`23-fast-work` and `23-fast-patch` · The two exact caches together reduced
paired median total time by **6.10% at 500 m/s** and **4.16% at 250 m/s**.
At 500 m/s the number of ticks over 16.67 ms fell from 24 to 12 across
12 blocks. Tick 32 still exceeded budget every time. The paired p95 gains
of 3.54% and 4.41% fall short of the 10% qualification target. This is
a pilot measuring headless physics. No presentation or GPU time is included.

## Four-arm pilot

Each value in ms is the median of the corresponding within-process statistic
over twelve measured blocks. The max column is the single largest step over
those blocks. The last two columns count all steps above the stated thresholds.
The parked cases use two full lunar stacks and the fly control uses one.

| Case | Arm | Total | p95 | p99 | Peak | Max | Worst tick | >16.67 | >33.33 |
|---|---|---:|---:|---:|---:|---:|---|---:|---:|
| 500 | stock | 506.773 | 7.650 | 17.073 | 25.351 | 25.783 | 32 | 24 | 0 |
| 500 | cache | 492.882 | 7.626 | 16.698 | 24.771 | 28.516 | 32 | 19 | 0 |
| 500 | patch | 491.334 | 7.412 | 16.767 | 24.608 | 25.188 | 32 | 19 | 0 |
| 500 | both | 476.700 | 7.361 | 16.294 | 24.129 | 25.277 | 32 | 12 | 0 |
| 250 | stock | 258.586 | 3.673 | 7.275 | 7.763 | 8.070 | 0 | 0 | 0 |
| 250 | cache | 253.359 | 3.551 | 7.147 | 7.827 | 8.117 | 0 | 0 | 0 |
| 250 | patch | 254.397 | 3.572 | 7.163 | 7.708 | 7.850 | 0 | 0 | 0 |
| 250 | both | 248.323 | 3.515 | 7.085 | 7.689 | 7.777 | 0 | 0 | 0 |
| fly | stock | 446.669 | 1.377 | 2.169 | 9.842 | 10.353 | 760 | 0 | 0 |
| fly | cache | 446.206 | 1.370 | 2.160 | 9.848 | 10.447 | 760 | 0 | 0 |
| fly | patch | 442.393 | 1.362 | 2.141 | 9.723 | 10.092 | 760 ×11, 633 ×1 | 0 | 0 |
| fly | both | 441.455 | 1.351 | 2.148 | 9.719 | 10.050 | 760 | 0 | 0 |

The following are fixed zero-based ticks. A floor rejection is a sweep stopped
in the fragment floor probe. A later onset discovered by first_sweep is a
separate reason. The [tick records](ticks.csv) give all trials, refinements,
casts, batches, final times, debris, hits, part losses and terrain revisions.

| Case | Tick | Trials | Floor rejects | Stock ms | Both ms | Paired saving | Interval |
|---|---:|---:|---:|---:|---:|---:|---|
| 500 | 32 | 177 | 97 | 25.351 | 24.129 | 4.44% | 2.87–5.18% |
| 500 | 33 | 147 | 78 | 17.073 | 16.294 | 4.01% | 3.16–7.09% |
| 250 | 45 | 57 | 0 | 7.275 | 7.085 | 2.73% | 0.91–3.86% |
| 250 | 101 | 44 | 22 | 4.311 | 4.065 | 5.28% | 2.77–6.94% |
| 250 | 102 | 40 | 21 | 3.928 | 3.748 | 4.98% | 0.67–5.88% |
| fly | 760 | 108 | 0 | 9.842 | 9.719 | 1.24% | 0.51–2.69% |

Use [blocks.csv](blocks.csv) for every run and [changes.csv](changes.csv)
for paired comparisons. Each arm ran in its own process with four physics
workers. After one warm-up block, the four launch orders rotated a Williams
square across twelve blocks. The case order rotated too. Within a block,
savings are 100 × (1 − candidate / reference). We report the median of
those ratios and order statistics 3 and 10, a nominal 96.14% sign interval
under independent blocks. Step quantiles use nearest rank. Metric counts
use absolute tick differences. The full-run savings intervals are 5.03–6.44%,
2.19–4.41% and 0.07–2.43% for 500, 250 and fly respectively. The p95
intervals are 2.47–5.35%, 2.59–5.18% and 0.02–2.53%. Order balancing
cannot rule out clock drift or system effects. This does not replace the
randomized 30-block and 10,000 warm frame check in design/validation.md.

The earlier, separate `first` cohort alternated stock and depth-only arms
over twelve paired blocks after warm-up. Its total savings were 3.01%,
2.06% and 0.34%. The 250 peak barely moved (−0.06%) and fly p95 was
−0.19%. Keep these runs separate from the four-arm trial.

## Work and parity

On baseline `4d371a116782c2a6d87f27c48b97ba2ba857f063`, the ground
and motion advance used about 60% of the sampled internal fragment work at
500, 55% at 250 and 44% on fly. That includes force integration and ground
search. The diagnostic phase sums overlap across workers and include clock
overhead. No release speed comparison uses their durations.

| Case | Trials | Full | Prefix | Zero | Floor | Onset | Unresolved | Support | Internal replays |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 500 | 3340 | 2032 | 195 | 63 | 881 | 152 | 16 | 1 | 38 |
| 250 | 2204 | 1544 | 122 | 44 | 370 | 103 | 20 | 1 | 12 |
| fly | 4379 | 3267 | 124 | 198 | 377 | 403 | 10 | 0 | 9 |

[Trials](trials.csv) distinguish private fleet replays from outer
rejections. The same free debris slot actually started motion on the
immediately shorter retry 17,955 times out of 74,550 visits at 500, 5,693
out of 40,134 at 250 and 8,267 out of 44,323 on fly. These include
speculative worker claims, count a slot once within an outer trial and
exclude prefix publication. No initial force, thermal result, trajectory
or contact was reused.

- **cache** is `318120956137301088333ac7f00619d9ef4fb64b`. Each thread
  retains two terrain snapshots with a weak journal handle and 256 exact
  depth entries per snapshot. A warm entry still applies the supplied
  base height and body clamp.
- **patch** is the independent delta `31812095..e1bf8493` applied to stock.
  Each thread holds two tables of 128 tangent sphere offsets. Body, the
  bits of all three position components, epoch and radial clearance must
  match. Terrain identity is checked separately. The caller still chooses
  solid or water and resolves current geometry, gear, load and damage.
- **both** is `e1bf8493f77c1d6a763bfa979baaff9fb68aae8c`. On replacement
  each cache invalidates all entries of the replaced journal. A weak
  handle reserves its address even when a stroke is extended in place
  without increasing the edit count. Neither cache retains live cuts.

[Measured queries](queries.csv) include misses on all four arms. In the
combined arm plane hits were 369,841 of 697,985 at 500, 132,962 of
275,904 at 250 and 107,602 of 226,328 on fly. At 500 this cut edited
depth lookups from 3,550,920 to 2,071,764 and depth weak acquisitions
from 1,735,535 to 580, with 551 plane table replacements. Cache misses
and the number of parallel claims before a stop can vary with scheduling.
The early 256-slot shadow counters in trials.csv preceded the two-table
implementation. Use queries.csv for actual saved work.

Every arm matched all 1,562 per-tick Saturn digests and 59 secondary step
digests with both one and four physics workers. The stock digest includes
serialized ships, debris, starts, current contact state, fractures and
encoded terrain. All untimed trace rows match. Every timed run matched
every non-timing field printed by its harness. No model, orbital physics,
detection threshold, integration step or release rule changed.

## Secondary controls

These are independent one-worker release measurements. The adapter imports
the exact scene from `79a9288a` and fixture from `2866491c`, with the private
extent helper enabled for scene construction. It uses normal 1× calls at
1/60 s, direct Flight steps for pairs and Run ticks for ground. A hit may
interrupt a call. The median total per fixture inside each process covers
five steps for pair/tank, three for ground-clear and four for the other
ground cases. Two repeats per arm per block in the four-arm pilot, five
in the earlier pilot. [Small cases](small.csv) give the actual epochs,
limits and work. Repeats within a process are not independent blocks.

| Case | Stock ms | Both ms | Paired saving | Wins / 12 |
|---|---:|---:|---:|---:|
| 8 km/s head | 2.471 | 2.481 | −1.18% | 4 |
| 8 km/s glance | 16.789 | 16.808 | −0.13% | 5 |
| Glance step 2 only | 12.457 | 12.457 | 0.01% | 6 |
| 16 km/s opposed | 3.892 | 3.897 | −0.27% | 5 |
| Lunar normal | 13.849 | 13.457 | 3.18% | 12 |
| Lunar oblique | 169.406 | 157.231 | 7.06% | 12 |
| Earth intact | 0.411 | 0.395 | 4.42% | 9 |
| Lunar slow | 0.080 | 0.069 | 14.99% | 12 |

Pair-glance step 2 has 422 trials, 13,075 swept pairs, 6,926 candidates,
2,693 casts and 15 refinements on all arms. The orbital pair never uses
these terrain caches. Clear, slow and dry tank controls and the individual
step comparisons are included in changes.csv. The oblique ground case
remains slow despite the savings.

**Penetration remains unresolved.** The unchanged histories retain the
observed baseline violations. At `79a9288a`, the pair study found 240.258 mm
peak at 8 km/s head-on and 392.392 mm at ±8 km/s opposed. Newly separated
parts already overlapped at the cut. The 72.589 mm glance stayed under
100 mm at observed samples. The first available boundary at or after two
ticks was within 0.05 mm in each positive pair case. At `2866491c`, the
ground study recorded a 12.175 mm normal patch peak but 210.796 mm on
the sampled bed. Oblique reached 130.473 mm on the patch. The sampled
fast cases bracketed both deadlines clear of terrain and other parts.
The slow control retained the 0.18 mm patch skin. See the corresponding
commits under benchmarks/encounters/high-speed/{pair,ground} for first
response times, internal boundaries, sample limits and recovery epochs.
Digest parity alone cannot certify continuous paths or a 300 mm maximum.

## Reproduce

On the 14-core M3 Max, macOS 27.2.1 and rustc 1.101.0, all releases
used the frozen lockfile, no default features, release ThinLTO, one
codegen unit, one Cargo job and no incremental compilation. CPU process
snapshots before each reserved window showed normal desktop activity and
no competing build or simulation among the top 19 processes. No CPU
pinning, frequency lock or continuous isolation monitoring. UTC Dec 29
windows were 03:57:02–03:57:34 (first Saturn), 04:04:16–04:04:43 (first
secondary) and 04:10:31–04:11:55 (four-arm). The clean runs contain no
observers. No warm-up was scored.

[Executable hashes](executables.csv) identify the eight measurements.
`base` names stock. `nm` distinguished both depth layouts and checked
the plane and fixture symbols. `otool -L` showed only libSystem.B.dylib.
The retained Cargo dependency lists for both plane arms included
terrain/edits/patch.rs. The earlier no-plane dependency lists were
overwritten during export builds. The first attempted combined Saturn
build had reused a library from the depth-only fixture export. Its
dependency list lacked patch.rs and its symbol table lacked the plane
cache. Excluded SHA-256
`49d89a9b18f8d47ec2b84ff65b99b55f29149f816e9a2adae61cd3f3b1e63420`
before timing and rebuilt in a fresh target. The commands below use
different sources and targets for every build.

[release.zip](release.zip) holds original per-step CSVs, run order,
warm-ups, traces and SHA-256 identities. [work.zip](work.zip) holds
instrumented records, fixture setup functions, an observer patch and both
source deltas. The archive is usable from the baseline without enabling
either change in the live checkout. Run from the repository root with
Python 3.10+ and the baseline Git object. The reports require only the
standard library.

```sh
d=benchmarks/encounters/high-speed/work
out=$(mktemp -d)
python3 -B "$d/report.py" "$d/release.zip" "$out"
python3 -B "$d/work.py" "$d/work.zip" "$out"
for file in blocks changes ticks small trials queries; do
    cmp "$d/$file.csv" "$out/$file.csv" || exit 1
done
```

Build the primary and secondary release binaries, then compare unscored
digests before measuring. Reserve an idle host separately. All drivers set
timeouts and reject incomplete runs.

```sh
set -eu
export CARGO_BUILD_JOBS=1 RUSTC_WRAPPER= CARGO_INCREMENTAL=0
unset CARGO_TARGET_DIR
for a in stock cache patch both; do
    mkdir "$out/$a"
    for mode in saturn small; do
        dir="$out/$a-$mode"
        python3 "$d/export.py" "$dir" "$a" "$mode"
        if [ "$mode" = saturn ]; then exe=saturn_crash; else exe=fast_work; fi
        (cd "$dir" && cargo build --offline --frozen --jobs 1 --release --no-default-features --example "$exe")
        cp "$dir/target/release/examples/$exe" "$out/$a/"
    done
done
python3 -B "$d/check.py" "$out"
python3 -B "$d/four.py" "$out/four" "$out/stock" "$out/cache" "$out/patch" "$out/both"
```

To repeat the first pilot use paired.py and secondary.py separately with
an empty output path and paths to the two corresponding executables. Pass
`time` before the output path for secondary.py. The pinned Saturn inputs are
`parked 500 181`, `parked 250 181` and `fly 120 1200`. Repeat the Rust
checks in each export with the following filters.

```sh
(cd "$out/both-saturn" && CARGO_PROFILE_TEST_OPT_LEVEL=0 cargo test --jobs 1 --offline --frozen --no-default-features --lib -- terrain::edits t05_dry_debris a_projection_through an_earlier_remote_fracture fleet_probe t02_short guided_landing --test-threads=1)
```

For diagnostic reruns use export.py with `stock observer` or any arm and
`counts` in a new directory. Build saturn_crash with `--profile play`
instead of release. In counts mode also build fast_work and set
`CARGO_PROFILE_PLAY_OPT_LEVEL=1`. Use check.py with that build's
`target/play` example binaries or rerun the individual trace commands.
Capture stderr independently. The observer labels trial records by tick.
After the tag the trial columns are start seconds, attempted seconds,
outcome, proposed span seconds, debris, pairs, visited body pairs, proxies,
shape pairs, charged casts, narrow queries, fleet advances, then diagnostic
ns for broad phase, snapshot, advance, sweep, pilot, companions and debris.
The slots record contains two bit masks of visited bodies. The pieces record
sums setup, torque, burn setup, heat prediction, motion, frame, commit,
wear and contact ns, followed by arc count. Early returns can omit phase
samples. The original trial-only probe is probe.py. Counts mode adds one
work record per outer call in queries.csv column order.

Original build logs, binaries and raw exports remain in
`/private/tmp/astral-23-fast-work-4d371a11-b7b/target`. The separate source
and evidence records retain the timing failures and unchanged physics limits.
