# Crash controls for model 457

`23-crash-records` freezes **2,329 completed calls in 25 cases**. One and
four physics workers agreed. This is an offline reference for comparing
service schedules, shorter trial horizons and delayed structural response.
It changes no game code. There are no new timings.

## Stock work and chronology

[All calls](stock.csv.gz) keep the producer's tick numbers.
[Work](work.csv) gives totals, nearest-rank percentiles and the first peak
for every exported counter by case. Counts measure operations with different
costs. Adding casts to trials would count some work twice.

| Case | Calls | Trials · peak @ tick | Casts · peak @ tick | Impact starts | Short call · end time (s) |
|---|---:|---:|---:|---:|---:|
| Parked 500 m/s | 181 | 3,340 · 177 @ 32 | 31,394 · 2,213 @ 32 | 1,594 | 20 · 0.350349754 |
| Parked 250 m/s | 181 | 2,204 · 57 @ 45 | 10,295 · 853 @ 0 | 466 | 39 · 0.676520141 |
| Fly, pitch at 120 | 1,200 | 4,379 · 108 @ 760 | 29,942 · 2,896 @ 633 | 316 | 632 · 10.544958610 |

Each parked run starts **after** a 1/60 s seating step. The first logged
starts occur at 0.018687239 and 0.020681675 s, with closing speeds of
411.001 and 205.527 m/s at the contact. The arguments 500 and 250 specify
incoming vehicle speeds. Fly starts at zero. All three use zero-based
calls and preserve the shortened advance. Actual elapsed simulation
times are 3.000349754, 3.009853474 and 19.994958610 s. The last calls
show 29, 25 and 12 debris bodies, with 454, 875 and 468 terrain revisions.

[markers.rs](markers.rs) reads the writer immediately after each completed
step. All starts were in the submitted interval and there were no time
reversals within any ship's batch. Cumulative root starts matched the
collision count every call. The rows keep the root count, first and last
start times and first closing speed. Ordered fingerprints cover every
ship's complete transient batch and feedback history separately. The
[feedback history](../../../src/feedback.rs) coalesces cues and evicts
entries at 96. It cannot reconstruct every internal failure. A clone
also drops undelivered impact starts. Capture the original writer.

* `state` is the unchanged [Saturn example](../../../examples/saturn_crash.rs)
  digest over serialized ships, [transient and physical values](../../../examples/common/crash_trace.rs)
  and encoded terrain. This includes `Flight.encounters`.
* `without_counts` uses a copy verified byte-identical under bincode before
  defaulting just the integer work counters in each ship's
  [EncounterStats](../../../src/intercept.rs). Coupled peak force and
  ratio, release-energy ledger and `limited` remain. Transient values
  come from the original writer. Matching this hash alone never counts
  as exact parity. The hashes use the Rust toolchain's DefaultHasher.
* `events_hash` and `starts_hash` preserve ship and batch order, including
  values within a shared epoch. Neither is a continuous trajectory log.
  Confirm any proposed change against the actual state and contact paths.

## Ground and small-craft controls

[Contact references](contacts.csv) join the stock publications to the
[accepted pair study](../high-speed/checks/split-v2/summary.csv) and
[revised crater-wall study](../strike/audit/refit/summary.csv). All 14
pair and tank step files matched the [linked hashes](../high-speed/checks/deadline/links.csv).
All eight ground logs and 147 binary snapshots matched the
[refit inputs](../strike/audit/refit/inputs.csv). These are historical
measurements of the matching controls. Matching published states alone
cannot verify an altered path through a tick.

Pair and tank steps start at zero. The [exporter](../../../src/intercraft/fast_pair.rs)
records bincode flight digests, start counts and cumulative hits. The
490-step 8 km/s preset first logs a hit on step 479. Pair warp requests
10/60 s on step 0 and stops at 0.01875 s. The remaining calls request
1/60 s. Ground ticks start at one and use the [ordinary pilot clock](../../../src/ground/fast_ground.rs).
Their state field is the SHA-256 of each exported flight, with terrain
revision logged separately. Ten of these 767 calls ended early. None
reported a limit. These exports do not include the full transient start
batch available in the Saturn driver.

