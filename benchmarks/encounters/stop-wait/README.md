# A half-period wait after a late stop

**Reject the change.** Six synthetic overruns saved 50.000004 ms on both
parked impacts and fly. In the same tests some inputs waited longer and
the reader missed more completed views. One late call suffices to exhibit
both failures. Keep the current writer. All results below are integer
calculations on archived calls. There are no wall measurements or changes
to the application.

## Two-call counterexample

Use the first two completed calls of either parked case. Resume at 0,
price the first call through publication at 20 ms and the second at 3 ms.
The first call asks to stop catch-up. Its publication at 36,666,667 ns
is past the second deadline of 33,333,333 ns. Both policies forget that
debt.

| ns from resume | Current | Shorter wait |
|---|---:|---:|
| Start call 2 | 53,333,334 | 45,000,000 |
| Publish call 2 | 56,333,334 | 48,000,000 |
| View at 33,333,333 | initial | initial |
| View at 50,000,000 | call 1 | call 2 |
| View at 66,666,667 | call 2 | call 2 |

The trial overwrites call 1. Its exact all-ship feedback fingerprint never
reaches this reader. **Every new root ID does reach it.** Call 1 holds IDs
1–40 at 500 m/s and 1–48 at 250 m/s. Call 2 holds 1–50 and 1–52.
Neither the 96-event limit nor the shortest 220 ms lifetime can remove
one by call 2.

Separately, send an inert edge at 45,000,001 ns. The idle stock writer
dispatches it immediately and publishes on call 1. The busy trial first
publishes call 2, then dispatches the edge at 48,000,000 ns. It waits
2,999,999 ns more and misses call 2. At a 60 Hz phase of 12,666,667 ns,
a reader first sees a publication incorporating it at 46,000,000 vs
62,666,667 ns. The [test](test_wait.py) also fills all 128 slots at that
instant. This failure needs neither overflow nor a tie.

## Inputs and scope

`23-stop-wait` uses only the dry, clock-disabled four-worker desktop
controls verified by `f84d44cf` on `525f8ccf` (model 457). The
[nine input pins](control.sha256) match the corresponding control entries
of `08491f6a`. The [projection](controls.csv) retains the one-based step,
actual session stop bit, decimal simulation end, original state and
all-ship event fingerprints, latest root feedback ID and root IDs first
retained at this step. The observer sees only IDs still present at a
boundary. Coalesced, rejected and already evicted cues lie outside this
set. Every input call remains in order and keeps these fields. This is a
replay of immutable commitments, without a fresh physics or save test.

| Case | Calls | Stop bits | Short tick (zero based) | Root IDs | End (s) | Final state |
|---|---:|---:|---:|---:|---:|---|
| Parked 500 | 181 | 52 | 20 | 581 | 3.022043710 | `f84c59d126257e2e` |
| Parked 250 | 181 | 34 | 40 | 612 | 3.026570702 | `214fcea475ab8a48` |
| Fly 120 | 1,200 | 78 | 632 | 817 | 19.994958610 | `0e5911985142b7cd` |

Parked starts seated at 1/60 s. Fly starts at 0 and retains the pitch edge
on tick 120. Use the desktop markers, including signed neutral yaw.
No earlier service samples, other traces or hardware clocks enter the
calculation. A short simulated return changes neither the wall cost nor
the original publication. No marker has the encounter limit set.

The [pilot](../../../src/pilot.rs) can end catch-up on a crash, landing
or contact, among other reasons. A continuing push may preserve the clock.
A wreck can keep running. The controls lack reason tags. Even the short
250 tick has a stop with no new root hit. We grant **every** recorded
running 1× stop hypothetical eligibility. This bounds the opportunities
optimistically under these prices. It does not identify actual crash
resets. A real candidate would need explicit reasons and eligibility,
including exclusion of unknown, terminal, program and warp boundaries.

## Frozen scheduling rules

The [worker](../../../src/physics_worker.rs), [epoch](../../../src/epoch.rs),
pilot and [feedback](../../../src/feedback.rs) rules match `c522446d`.
The desktop mission's extra test module and the later model numbers do
not supply new controls. [model.py](model.py) uses integer nanoseconds.

- Define `D(n,h) = (n * 1_000_000_000 + h // 2) // h`. Due is
  `epoch + D(tick,60)`. First tick is 1. An ordinary start waits until
  due or the previous publication, whichever is later. Exchange and
  the writer's post-exchange time coincide. No jitter or extra command cost.
- Stock rebases to `(published,1)` on start lag **strictly over** 100 ms,
  or a stop published **at or after** the next anchored deadline. Otherwise
  advance the index. An overdue non-stop can still catch up.
