# One private tick before its deadline

Frozen protocol for `23-crash-lookahead`. The assignment is offline
only. No timers, builds, runtime changes or overlay execution.

## Cost experiment

Use all six existing matched four-worker blocks in
`wt-80c04d83-795/dist/23-crash-slices` on game `e786fb05`. Validate
row order, positive prices, commitment and visible epochs against the
proof files and reproduce the immediate rows in the published
[slice table](../slices/schedule.csv). The stock arm provides paired
context. Compare the sliced arm with immediate continuous resumption
of **the same sliced prices**. Never use the stock prices as slices.

Follow the earlier exact 60 Hz model, due at `D(i) = i / 60` seconds
for zero-based call i. The view starts at generation 0. There is one
writer, one potential private successor and no speculation on a successor
of a pending tick. Publish only after due and completion. Keep the old
generation until atomic promotion. Every price includes the original
snapshot refresh. Hold a ready successor for a final FIFO check at due,
then allow 1 ns for promotion so an aligned read can see the prior call.
No other modeled promotion work. Also report a cost-free earliest bound
that allows publication exactly at due. A publication tie is visible in
the primary read model. Treat this as an optimistic bound on completion,
since a faster publication can still overwrite an unread view.

- First test universal early start at previous publication with zero
  checkpoint cost. Include a best-case cancellation bound with immediate
  interruption at an invalidating edge and one retry at due.
- The selective rule sees only whether the last committed call used
  more than one poll **or** cost at least 4 ms, available slack of at
  least 1 ms, and an empty FIFO. Do not consult the next cost, upcoming
  inputs, future stops or the case index to select work. Charge 250 µs to
  checkpoint the authoritative writer and another 250 µs to discard an
  invalidated candidate. Repeat at 1 ms each. Test zero-priced selection
  to separate polling effects. These are assumptions, not measurements.
- Invalidate on *any* input through the authoritative cut, including a
  neutral one, even if the private tick is ready. The cut is the later
  of due and the preceding real publication. Assume an exact timestamped
  FIFO prefix at that cut and expose where the current worker lacks it.
  Check after checkpoint, each indivisible poll, and on arrival during
  a held wait. If the last poll straddles due, count work through its safe
  return. With no invalidation, continue the same work without a restart.
  Otherwise charge waste, drain in order, restart once from the still
  authoritative writer no earlier than due. Do not speculate again for
  that call. A command after cut targets the following call.
- Preserve the fixture's fly pitch edge at tick 120 at its due time.
  Other commands for cost projections are inert. Use quiet, sparse (1 ns
  before every seventh noninitial deadline and 1 ns after every eleventh
  except the last), active (half a period before every noninitial due)
  and adversarial (1 ns before each noninitial due) streams. Also test
  arrivals at poll boundaries and ±1 ns, due and ±1 ns, including FIFO
  pressure at capacity. For clustered stress double each sliced poll
  in six consecutive calls starting at 30, 43 and 758 for 500, 250 and
  fly respectively, around the *already published* heavy ticks.
- Report work including checkpoints, discard and carryover, misses of
  the next 60 Hz boundary, debt, drain through the last read, changed-view
  gaps, overwrite and FIFO occupancy. Compare each input's target,
  dispatch and first affected publication. Sweep 12 evenly spaced 60 Hz
  phases plus 1 ns either side of aligned, both read tie orders. No claim
  about free CPU cycles, real inputs or actual displays.

## Separate correctness screen

Use the dry desktop projection of `f84d44cf` on `525f8ccf` from
[stop-wait](../stop-wait/), with no timing imports. Use immutable
generation, state, event and command tokens to check private ownership,
single commit, save visibility and FIFO order for neutral, stage, pause,
save, resume and reset. A mutating command ends the known trajectory.
Do not infer a new physical result, live cancellation safety or feedback
delivery from tokens. No pairing of dry rows with older costs.

## Decision

A material gain requires at least one reader interval off the maximum
aligned changed-view gap at parked 500 in at least four of six blocks
for the 250 µs selective policy in quiet play, with no aligned gap
regression at 250 or fly. Require bounded work and no loss of commanded
boundaries, added input age, overwrite or longer gaps across the
screens for a recommendation. Reject on a failed gate. Keep all
negative rows. This experiment cannot authorize deployment.
