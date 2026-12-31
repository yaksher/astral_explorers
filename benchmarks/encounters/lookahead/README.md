# Starting a private crash tick before its deadline

**Reject this policy.** In all six parked 500 m/s blocks, the modeled
quiet-play gap between changed views fell from 33.33 to 16.67 ms for an
aligned 60 Hz reader. In all six, a sparse input moved to a different
physics call. Commands arriving half a period before each deadline
invalidated every attempted early start on the original prices. The
additional work and lost input boundaries fail the [frozen gates](PLAN.md).

This is a calculation on old headless prices. The reader, clock,
available idle time, checkpoint prices and input stream are hypothetical.
There were no new runs of the game, wall samples, physics changes or
release changes.

## What the prices cover

`23-crash-lookahead` uses [23-crash-slices](../slices/README.md) on
`e786fb05`, before the dry crater floor. All six paired blocks of parked
500, parked 250 (181 calls each) and fly 120 (1,200 calls) are retained.
The pilot's [host limitations](../slices/README.md#measured-work) still
apply. The [portable projection](costs.csv) keeps each stock duration and
the ordered list of sliced grant durations in ns. [Extraction](prices.py)
checks the previous manifest, 36 stream hashes, six proof hashes, call
and grant order, positive costs, proof state and event parity and every
public epoch, including held epochs across yields. Timed rows contain
no state hash. Reproducing the entire historical table and comparing
the paired immediate rows guards the cost and deadline interpretation.

Compare immediate resumption with starting the same slices earlier.
Stock stays as a matched control. No stock call was subdivided. Each
measured call includes its existing publication copy, which here prepares
a private result. The model reuses exactly those prices on retry.
Different cache residency, thread availability, clone cost, drop cost
and changed controls could alter them in a live build. No forecast of
available CPU time or frame rate follows.

## Optimistic bound first

The cost model follows the earlier 60 Hz request grid from zero and uses
120 integer units per ns. There are no desktop stop flags or deadline
rebases in this arm. Call i may begin privately from the previous committed
writer, never from another prediction. Even a finished successor waits
for its due time. Fly always retains the scheduled pitch edge at tick
120. Other cost probes are physically inert.

The earliest bound starts whenever idle, with free checkpoints and
instant interruption on an invalidating edge. With no extra inputs at
500, the 17 calls across six blocks that missed the next boundary fall
to zero. The median worst due-to-publication interval falls from 23.358
to 13.101 ms. Yet publishing **exactly** at due lets an aligned
publish-first read pick up the next call instead of the one preceding
it. Across the six blocks the maximum gap stays at two periods and
unread views rise from 6 to 12. Earliest completion does not bound
the changed-view gap. At 250 the gap stays at one period, with six newly
unread views. In fly it grows to two periods around the pitch edge.

Even with instant cancellation, input 1 ns before each noninitial
deadline discards median work of 386.58 / 236.45 / 438.40 ms respectively.
These are discarded portions of speculative attempts. The original
authoritative work still has to run.

## Selective policy

[lookahead.py](lookahead.py) spends idle time only if the preceding
committed call used multiple polls or at least 4 ms, the FIFO is empty
and at least 1 ms remains. The choice has no access to upcoming costs,
commands or contact outcomes. An early result remains private through
the deadline check. Promotion of a held result takes a modeled 1 ns,
putting it just after the aligned read. There is no pause between polls.
The main screen charges 250 µs for a checkpoint and 250 µs to discard
a rejected candidate. The free and 1 ms variants keep the same rule.

Preserve the authoritative writer and at most one complete candidate
writer with its private output and one joined continuation. No state
or feedback becomes visible until a single promotion. Carry an accepted
continuation across due when necessary. Check FIFO after copying, at
each joined poll, during any held wait and at due. Any edge through
the cut invalidates the candidate, even if already finished. Discard
after the safe return, dispatch in order and run the authoritative call
once, no earlier than due. Post-cut commands target a later call.
One attempt per call bounds duplicated solver work by one whole call
plus checkpoint and discard. This does not bound wall time of an
indivisible poll, memory of a session or host contention.

### Quiet results on original prices

Work is the median sum of writer costs in ms. Gap is the largest
aligned changed-view gap in periods. Late counts sum across six blocks.
The 1 ns promotion cost is included. Free and high mean zero and 1 ms
per checkpoint or discard.

