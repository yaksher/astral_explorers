# Resuming a private crash tick

**Offline experiment for `23-crash-slices`.** The [plan](PLAN.md)
uses the `e786fb05` game tree (models 457/458) before the separate
crater floor revision. The checked-in game, recordings, saves and
worker scheduler are unchanged.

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

After an exclusive timing grant, run `sh "$p/measure.sh"`. Reduce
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