Keep free-contact bracket, response, accepted boundaries and publication
times separate. `logged_closing` is in m/s. Deadlines are the free upper
endpoint plus one or two 1/60 s ticks. `publication_*` gives the first
ordinary publication at or beyond that deadline, however late. Blanks
mean unavailable or inapplicable. A clear pass has no recovery deadline.

* Pair `peak_hi_m` includes sampled internal, pre-cut and released pairs.
  Opposed craft close at 16 km/s and reach 171.854 mm internally versus
  155.886 mm published. The preset reaches 159.901 mm. At two ticks the
  12 positive pair paths have [conditional bounds](../high-speed/checks/deadline/bounds.csv).
  Only head, bulk and opposed are sampled exactly at both deadlines.
  `next_upper_*` is the first [observed boundary](../high-speed/checks/split-v2/targets.csv)
  at or after the deadline. The preset target is 8.032533243 s, published
  at 8.033333333 s.
* Ground `selected_m` and `patch_m` are minimum signed gaps. Negative
  means submerged. The lunar normal strike reaches 20.450 mm on the
  selected grid, oblique reaches 129.408 mm there and 130.473 mm on the
  patch. The five fast strikes have positive [conditional radial bounds](../strike/audit/refit/recovery.csv)
  at both deadlines. These assume a slope envelope and a displacement
  allowance. Continuous peaks remain unresolved.
* The two 0.5 m/s lunar controls pass the 0.18 mm solver skin. Their
  full-field checks remain open. The [independent support audit](../lunar/support/)
  measures 0.875 mm of landing immersion. Keep the original 0.05 mm
  slow pair threshold and inspect both terrain and patch. Do not apply
  the fast-impact allowance to either slow test.

## Reproduce or compare

Use Python 3.10+ from the repository root. The stored controls and tests
are self-contained. The original verification and recorded marker paths
below refer to the project Mac. Leave both intact.

```sh
r=benchmarks/encounters/crash-records
v=../wt-cfd75277-b8e/dist/flight-a867a39d/verification
d=../wt-f0dd0bab-3fc/dist/23-crash-records/baseline
python3 -B "$r/test_records.py" -v
python3 -B "$r/records.py" --saturn "$d/saturn-4" --natural "$v/parity/four"
python3 -B "$r/records.py" --saturn "$v/parity/saturn-1" --plain --natural "$v/parity/one"
```

For a candidate substitute its own data directories. Select cases with
repeated `--case 500`, `--case 250` etc. Without filters the checker requires
every case for each supplied directory. It exits nonzero on missing rows,
bad clocks, a limit or any mismatch and lists the first difference and
changed count per field. `--plain` compares the archived trace and work
format only, including the nine-decimal time. The full check also requires
exact round-trip epochs and the separate marker file.

The linked worktree HEAD `0ab23da9` equals `e786fb05` outside
`.conductor`. Relative to `a867a39d`, only Wren documentation and tests
changed under examples, tests and src. The library and game used the
same production sources and assets. We reused both signed-release
verification exports and reran just the Saturn cases with a clock-free
observer on Rust 1.101.0 arm64. The new work and full trace files matched
the archived bytes on both worker counts. The pinned observer executable
has SHA-256 `3eef8ebd3c18e1dd3a5e3e1b3cdb04089a358b27a73258128347bba369c4965a`.

For a fresh observer run, [capture.sh](capture.sh) creates a temporary
example from the stock source, checks fresh compiler paths, pins the
binary under the shared build lock, removes its temporary example and
runs with private data directories. It requires a new capture name.
Use the existing marker folder directly to rebuild the tables without
a compile. The release manifest check covers every consumed archive file.

```sh
bash "$r/capture.sh" repeat
out=dist/23-crash-records/repeat
python3 -B "$r/freeze.py" "$v" "$out" "$out/checked"
for name in stock.csv.gz work.csv contacts.csv; do
    cmp "$r/$name" "$out/checked/$name"
done
```

The matching natural controls can be exported with a private release
library test binary, `ASTRAL_PHYSICS_THREADS` set to 1 or 4, stock
parts, isolated HOME, TMPDIR and XDG_DATA_HOME, and `FAST_TIME`,
`GROUND_CASE` and imported parts unset. Use a new directory per run.
Bound the process externally to catch stalls, as in the retained
`verification/parity.py`. The ground test exports all eight subdirectories.
Repeat the second command for each of the 14 names in `records.PAIRS`.