- Trial preserves lag resets and full waits on excluded stops or when
  publication is at least 100 ms from due (conservative long-stall guard).
  For other late stops set the new epoch to
  `published - (D(1,60) - D(1,120))` and index to 1. The next wait is
  8,333,333 ns once. Subsequent spacing follows the same anchored 60 Hz
  offsets as stock. Both policies drop queued debt. Neither drops a call.
- The tests straddle the deadline and 100 ms lag by 1 ns. They cover an
  overdue non-stop, a long service or wake stall, exclusions, paused step,
  resume, suspension, retirement and terminal state. Paused inspection
  has no running deadline. A successful resume starts a fresh full wait.
  These are policy checks on synthetic boundaries, without real threads.

Freeze the charge by call index before any reader or FIFO variation.
The flat profile uses 3 ms throughout. Single prices only the first stop
at 20 ms. Cluster prices the first three disjoint adjacent stop pairs at
20 ms each. All prices every stop at 20 ms. Every other call costs 3 ms.
Cluster's one-based steps are 1–2, 6–7, 8–9 at 500, 1–2, 5–6, 7–8 at 250
and 633–634, 705–706, 716–717 in fly. No charge derives from impact
severity or a measured runtime.

## Writer and queue results

[Schedule](schedule.csv) includes the two fixed wall horizons and complete
drain. H1 is 3 ms after the nominal deadline three calls after the first
stop. HN is 3 ms after the last nominal deadline, at 3,019,666,667 ns for
parked and 20,003,000,000 ns for fly. Drift is final writer publication
minus HN. Entries show stock → trial.

| Cluster | Calls at H1 | Calls at HN | Final drift (ns) | Time saved (ns) |
|---|---:|---:|---:|---:|
| 500 | 1 → 2 | 173 → 176 | 120,000,002 → 69,999,998 | 50,000,004 |
| 250 | 1 → 2 | 173 → 176 | 120,000,001 → 69,999,997 | 50,000,004 |
| Fly | 633 → 634 | 1,192 → 1,195 | 120,000,001 → 69,999,997 | 50,000,004 |

The parked one-tick goal passes. Flat produces zero resets and zero
drift, even on short simulation returns. Single saves 8,333,334 ns in
each case. All saves 433,333,368 / 283,333,356 / 650,000,052 ns in table
order. These profiles have no immediate next starts in either arm.
Every reader eventually drains all input labels and the final call.
No trial reader falls behind stock's latest step at H1 or HN or drains
later. At HN, 4,194 of 6,201 paired rows are ahead. Earlier delivery
can still omit intermediate states.

[FIFO results](fifo.csv) use identical absolute arrivals at `D(i,60)`
and 9 ms later, i from 1 through N−1. Compare no probes, command wins a
due tie (`input`), and timeout wins (`timeout`). Probes use the inert
`ResumeNode` assumption checked synchronously by the controls. A busy
writer exchanges before draining its FIFO. A drained batch at a due
start is folded into that tick. An idle batch produces a same-step
publication. Zero-cost arrivals at the same dispatch instant batch
together. The sweep peaks at three queued commands per batch. The model
rejects overflow and excludes producer blocking.

The target is the next tick after dispatch starts processing commands,
including a due tick in the same iteration. A cumulative sequence number
marks the first packet incorporating each edge. Reader acknowledgement
means seeing that watermark or a later one, an observer convention only.
There is no in-game acknowledgement of a no-op. During cluster, under
either due tie order, 352 of 360 probes in each parked case and 1,126 of
2,398 in fly target different ticks. Nine dispatch later per case, by up
to 19,333,332 ns parked and 19,333,331 ns fly. Under all-stop pricing
and input-first order, delayed-by-service probe counts rise from 180 to
206, 104 to 126 and 327 to 402. These shifts preclude inferring equivalent
real control inputs from identical saved commitments.

## Reader and feedback results

Start from the known initial view at 0. Read at positive
`phase + D(k,hz)` with k starting at zero. Sweep 30, 60 and 120 Hz
at twelve equally spaced phases plus tie phases around the first
selected stop and the following exchange in both arms (exact and ±1 ns,
deduplicated). Read order 0 precedes equal writes, 1 follows a tick but
precedes a same-time command publication, 2 follows both. Many orderings
coincide. Counts include them all and are **not probabilities**. This is
a latest-ready mailbox model. Each read takes the most recent packet
and holds that view until the next read. Multiple unread writes overwrite
the slot. A refresh that keeps the same call counts as a repeat, even
when a command packet changed. Drain stops at consumption of the last
packet. The run has no drawing, device input, scheduler jitter or display.

