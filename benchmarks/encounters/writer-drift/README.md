# Desktop crash writer on dry terrain

`23-writer-drift` studies delivery to the desktop flight reader on
`525f8ccf0a14e21313cb15b7510b9045006962ab` (stock model 457). The tool
assembles a **private source archive**. It leaves the game, workload,
clock rules and saved data in the checkout alone. This measures neither
drawable availability nor Metal, display latency or frame rate. The
pacing calculations at `b91d9587` and `4e203e94` used different inputs.
Keep them separate from this experiment.

## Check the workload without timing

Use the repository root, Python 3.10+ and the project Mac toolchain.
The build script sets the shared target from Git before entering the
archive, clears the two overrides, disables the compiler cache wrapper,
takes the project lock, dirties the local inputs, checks the three Cargo
artifacts and pins the executable before unlocking. It links the matching
checkout content read-only for the run. Use a fresh output name each time.

```sh
r=benchmarks/encounters/writer-drift
d=dist/23-writer-drift
mkdir -p "$d"
printf '*\n' > "$d/.gitignore"
python3 -B -m unittest discover -s "$r"
sh "$r/build.sh" new
python3 -B "$r/verify.py" "$d/new" "$d/new-check"
python3 -B "$r/series.py"
```

The corrected reference is the *ordinary* call sequence in
`565f987302b4110ff74b95f3ecf15477567419d8`, including early returns.
Its retained `after/saturn-4` files provide the SHA-256 checks in
[verify.py](verify.py). The reference captures use the unchanged
Saturn example digest and the ordered starts and feedback fingerprints
of `4e203e94`. Reproduce the historical work table independently with
the original Mac archive.

```sh
p=../wt-90e808c5-73e/dist/20-crater-coast
git show 565f9873:benchmarks/encounters/crater-coast/compare.py > "$d/compare.py"
python3 -B "$d/compare.py" "$p/before" "$p/after" "$d/work.csv"
git show 565f9873:benchmarks/encounters/crater-coast/work.csv | cmp - "$d/work.csv"
```

The two parked starts use `Session::new` and the desktop Saturn practice
preset, already seated and paused. Fly uses the example's launch, throttle
and SAS, with a held pitch edge on zero-based tick 120. Resume each once.
The clock-free check passes real control commands through a bounded FIFO
and calls the desktop session, publication, mailbox and visible refresh
methods synchronously. Account a zero duration, skip selected reads,
exercise overwrites, and require an immediate second refresh to be empty.
For each consumed view compare serialized runs and feedback to the
authoritative session. Hash the original flight immediately after each
tick because clones omit transient collision starts. Compare these files
across the natural and observed swap paths, a further observed pass
dispatching `ResumeNode` **before every tick**, and a one-worker natural
control. No additional inputs are allowed to move an epoch, alter a stop
or change any marker. An out-of-context `ResumeNode` has no physical
effect in manual 1× mode. It still traverses the FIFO and can publish.

| Case | Calls | Short tick | Trials | Refinements | Casts | Root starts | End (s) |
|---|---:|---:|---:|---:|---:|---:|---:|
| Parked 500 | 181 | 20 | 3,356 | 1,417 | 13,094 | 739 | 3.022043710 |
| Parked 250 | 181 | 40 | 1,921 | 338 | 4,828 | 241 | 3.026570702 |
| Fly | 1,200 | 632 | 4,317 | 802 | 29,564 | 315 | 19.994958610 |

## What the clock-free checks established

The [release pin](pin.sha256) and its generated overlay are in
`wt-5ebeb147-cb8/dist/23-writer-drift/pin4`. The sibling `final` directory
contains twelve successful control runs. The Mac used rustc 1.101.0
(`4fe83d837`) on arm64. Six Python tests passed with and without `-O`.
The historical work table matched all 72 rows (SHA-256 `8c6fe81f` prefix).
The controls reproduced all 1,562 ordinary reference markers per pass
using the desktop parked scenarios and a separate direct fly replay.
The four desktop variants also agreed byte for byte with each other,
including the input pass with 1,562 inert probes.

The initial fly comparison failed strict marker parity on ticks 0–119.
Each serialized desktop flight differed from the direct example by
**one byte at offset 1679**. Negating neutral yaw in `Flight::steer`
stores −0 instead of +0. Applying the neutral command to a copy of the
direct state reproduced all desktop bytes on every affected tick.
`fly-4/yaw.csv` records each witness. Both state hashes differed, while
epochs, work, contact starts and feedback matched. Every marker field
matched from pitch tick 120 onward. The checker retains both complete
file hashes and rejects any other difference.

| Case | Desktop stop requests | Feedback IDs seen at tick boundaries | Final writer digest |
|---|---:|---:|---|
| Parked 500 | 52 | 581 | `f84c59d126257e2e` |
| Parked 250 | 34 | 612 | `214fcea475ab8a48` |
| Fly | 78 | 817 | `0e5911985142b7cd` |

These counts describe opportunities for a reset. **No wall-time samples
were collected.** Whether a stop actually resets depends on publication
time. Reader delivery and feedback age also remain unmeasured.

## Frozen collection plan

