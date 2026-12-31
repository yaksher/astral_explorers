# Resuming a private crash tick

**Offline experiment for `23-crash-slices`.** The [plan](PLAN.md)
uses the `e786fb05` game tree (models 457/458) before the separate
crater floor revision. The checked-in game, recordings, saves and
worker scheduler are unchanged. [Release pilot](#release-pilot) ·
[Measured work](#measured-work) · [Modeled publication](#modeled-publication-at-60-hz).

## What actually yields

[The patch](service.patch) makes the normal real-time path from
`Session::tick` through `Workspace::propagate` resumable. The
[driver](gate.rs) owns a boxed private writer and one pinned future per
in-flight tick. A service request polls that future once. The caller
gets the writer back only on completion. There is no executor, waking
timer or lock around the suspended state.

A unit begins at the top of a propagation iteration. It can perform
a new sweep, shorten a failed proposal, resolve support at zero elapsed
time or accept motion. Its local variables survive in the same future.
They include the retry and drag limits, contact phase, short-chord and
repetition history, passive tail, deadlines and the outer release and
leak accounting. The workspace holds the same pressure history, pair
state, trial and spare. Restarting an advance at the accepted epoch
would clear several of these.

The original choice of debris pool lasts for the interval. When a
pool is active, each poll enters it once. All scoped work joins and the
installation returns before control leaves the service. The next poll
may use a different pool thread. The one-sided sweep with a privately
reserved pilot finishes synchronously since that pilot is temporarily
ahead of the fragments. A pressure solve with a detached roster also
finishes before yielding. Single-vehicle and time-warp paths keep their
ordinary atomic work. An individual expensive iteration can overrun
either service budget.

The [probe](probe.rs) compares whole-tick stock work with the sliced
writer on the same three fixtures. Both arms refresh one reusable
snapshot per complete tick with `clone_from`. No extra world copy is
made at a yield. The proof run also hashes the visible state throughout
a suspension and reads the transient starts directly from the writer,
since a display clone clears that batch. It checks synchronized ship
and debris clocks at each suspension and commit and the exact worker
and command results on completion.

[The session check](session.rs) suspends a recorded solo Saturn V
writer on two heavy ticks. It fills a bounded FIFO of 128 requests,
including neutral controls, suspension and save, and observes back
pressure on another request. No command is applied until the tick
completes. The test requires the same stop decision, recording, run
bytes, snapshot and subsequent evolution as ordinary dispatch. It
also drops an unfinished writer and its pending input and starts a
fresh mission. The four-worker run submits a broadcast with a barrier
requiring all four workers at once before resuming the job.

## Reproduce

Use a clean isolated checkout with these benchmark files, Rust and the
project's cached dependencies. Run from the repository root. The build
helper serializes Cargo, forces the local crate and build inputs dirty,
checks the dependency paths, pins each arm and removes its temporary
source overlay. The output directory must have no existing pins.
The optional argument to `proof.sh` is the `23-crash-records` directory
containing independently frozen `saturn-1` and `saturn-4` exports.

```sh
p=benchmarks/encounters/slices
d=dist/23-crash-slices
sh "$p/build.sh" stock
sh "$p/build.sh" sliced
sh "$p/proof.sh" ../wt-f0dd0bab-3fc/dist/23-crash-records/baseline
python3 -B "$p/cadence.py"
```

After an exclusive timing grant, reserve the shared build lock and
verify idle CPU, AC power, thermal status and both hashes before and
after the series. Inside that reservation use
`gtimeout -k 1s 89s sh "$p/measure.sh"` for a 90-second ceiling. Reduce
retained timings without rerunning the benchmark with
`python3 -B "$p/cadence.py" "$d/clock" "$d/proof"`.
The reducer verifies sequence, positive durations and the last public
epoch, including before the first completion. It tests ties, skipped
snapshots, an overrun and debt that persists until the input stream
ends. Grant rate zero in its output means immediate service when due.

## Exact work and recovery

[Verified rows](verified.csv) cover 1,562 committed steps in each
of six configurations (stock, grants of 32 or grants of 1, each with
one and four workers). All 9,372 rows matched the original ordered
hash, separate event hash, exact end epoch and work columns. Both stock
worker counts also matched the independent `23-crash-records` baseline.
Short stops at ticks 20, 39 and 632 stayed short. No clock was sampled
for these proofs.

| Case | Trials | Refinements | 32-unit yields | 1-unit yields | After refinement | With loads or pressure | Same epoch as prior yield |
|---|---:|---:|---:|---:|---:|---:|---:|
| Parked 500 | 3,340 | 1,088 | 48 | 3,605 | 1,078 | 2,315 | 1,500 |
| Parked 250 | 2,204 | 506 | 14 | 2,139 | 504 | 1,435 | 600 |
| Fly 120 | 4,379 | 799 | 9 | 3,905 | 796 | 3,455 | 619 |

Counts are per worker setting. The last three columns describe the
one-unit run and can overlap. A repeated accepted time is legitimate
when a failed or zero-time trial changes the next proposal. The
500 m/s tick 32 needed 209 units, including 177 trials and 104
refinements, spread over seven 32-unit grants. The longest other ticks
by iteration count were 72 units at 250 m/s tick 45 and 108 units at
fly tick 760. The loop makes progress even at a one-unit quota.

The pinned future occupies 3,376 bytes for the flight fixture and
3,608 bytes for a recorded session on this arm64 release. Each tick
allocates one such future, with no list of previous proposals or
snapshots. This size excludes the existing boxed writer and heap
storage for its ordinary solver, geometry, events and recordings.
The timing harness retains rows separately for offline analysis.

[Session checks](sessions.txt) passed at both worker counts with
1,569 yields through tick 32 at 500 m/s and 1,435 through tick 100 at
250 m/s. Both recordings were 2,164 bytes. The suspended snapshots
were respectively 157,808 and 177,965 bytes and exactly matched the
uninterrupted writer and reconstructed KMR sessions. Replaying eight
more ticks from the snapshot and tape matched the original writer.
Pausing consumed no extra tick. A dropped pending job could never
publish into the new session. The exercise uses real session calls
and a test FIFO. It does not run the desktop mailbox or LAN writer.

The binaries and raw rows are retained in the ignored
`dist/23-crash-slices/` directory of worktree `wt-80c04d83-795`.
The release executable SHA-256 values are
`f69f218a0b6b1a6b90fa437bc32f451054b7ee942acc42633c66e44fdc36fcab`
for stock and
`047b9b9256a41e921bcc972149bb517d95af7d2a98228d73d4f00b8b29dc6a92`
for sliced.

## Cost of waiting for another grant

[This synthetic check](slots.csv) isolates the scheduling cost. Give
each clock-free 32-unit grant a nominal 1 ns duration so every completion
falls just after its start. Run `python3 -B "$p/cadence.py" --slots "$d/proof"`.
Even on this effectively instantaneous solver, the 500 m/s fixture at
120 grants/s builds a backlog of eight calls. It reaches that peak on
read 42, returns to zero at read 57 and leaves a 50 ms gap between
changed views. The seven grants in tick 32 alone span six 8.33 ms
waits. At 60 grants/s, every extra grant takes the slot of a newly due
tick. The 500, 250 and fly runs need 48, 14 and 9 extra slots to drain
after arrivals stop, adding 800, 233 and 150 ms respectively. A strict
once-per-frame policy therefore cannot keep up with this workload even
before charging for the solver. These are model results only.

## Release pilot

**Keep the ordinary scheduler.** Slicing can return control between
joined trials, which gives the host a chance to retire an old world.
It did not make new poses available sooner. A fixed gap between grants
delayed input and publication. A future cancellation experiment could
resume immediately whenever there is no higher-priority work.

The six paired blocks in the [full reduction](schedule.csv) used
four workers and both pinned executables. Each line reflects the same
measured costs under one schedule. The elapsed columns are wall time
spent in the writer, including one snapshot refresh per completed tick.
The timed path did not hash state. Every timed commit matched its
clock-free exact epoch and every pending row retained the old epoch.
The independent `23-crash-records` pacing reducer agreed on all 36 raw
streams for the continuous stock and 120 Hz sliced comparisons.

### Measured work

Values are medians of the six within-run results in milliseconds.
Tick durations sum all grants for a request. The last column is the
largest individual grant across all six launches.

| Case | Arm | Whole run | Tick p95 / p99 / max | Grant p95 / p99 / max | Worst grant |
|---|---|---:|---:|---:|---:|
| Parked 500 | Stock | 452.95 | 6.72 / 15.46 / 23.11 | 6.72 / 15.46 / 23.11 | 23.63 |
| Parked 500 | Sliced | 453.03 | 6.83 / 15.63 / 23.36 | 3.96 / 4.52 / 4.70 | 5.69 |
| Parked 250 | Stock | 242.32 | 3.43 / 7.06 / 7.87 | 3.43 / 7.06 / 7.87 | 8.35 |
| Parked 250 | Sliced | 244.40 | 3.48 / 7.02 / 7.97 | 2.90 / 3.84 / 4.09 | 5.58 |
| Fly 120 | Stock | 438.90 | 1.34 / 2.29 / 10.00 | 1.34 / 2.29 / 10.00 | 10.17 |
| Fly 120 | Sliced | 438.48 | 1.33 / 2.25 / 10.06 | 1.36 / 2.92 / 6.77 | 8.67 |

Median paired change in total writer work was +0.60%, +1.16% and
−0.33% respectively. There is no reliable speedup here. Parked 500
tick 32 exceeded 16.67 ms in all six launches of both arms. Across
9,799 sliced grants one exceeded 8 ms. In block 5, fly tick 857 returned
after 8.668 ms and required another 1.202 ms to complete. This was the
only additional grant beyond the fixed count in the clock-free run.
The deadline is checked before a new iteration once some work has
run. It cannot interrupt a solver call or a pool transition.

### Modeled publication at 60 Hz

These are projections from headless work durations with ideal wakeups.
No presentation hardware was timed. Each entry is the median across
six runs. Gap measures time between **changed** views. Input wait is
the longest interval from starting a tick until its writer becomes
available for queued commands. Debt counts due calls still unpublished.
Recovery runs from first peak debt until its next return to zero.

| Case | Schedule | Repeats / unseen commits | Gap ms | Input wait ms | Peak debt | Recovery ms | Drain after last slot ms |
|---|---|---:|---:|---:|---:|---:|---:|
| Parked 500 | Stock | 1 / 1 | 33.33 | 23.11 | 1 | 50 | 0 |
| Parked 500 | Immediate | 1 / 1 | 33.33 | 23.36 | 1 | 50 | 0 |
| Parked 500 | 120 Hz | 9 / 9 | 50.00 | 51.54 | 8 | 250 | 0 |
| Parked 500 | 60 Hz | 48 / 0 | 116.67 | 101.54 | 48 | 1,266.67 | 800 |
| Parked 250 | Stock | 0 / 0 | 16.67 | 7.87 | 0 | 0 | 0 |
| Parked 250 | Immediate | 0 / 0 | 16.67 | 7.97 | 0 | 0 | 0 |
| Parked 250 | 120 Hz | 2 / 2 | 33.33 | 17.54 | 1 | 33.33 | 0 |
| Parked 250 | 60 Hz | 14 / 0 | 50.00 | 34.21 | 14 | 1,050 | 233.33 |
| Fly 120 | Stock | 0 / 0 | 16.67 | 10.00 | 0 | 0 | 0 |
| Fly 120 | Immediate | 0 / 0 | 16.67 | 10.06 | 0 | 0 | 0 |
| Fly 120 | 120 Hz | 3 / 3 | 33.33 | 26.08 | 2 | 66.67 | 0 |
| Fly 120 | 60 Hz | 9 / 0 | 66.67 | 51.08 | 9 | 7,283.33 | 150 |

The 500 m/s case at 120 Hz went 59.27 ms between publications at
worst in the median run. The obligations from earlier calls delayed
one dispatch by 133.33 ms. At 60 Hz, debt can only drain once new
requests stop. Fly block 5 needed ten extra slots at 60 Hz, versus
nine for the other blocks. The schedule model keeps all due ticks.
It excludes live catch-up resets, device input, queue processing time,
resource contention, cache cooling in pauses, display phase changes and GPU work.

### Host and limitations

The granted window on 2026-12-31 UTC used the shared build lock.
Both executable hashes matched before and after. After the other
jobs stopped, four live CPU samples showed 88.50%, 86.73%, 86.99% and
85.36% idle with no competing heavy job. The bounded run took place
at 19:12:19–19:12:33. The three live postflight readings were 68.69%,
65.87% and 62.31% idle. Power stayed on AC in mode 0 without recorded
thermal or performance warnings. Postflight background activity limits
the conclusions, especially differences of a few percent. No launch
was removed or repeated. The retained `audit/window-2/` directory
holds the preflight history, launch order and postflight checks.
The earlier sandboxed preflight exited without running a measurement.

The retained folder contains 85 files (116,358,811 bytes including
`SHA256SUMS`). The two exact binaries account for 114,317,040 bytes.
Run `(cd "$d" && shasum -a 256 -c SHA256SUMS)` to check all 84 entries.
The manifest's own SHA-256 is
`60bedcc97b98830698130487bf1e3edaac19be4189fbfa025e86eb0b9ff48921`.