The [delivery summary](delivery.csv) groups 6,201 paired rows by case,
pattern, probe mode and Hz. Unless marked max or ns, columns count paired
rows, including separate losses and gains relative to the other arm.
`more_skips` counts net increases in omitted calls. `lost_views` counts
any stock-only call. Across the sweep, 3,359 rows overwrite more packets,
2,289 skip more committed calls, 2,592 lose at least one stock view and
18 repeat more. With no probes, 763 of 2,067 overwrite more. Of the 4,134
rows with probes, 2,112 delay at least one reader acknowledgement (up to
33,333,334 ns) and 362 increase the maximum age across probes.

At 60 Hz **without probes**, each row below compares 21 phases × 3 read
orders. Columns count paired rows except for the final two maxima.

| Case | Charge | More overwrites | Stock-only feedback hash | First appearance skipped | Most newly skipped IDs | Most unresolved among those |
|---|---|---:|---:|---:|---:|---:|
| 500 | Single | 24 | 24 | 24 | 190 | 165 |
| 500 | Cluster | 31 | 16 | 16 | 10 | 0 |
| 500 | All | 63 | 33 | 63 | 22 | 3 |
| 250 | Single | 24 | 24 | 24 | 180 | 161 |
| 250 | Cluster | 31 | 0 | 16 | 4 | 0 |
| 250 | All | 63 | 63 | 63 | 63 | 44 |
| Fly | Single | 21 | 21 | 21 | 20 | 0 |
| Fly | Cluster | 52 | 31 | 52 | 19 | 2 |
| Fly | All | 63 | 63 | 63 | 63 | 36 |

The maximum gap including the initial wait never rises. Excluding that
first wait, the maximum interval between changed calls rises in 18 rows.
For example, with one overrun in either parked case, phase 14,666,666 ns
and writes first, the reader samples at 47,999,999 ns, 1 ns before trial
call 2, then at 64,666,666 ns, exactly at trial call 3. Rounding the
60 Hz offsets repeats the tie every third read. At phase 14,666,667 ns the
opposite tie order exhibits the same loss. Each time, stock misses zero
calls and trial misses 60. The interior maximum grows from 16,666,667 to
33,333,333 ns. The initial 47,999,999 ns wait masks it. Exact alignment is
a synthetic stress case. The two-call counterexample above persists away
from ties.

**Limits of feedback inference.** Compare the exact set of all-ship
feedback fingerprints on sampled boundaries. In 2,301 rows at least one
stock fingerprint is absent from the trial. A changed collection of cues
does not establish a missing individual cue. Separately, compare first
appearances of root IDs in the saved controls. Count a deferral as carried
when the next sampled call still names that ID as latest, or when fewer
than 13 further calls elapsed and either the cursor stayed within 96 or
no newer ID appeared. All recorded first occurrences lie inside their
call, so 13 intervals span less than the shortest lifetime. This inference
uses the root history's monotone IDs, capacity and expiry rules. Mark the
remainder unresolved. Priority eviction depends on cue kinds absent from
the controls. For example, at the 500 tie above, 25 of 190 newly skipped
IDs are demonstrably carried, leaving **0–165** potentially missing. The
250 counterpart carries 19 of 180 with **0–161** potentially missing.
Exact cue disappearance and rendering would need a complete retention
history and an actual reader. The overwrite, gap and input failures are
sufficient to reject even assuming every unresolved ID survives.

## Reproduce

Use Python 3.10+ at the repository root. [report.py](report.py) checks the
three tables and the SHA-256 of the complete per-phase CSV. The result
should be `REJECT`. Both invocations of the eight tests and both reductions
passed.

```sh
r=benchmarks/encounters/stop-wait
for flags in -B -OB; do
  python3 "$flags" -m unittest discover -s "$r"
  python3 "$flags" "$r/report.py"
done
```

To check the [projection](controls.py) against the original nine files on
the project Mac, or export a fresh set of tables including every paired
row, use the following. The export needs a new output directory.

```sh
python3 -B "$r/controls.py" ../wt-5ebeb147-cb8/dist/23-writer-drift/final
python3 -B "$r/report.py" --export dist/23-stop-wait/reproduction
```

The original `wt-80c04d83-795/dist/23-stop-wait/phases.csv` is 1,008,023
bytes, SHA-256
`75bbbe08c3d2791236673c346126edf1fcd223f92cc2a061d43810c5443ddf0b`.
See the [task log](../../../tracker/23.md#waiting-after-a-late-crash-stop).