| Case | Immediate work | Free | 250 µs | High | Gap immediate → 250 µs | Late immediate → 250 µs |
|---|---:|---:|---:|---:|---:|---:|
| 500 | 453.03 | 453.03 | 460.90 | 484.53 | 2 → 1 | 17 → 0 |
| 250 | 244.40 | 244.40 | 247.52 | 256.90 | 1 → 1 | 0 → 0 |
| Fly | 438.48 | 438.48 | 440.61 | 446.98 | 1 → 1 | 0 → 0 |

At 500 the 250 µs policy holds 164 candidates through due and carries
24 across it. The median sum of their remaining work past due is
17.99 ms. The largest writer publication interval per block has a median
of 23.91 ms, down from 28.23 ms. The aligned reader loses no views.
Across 28 phase and tie-order comparisons per block, however, it misses
more views than immediate resumption in 22 of 168 pairs, fewer in 140.
The corresponding more/fewer counts are 24/0 at 250 and 30/0 in fly.
For the original quiet cases the maximum gap improves in 48 phase
comparisons at 500 and regresses in none. These are selected cases,
not probabilities.

### The same input moves to a later tick

Define each call's admission cut as the later of its scheduled due
time and preceding publication. An optimistic timestamped FIFO freezes
the prefix through that cut, including ties. In parked 500 block 1,
with sparse probes, send one edge at **550.000001 ms**.

| Offset from first call in ms | Immediate | 250 µs selection |
|---|---:|---:|
| Tick 32 publishes | 556.728457 | 540.311792 |
| Tick 33 admits inputs | 556.728457 | 550.000000 |
| Edge dispatches | 556.728457 | 556.192624 |
| First affected tick | 33 | 34 |
| First affected tick publishes | 572.359289 | 579.316042 |

The earlier dispatch misses tick 33. That tick's predecessor has already
finished. The same reassignment occurs in all six blocks and delays the
first affected publication by 6.32–7.42 ms. An actual stage edge could
then produce a different trajectory. No altered state was simulated.
The cost model assigns zero cost to command handling and tracks the first
affected physics publication. It does not add command-only mailbox
writes or model a visible response to neutral input.

The [current FIFO](../../../src/physics_worker.rs) provides no atomic
timestamped due cut. Discarding on every edge seen at the next poll
could include later inputs, and draining only at due can miss earlier
ones when the writer is busy. In the original sparse 500 sweep six
edges land between a speculative cut and its safe return. Even the
idealized prefix protocol changes input targets relative to immediate
service. Preserving the original assignments would require knowing the
counterfactual writer availability or changing input semantics.

### Invalidation and pressure

Median total / discarded work in ms at 250 µs on original prices.
Sparse sends occur just before every seventh and just after every
eleventh deadline, active halfway through the preceding period, last
1 ns before due. See [exact streams](PLAN.md) including endpoint rules.

| Case | Sparse | Active | Last |
|---|---:|---:|---:|
| 500 | 482.99 / 21.76 | 554.51 / 87.29 | 604.19 / 135.97 |
| 250 | 251.26 / 3.48 | 281.10 / 32.30 | 284.13 / 34.09 |
| Fly | 451.37 / 10.19 | 462.58 / 21.15 | 473.03 / 30.18 |

Active input cancels all 270 selected attempts across these 18 runs.
Maximum added dispatch age is 5.24 / 3.59 / 5.88 ms. At 500 the aligned
gap returns to two periods. Last-moment input increases 500 misses of
the next boundary from 17 to 18. All original selective runs finish by
the last aligned read and need at most one simultaneous FIFO slot.

Double the six preselected consecutive call prices as clustered stress.
In quiet 500, debt falls from four to three outstanding calls and late
calls from 55 to 42 across blocks. The worst aligned gap stays at three
periods. Eight phase comparisons get worse. Quiet fly improves from two
periods to one. At 250 last-moment input introduces two late calls and
a two-period gap where immediate service had none. With sparse input at
500, dispatch can slip an extra 15.23 ms and first affected publication
9.21 ms. The synthetic profiles reach three queued requests and drain
by the last aligned read.

[Independent edge injections](probes.csv) take each quiet 250 µs
selection as a starting point. Probe at the checkpoint, each poll end
and due, exactly and ±1 ns, deduplicating coincident times. The suffix
uses one-ns drain ticks only to check that a post-cut edge cannot alter
the tested call. No altered suffix goes into the profile totals.