```sh
GROUND_OUT="$fresh" "$lib" flight::ground::fast_ground::fast_ground --exact --test-threads=1
mkdir "$fresh/$case"
FAST_PAIR="$case" FAST_OUT="$fresh/$case" "$lib" \
  flight::intercraft::fast_pair::export_fast_pair --ignored --exact --test-threads=1
```

## Protocol for experiments

1. Keep parked 500 and 250 as separate primary workloads. Include fly
   and report smaller controls individually. Pin content, revision,
   toolchain, binary, worker count and effective inputs. Count rejected
   work and waits. A stall, skipped hit, new limit, extra clear-case hit
   or missing call fails the run, including at warp.
2. Resumption must reproduce every full state, start and cue in order,
   advance all bodies to a common epoch and publish only once per
   completion. Check pending input, cancellation, restart, save and
   replay separately on the writer. A horizon change can alter counts.
   Report *both* hashes and any marker differences. A new duration law
   needs a separate comparison at equal physical times. Include first
   impact, first damage, topology, persistent loads, mass, momentum,
   energy and any residual work at the end. If epochs diverge, use
   independently recorded common boundaries or bracket the comparison.
   Same call numbers cease to establish equal progress.
3. Recheck changed motion against accepted internal poses before and
   after cuts and edits, source membership, free-touch bracket and
   deadlines. Apply the 100 mm preference and brief 300 mm ceiling only
   to fast contact, with strict recovery by two ticks. Distinguish
   observed samples, open intervals and conditional bounds. A later clean
   publication cannot clear an earlier unresolved deadline.
4. Time only with an isolated grant. Use ordinary release binaries with
   diagnostic captures off, counters checked outside the measured span,
   matching publication copies, four physics workers and separate
   warmups. Randomize 60 matched process pairs, 30 of each order, for
   10,860 calls per parked arm and 72,000 per fly arm. Keep first-use,
   control, pilot and confirmation series separate. Report per-process
   total, p95, p99, maximum and tick, every interval over 16.67 and
   33.33 ms, paired block-bootstrap intervals and order effects. Preserve
   unresolved runs. Short controls have insufficient tail coverage.
   [Adoption](../../../design/validation.md#when-to-adopt-a-faster-path)
   needs demonstrated end-to-end p95 gains of at least 10% with at most
   5% stress p99 regression. Headless work or service times alone cannot
   establish that result.

### Service pacing cross-check

[pacing.py](pacing.py) consumes a single captured sequence with header
`tick,slice,elapsed_ns,committed,epoch_s`. Tick and slice start at zero,
`committed` is true only for the last service of each call. Use the
round-trippable **last public time** on every row. For a saved series run
`python3 -B "$r/pacing.py" 500 sliced "$series"` or select `stock` for the
continuous writer. This checks epochs against the frozen calls. Pair
it with full untimed state and marker parity before interpreting cost.
Add `--timeline output.csv` to save each read's released and completed
call counts, visible tick (−1 before the first completion), simulation
time, repeats, skipped views and debt. Simulation debt is the difference
in actual reference epochs between released and completed calls. This
keeps early stops visible instead of charging a full tick for each.

One request arrives at time zero, then every 1/60 s. The initial state
is visible at zero. Stock dispatches as soon as both release and the
prior completion allow. Sliced service takes the first free 120 Hz
grant and runs to the measured return, including any overshoot of the
8 ms quota. Occupied grants are skipped. At each 60 Hz read, publish
ties first, count only requests due strictly before the read, and show
the newest complete state. Drain all outstanding requests. No debt
is discarded.

Report summed busy time, service and full-call tails, gaps between
commits and between distinct visible states, repeated reads, unseen
commits, peak overdue calls, consecutive frames until debt clears and
extra drain frames. FIFO dispatch wait and release-to-first-view are
**input proxies** for commands queued with each request. A later view
may subsume the exact state. Actual input, compositor and display latency
require instrumented end-to-end measurements.

A synthetic test holds busy work at 16 ms across three requests.
Splitting the first 12 ms into three 4 ms services reduces peak service
cost but introduces one repeated read, one unseen commit and 8.33 ms
of dispatch wait. The longest visible gap grows from 16.67 to 33.33 ms.
This checks the reducer and makes no claim about game speed.