Collect **only inside a separately granted exclusive window**, using
the exact reviewed pin and an idle host. Defer on unexpected builds,
indexing, foreground load or insufficient disk reserve. Record host
preflight and the grant separately. If interrupted, retain the partial
series and label it incomplete. No substitution, post-hoc outlier
removal, warmup or retry. The [order](series.py) has SHA-256
`dc8ee89409b677ac1fa3f48a4b1b0898b1f5b140d9b0a4c17773bf86f48fb673`.
It consists of 34 fresh
release processes with four physics workers. Each parked speed gets
six adjacent natural/trace pairs, fly gets two. Each case gets two
extra input runs after its first two pairs. Alternate pair order,
balance reader phases at ¼ and ¾ of a 60 Hz interval, and reverse the
parked case order on odd blocks. Allow at most 60 seconds per process
and 360 seconds for the series. Each launch uses an empty private home,
XDG directories and scratch.

* **Natural** runs the original `simulate` body and mailbox with a
  lightly observed reader. **Trace** follows the same loop, adding
  producer records and capturing the READY bit returned by the swap.
  Both use the original `wait_for_tick`, `after_tick`, session tick and
  live publication. Both stop ticking at the prescribed count, wait
  for the final refresh, retire, join, then hash the writer. Only the
  fixed fly edge and the end guard are common driver changes.
* **Input** adds inert FIFO probes after reads 0, 4, 20, 31, 40, 60,
  100 and 140. Fly adds 630, 633, 760, 900 and 1122. A missed slot sends
  at the next actual read. Keep extra publication costs separate from
  observer overhead. Pair each send with its dispatch by FIFO order and
  the first acquired generation including that dispatch. This measures
  command receipt and delivery, without claiming visible actuation.
* The consumer calls the actual `Mission::refresh` once per requested
  slot. It retains the visible buffer and runs the normal chart and
  effects bookkeeping. It sleeps to absolute targets from the resume
  send and skips expired slots. Record read begin, successful or empty
  return from `Worker::refresh`, and end of bookkeeping. Producer and
  reader buffer data in memory and write after retirement. No display,
  camera motion, new workload, solver trace or per-tick hashing is in
  the measured path.

After the grant, use the reviewed pin directory as `pin` and corresponding
verified controls as `check`. A rebuild can have a different executable
hash and requires separate review before collection.

```sh
pin="$d/pin4"
check="$d/final"
WRITER_WINDOW=granted python3 -B "$r/series.py" collect "$pin" "$d/raw"
python3 -B "$r/series.py" report "$check" "$d/raw" "$d/report"
```

## Reading the evidence

Times other than simulation epochs are integer nanoseconds relative to
resume send. `reads.csv` distinguishes empty reads, changed generation
with the same step and actual advances. A producer swap returning READY
supersedes the **preceding** generation. Match every surviving generation
one to one, in order, to a successful refresh. Check the swap interval,
step, epoch and collision count. Multiple advances between reads skip
intermediate views. Physics steps must remain consecutive. The natural
control has no producer stamps. Its service total comes from the ordinary
session timing history. Every launch must match the authoritative terminal
digest and every observable epoch, root count and latest feedback ID.
Trace must also match each writer stop. Timed runs do not hash every
intermediate state.

Reconstruct the next deadline from the actual returned epoch and
one-based tick. Independently check the transition for every step.
A stop only resets when publication reaches or passes the next deadline.
Start lag **strictly over** 100 ms resets regardless of stop. Keep
both flags when both predicates pass. A reset moves the next deadline
to publication plus one interval. `shift` is this next deadline minus
the uninterrupted 60 Hz schedule. `wall_debt` compares publication with
the ideal current deadline. `sim_loss` is nominal elapsed simulation less
actual advance, excluding the parked setup tick. Their sum is writer
drift from the resume epoch. For a common comparison, read drift uses
resume **send**, including startup latency. A return to regular delivery
can coexist with persistent drift. A shortened simulation step and a
shifted wall schedule are distinct. `new_shift` gives the change in the
deadline offset, including at most a nanosecond of rounding on regular
ticks. `same_step` counts readers acquiring a new view without a physics
advance. Count actual command-only publications separately, including
those overwritten before any read. Flag any unchanged publication that
also lacks a new command as `no_command`.

`gaps.csv` covers each advance from the prior advanced read, including
startup from send to first advance. For gaps over **33.33 ms** review the
disjoint clipped intervals. Tick covers the whole session step, including
host scheduling within it. Clone includes publication and reading three
scalars. Swap brackets the atomic exchange. Cadence and reset wait cover
time before the next deadline, with actual command publications split out.
Other includes late starts and uninstrumented work. Reader is the interval
from the acquired generation's exchange return to consumption, clipped
at zero in a racing read. These are wall-time components. They cannot
identify kernel preemption, distinguish sleep from every instruction, or
prove what a different scheduler would have delivered.

`events.csv` covers each root feedback ID retained at a verified tick,
including first sight on the reader, simulated age and time from the
originating step's completion to first consumption for traced arms.
Unseen observations remain in the denominator. Coalesced cues and events
evicted before the first publication are outside that set. `inputs.csv`
keeps dispatch delay, exchange and first acquired acknowledgement ages.
Summarize nearest-rank p50, p95, p99, maximum, repeats, overwrites,
missed slots, reset counts, final shift and drift **per launch**.
Compare trace minus natural within each pair for service, last read,
drift, tails and skipped steps. Report both directions, ranges and
medians separately by case. These small samples screen for overhead
and support attribution only. No adoption or equivalence test.