| Cost profile | Selected prefixes | Injections | Discards | Post-cut | Later publication after retry | Max added dispatch (ms) |
|---|---:|---:|---:|---:|---:|---:|
| Original | 314 | 3,642 | 3,163 | 479 | 674 | 7.185 |
| Cluster | 287 | 3,273 | 2,707 | 566 | 618 | 8.158 |

A pre-cut command always cancels. Overrun of the poll plus disposal can
still move the restart past due. The maximum discarded poll work summed
over one attempt is 17.687 ms on the original prices and 22.503 ms in
stress. A synthetic 128-edge batch causes one discard. A 129th pending
edge is outside the model. Real blocking producer latency was not tested.

## Independent desktop check

[boundaries.py](boundaries.py) imports only the [dry projection](../stop-wait/)
of `f84d44cf` on `525f8ccf`. This separate symbolic check has no wall
prices. Admission changes the writer identity on every command,
including a neutral `ResumeNode`. Retiring a world invalidates the entire
old attempt. The model rejects early, stale, retired and duplicate
promotion at each of 1,562 positions. A neutral retry preserves each
original marker, with 581 / 612 / 817 distinct first-retained root IDs
and no duplicate emission. IDs still present after a step are the only
ones the controls report. This cannot prove delivery to a player.

Pause and resume consume no tick. An unsuspended save fails. Suspension
then save sees the authoritative generation, and a post-cut save sees
the completed successor. A stage or suspension ends the known path,
since staging can change topology and suspension clears sticks. The
test also checks the order of a neutral, suspend, save, resume, stage
and rejected save sequence. These are protocol checks, without a
live save, replay or cancellation test.

An actual transaction must keep the [whole session](../../../src/recording.rs),
including the original recording prefix, command cursor, pilot and
governor state. `Session::checkpoint` resets timing and drops the
recording prefix. It serves [suspended saves](../../../src/flight_files.rs)
and cannot be used for prediction. The prior slice harness established
joined service returns and isolated retirement on its own revision.
It never proved promoting a copied writer into an active session.
Required gates would include byte-level replay, bounded clone and
destruction cost, retained feedback, worker cancellation and save/reset
races. No such implementation is enabled.

## Tables and reproduction

[summary.csv](summary.csv) has 120 groups of six runs. Columns ending
in `_med_ms` take independent medians. Useful work is the sum of accepted
slices, overhead includes copying, disposal and promotion, and waste is
discarded simulation work. Carried is successful work past due from
early attempts. Due tail is the maximum offset from due to publication.
Last is final writer time from origin. A late call finishes strictly past
the following boundary. Debt counts strictly previous calls still owed.
Repeats and unread views use the aligned publish-first reader.

Counts sum over blocks. Split counts post-cut edges through the safe
return or cancellation boundary. Phase columns count comparisons out
of 168 per group. Each phase uses positive reads on a 60 Hz grid with
the initial generation already owned at the preceding grid slot. Ties
are tested in both orders. Gap counts slots between changed reads.
Columns ending in `_max` or `_max_ms` take group maxima. Dispatch and
public age run from submission, and delta compares the same probe with
immediate service. Drain is signed final read time relative to N periods.
The theoretical ideal can finish a period earlier by overwriting.
All integer time fields in `probes.csv` and the raw block table use
1/120 ns units. The input CSV uses ns.

Use Python 3.10+ at the repository root. Both test modes passed eight
checks. The reduction compares the committed tables and checks all
720 per-block rows by SHA-256. Its expected decision is `REJECT`.
Each of the 144 charged rows fails at least one phase or input gate,
including the quiet-play wins.

```sh
r=benchmarks/encounters/lookahead
for flags in -B -OB; do
  python3 "$flags" -m unittest discover -s "$r"
  python3 "$flags" "$r/boundaries.py"
  python3 "$flags" "$r/study.py"
done
```

An optional fresh output directory as the argument to `study.py` exports
all three CSVs. Original details are retained under
`wt-80c04d83-795/dist/23-crash-lookahead/final/blocks.csv`, SHA-256
`bfad15aaf763f30bcad936c05abb4b36c66b9771d4c8c213ebe4500ab27ad8d5`.
To recheck extraction and the original schedule from the same worktree
use the existing files only.

```sh
s=benchmarks/encounters/slices
d=dist/23-crash-slices
python3 -B "$r/prices.py" "$d"
python3 -B "$s/cadence.py" "$d/clock" "$d/proof" | cmp - "$s/schedule.csv"
```

[Task log](../../../tracker/23.md#one-private-crash-tick-before-due)
