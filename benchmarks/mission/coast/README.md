# Parked fragments on the Moon transfer

**Offline trial only.** The [candidate patch](parked.patch) avoided
932,347 whole-fragment copies during the transfer, 66.24% of the
baseline count. Every checked fragment state and replay matched.
In a [four-pair screen](#paired-screen), transfer p95 fell 11.97%
and total lunar flight time fell 4.82%. Several control intervals
still allow more than a 5% p99 regression. The runtime and recording
model stay unchanged.

The [independent series](confirm/) also measured lower transfer p95.
The host failed the postflight load check and two short control
intervals still cross the p99 limit. Treat those results as descriptive.

`23-coast` compares the current flight at `3ac146a2` (model 455, same
game as `517a4c4c`) with a change to the rollback copy on consecutive
free advances under time warp. The frame mass correction stays in both
arms. Neither arm changes the integration intervals or orbit evaluator.

## Which work repeated

The [original comparison](../README.md#lunar-coast-windows) used models
387 and 389. Run its two source builds with their own stock catalogue,
pin the ordinary examples, then apply `../frame-coasts-work.patch` and
rebuild. Compare the five KMR files and contact groups on each revision
and compare each uncompressed lunar work CSV with the matching
`frame-coasts-{base,candidate}.csv.gz`. The [recorded 30-pair
series](../frame-coasts-387.csv) gives a 16.1% increase in first-coast
thread p99, with a 95% interval of 12.2–21.3%. The corrected flight did
21,964 detached-pair searches there. The original did none. Both
transfer controls did 939 searches and 200,452 snapshots.

On model 455 the first coast begins after cutoff at tick 36,801.
The next 1,291 ticks, 36,802–38,092 inclusive, have 565,251 atmospheric
singleton steps, 1,618 snapshots, **zero pair searches** and no retries.
The old tick window also has no searches. The original pair-search
episode is absent from this trajectory.

The transfer from the tick after the third cut through Moon entry
(59,129–61,302) has 201,086 snapshots and 945 pair searches.
86 sweep attempts requested refinement. No fragment shortened a forward
trial. From 59,586 through 59,823 alone, five parked objects and two
moving objects generated **991,825 parked copies** with no pair search.
That run of free advances accounts for the entire transfer reduction.

| Model 455 interval | Snapshots | Full copies, stock → trial | Pair searches | Rejected sweeps | Piece steps |
|---|---:|---:|---:|---:|---:|
| First coast, original ticks | 1,710 | 8,550 → 8,550 | 0 | 0 | 565,619 |
| First coast, after cutoff | 1,618 | 8,090 → 8,090 | 0 | 0 | 565,251 |
| Transfer, original ticks | 201,173 | 1,407,973 → 475,626 | 963 | 87 | 402,107 |
| Transfer, after separation through entry | 201,086 | 1,407,602 → 475,255 | 945 | 86 | 402,173 |
| Whole flight | 349,818 | 2,307,301 → 1,201,059 | 6,410 | 103 | 1,262,962 |

The [work ledger](work.csv) includes separate columns for parked copies,
the count of searches with one detached pair and the atmospheric
singleton steps. The full flight had two earlier common epochs and seven
extra copies on those retries in both arms. No earlier common epoch
occurred in either coast window. Each of 123,469 lunar ticks matched
in all observed fields other than the two copy counts. Counts alone
cannot establish an elapsed-time gain.

After an uninterrupted solo advance, the reusable trial contains the
previous accepted state. For each thermally quiet member of a still
parked prefix, copy just the clock, position, velocity, orientation and
angular momentum changed by `follow_support`. A thermal network active at
either endpoint requires a complete copy, including any feed isolation
and failure history. The ordinary advance still runs for every piece in
roster order. The pilot sees the complete roster. The prefix count
cannot outlive one propagation call. A cold start, shortened advance,
support dependency, dock, intervening sweep, change in roster length,
vehicle topology or terrain journal prevents reuse.

## Reproduce the checks

Use isolated source trees at `3ac146a2` and the shared Cargo paths from
[AGENTS.md](../../../AGENTS.md). Set `out` to a fresh absolute path
outside the build cache. Apply `git apply -C1 "$study/parked.patch"` on
the candidate alone, where `study` is the absolute path to this evidence
directory. At each source root, with `arm` set to `base`
or `candidate`, build and pin under the same lock. Use a private home
for execution and set `ASTRAL_STOCK_PARTS` to that source's absolute
`content/parts.toml` path. Unset `ASTRAL_KSP_PARTS`.

```sh
mkdir -p "$out/$arm/home"
export RUSTC_WRAPPER= pin="$out/$arm"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" sh -ec '
  touch -c src/lib.rs examples/mission_replay.rs examples/saturn_crash.rs
  cargo build --frozen --release --no-default-features --example mission_replay --example saturn_crash
  cp "$CARGO_TARGET_DIR/release/examples/mission_replay" "$CARGO_TARGET_DIR/release/examples/saturn_crash" "$pin/"
'
(
export HOME="$pin/home" ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
unset ASTRAL_KSP_PARTS
"$pin/mission_replay" "$pin/replay" > "$pin/replay.log"
python3 -B benchmarks/mission/replay_events.py "$pin/replay.log"
for f in lune formation closing impact avoid; do
  cmp "$pin/replay/$f.kmr" "benchmarks/mission/$f.kmr" || exit 1
done
grep ContactGroup "$pin/replay.log" | cmp benchmarks/mission/contacts.txt -
for n in 1 4; do
  export ASTRAL_PHYSICS_THREADS="$n"
  for v in 500 250; do "$pin/saturn_crash" --trace parked "$v" 181 > "$pin/$v-$n.csv"; done
  "$pin/saturn_crash" --trace fly 120 1200 > "$pin/fly-$n.csv"
done
)
```

Both releases passed the five tape and contact comparisons and six
guided milestones, including Moon entry at 61,302 and touchdown at
123,469. Each completed 80 replay runs and 128 restores at 24, 60, 120
and 144 Hz with 1, 2, 4 and 8 playback workers. Compare corresponding
Saturn trace CSVs across workers and arms. All 1,562 per-tick digests
matched at one and four physics workers.

Run the following in a candidate build shell. All eight Rust checks
and 39 Python tests passed. The two new cases compare serialized worlds
against full copies through thermal failure, an early crater, a cold
restore, a changed terrain journal and buffer length, wake and immediate
release. The hot and cold prefix case uses both one and twelve moving
pieces so the larger fixture can run on the debris worker pool.

```sh
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" sh -ec '
  touch -c src/lib.rs
  cargo test --frozen --no-default-features --lib -- parked_warp_prefix t05_dry_debris t04_torn_member t04_central_load --test-threads=1
'
python3 -B -m unittest discover -s benchmarks/mission
```

In fresh build shells, make separate diagnostic copies with the [shared
counters](counts.patch) and the matching [stock](base-forward.patch)
or [trial](candidate-forward.patch) addition. Use
`git apply --recount -C1` on both patches in order. Rebuild and pin only
`mission_replay` under the lock in `$out/$arm-counts`, then record
with `--record-only`. Repeat the tape and contact comparisons. The
trial observer checks the serialized state against the accepted piece
after each refresh. These binaries are never timed.

```sh
python3 -B "$study/work.py" \
  "$out/base-counts/replay/lune-work.csv" "$out/candidate-counts/replay/lune-work.csv"
```

Counts include attempted work. A snapshot is a full or refreshed
rollback buffer, and a copy is a whole fragment cloned into it.
`parked` is the parked subset of those copies. Separate columns count
earlier common epochs and the extra full fragment copies for those
retries. `rejected` counts sweeps retried after a roster change or
a shorter search request. `forward` includes unswept rollback advances.
The [reducer](work.py) checks every other column for equality per tick,
including the clock, warp selection, refinements, searches and piece steps.
The lunar roster stays below the ten-active-piece parallel threshold.
These diagnostic thread-local counters apply to the lunar mission only.

## Paired screen

The first slot on 2026-12-29 UTC acquired the shared lock at 23:45:04.
An unrelated host process used 323.2%, 324.2% and 273.4% CPU in the three
preflight samples. The runner released the lock before warmup.

On 2026-12-30 UTC the lock covered 00:11:45–00:12:37, including
collection from 00:11:49. The M3 Max (36 GiB, macOS 27.2.1, arm64)
was on AC with nominal thermal state and 94,093,492 KiB free. Three
samples one second apart found no competing project workload and a
maximum of 26.9% CPU for any one process. The four ordinary release
hashes matched before and after the [40 launches](pilot/order.csv).
All ten mission processes matched the five reference recordings, phase
events and contact groups. The other 30 repeated every non-clock
Saturn field across arms and blocks. Block zero is warmup.

**Elapsed savings, % [paired 95% interval].** Positive values mean
faster. Each row compares four process pairs. The old and event-aligned
tick ranges overlap, so they give two views of the same flights.

| Model 455 ticks or case | Total | p95 | p99 |
|---|---:|---:|---:|
| First coast 36,710–38,000 | −0.692 [−2.763, 0.710] | −2.110 [−4.350, 0.895] | −1.368 [−3.116, −0.321] |
| After cutoff 36,802–38,092 | −0.696 [−2.769, 0.713] | −2.110 [−4.350, 0.895] | −1.368 [−3.116, −0.321] |
| Transfer 58,892–61,133 | 11.295 [9.035, 11.768] | 12.038 [10.303, 12.914] | 8.079 [4.727, 8.122] |
| **After separation 59,129–61,302** | **11.312 [9.052, 11.780]** | **11.973 [10.277, 13.010]** | **8.124 [4.721, 8.204]** |
| Whole lunar flight | 4.820 [3.316, 5.525] | −1.004 [−2.234, 0.671] | −0.743 [−4.656, 0.586] |
| Parked 500 m/s | −0.081 [−0.334, 0.049] | 1.138 [−3.444, 2.666] | 1.667 [−0.365, 3.810] |
| Parked 250 m/s | −0.159 [−0.393, 1.361] | 0.187 [−1.188, 1.770] | −0.790 [−1.046, 1.836] |
| Flyby 120 m/s | 0.090 [−1.759, 0.432] | −0.787 [−1.921, 2.014] | 1.166 [−0.517, 4.572] |
| Parked 500 from tick 30 | −0.047 [−0.859, 0.240] | −0.291 [−1.423, 1.310] | 1.667 [−0.365, 3.810] |
| Parked 250 from tick 30 | −0.138 [−0.236, 0.469] | 0.187 [−1.188, 1.770] | −0.954 [−6.489, 1.327] |
| Flyby 120 from tick 30 | 0.098 [−1.753, 0.434] | −0.451 [−1.880, 0.471] | 0.319 [−5.177, 4.859] |

Median transfer p95 fell from 6.192 to 5.445 ms and p99 from 7.021 to
6.464 ms on the aligned window. The calling thread also saved 11.972%
[10.277, 13.010] at p95 and 8.125% [4.721, 8.204] at p99. Whole-flight
elapsed totals were 3.752 and 3.558 s. Ticks 59,586–59,823 alone
accounted for about 0.167 s of the difference in medians. First-coast
copies did not change and its p99 rose about 1.37% on both clocks.
This pilot cannot attribute that change to the earlier frame correction.

**Worst measured ticks.** Each cell shows the largest elapsed time in
ms and the tick that produced it across blocks 1–4. Only parked 500
exceeded 16.67 ms, once at tick 32 in every measured run of both arms.
No tick exceeded 33.33 ms.

| Case | Stock | Trial |
|---|---:|---:|
| First coast, either window | 4.255 at 37,270 | 4.429 at 37,245 |
| Transfer, either window and whole lunar flight | 7.880 at 59,587 | 7.757 at 59,588 |
| Parked 500 m/s | 23.841 at 32 | 23.541 at 32 |
| Parked 250 m/s | 8.056 at 0 | 7.898 at 0 |
| Flyby 120 m/s | 10.045 at 760 | 9.969 at 760 |

The [per-process summaries](pilot/blocks.csv) and [paired estimates](pilot/effects.csv)
include both mission clocks, the four short encounter controls, the
diagnostic windows and both Saturn cuts. The short formation and
avoidance controls also leave p99 regressions above 5% possible.
For four pairs the bootstrap interval spans the observed extreme
paired changes. Recheck all 140 estimates from the summaries with
`python3 -B benchmarks/mission/coast/pilot/check.py`. This enumerates
all 256 ordered resamples per estimate. The private raw series is in
`wt-ace11f58-3ba/dist/23-coast/pilot`, with sibling `preflight-2` and
`report`. Repeating the reduction with Python `-O` matched both CSVs
byte for byte.

### Collection and reduction

After exclusive clearance, run the ordinary pinned examples with four
physics workers. The [driver](paired.py) keeps the raw series locally
and discards one warmup per arm and case from estimates. Each process
runs the five missions, or one Saturn case. Arm order is balanced and
shuffled independently by case, and the order of cases varies by block.
The first pair count selects mission blocks and the second selects
blocks for each of the three Saturn cases.

```sh
# Inside the shared lock, after checking for competing builds and CPU load
python3 -B "$study/paired.py" capture "$out/pilot" "$out" 4 4
# After release
python3 -B "$study/paired.py" reduce "$out/pilot" "$out/report" 4 4
```

Every measured recording and contact group must match the checked-in
files. All phase logs must repeat and Saturn rows must match after
removing elapsed time. Rank percentiles within each fresh process.
Savings are the median paired 100 × (1 − trial / base). The 95% intervals
use 10,000 whole-pair bootstrap resamples. Report mission elapsed and
calling-thread CPU clocks separately. The Saturn example gives elapsed
time only. Its full series includes the first tick and a second summary
starts at tick 30. Record the largest tick and counts above 16.67 and
33.33 ms. None of these measurements includes rendering.

The aligned transfer is the affected trace. Whole flight, first coast,
short encounter missions, both parked Saturn speeds and the flyby are
controls. The two runs with more than 500 snapshots per tick
(59,586–59,823 and 66,934–66,975) are diagnostics. A four-pair pilot
cannot settle the [10% p95 gain and 5% p99 regression
limits](../../../design/validation.md). Use a fresh independent series
for any confirmation.
