# Resuming crash work on a private writer

`23-crash-slices` is an offline feasibility test on the `e786fb05`
game tree. Do not ship the patch. Both arms use the same release
profile, 60 Hz requests, one reusable publication copy per completed
request, original stock launcher and unmodified physics equations.
The stock build has no solver patch. The cases are the stock
`saturn_crash` parked 500 m/s and 250 m/s runs (181 calls each) and
fly with pitch at tick 120 (1,200 calls), including early stops.

## Checks before timing

Require identical ordinary state digests including encounter counters,
ordered start and event payload hashes, work columns and exact end
epochs at one and four workers. Compare stock, 32 propagation iterations
per grant and one iteration per grant with clocks disabled. Compare the
stock rows against the independently frozen traces. Require every
completed step to advance, each yield and completion to have one common
epoch, and no encounter limit. Check the unchanged old view at every
yield. Require bounded input handling, an available worker pool, reset,
suspended save, recorded replay and continuation after restore on both
parked cases. Do not interpret clock-free yield counts as timings.

## Timing pilot

On explicit quiet-host clearance only, use four workers. Run six paired
fresh processes per case with alternating arm order and the three case
rotations repeated twice. Keep every call including cold starts. Time
one grant at a time, from dispatch through return, including continuation
creation on the first grant, final destruction and the one publication
copy on the last. No digest computation, CSV writes, display or I/O in
the measured region. The sliced arm checks an 8 ms soft limit and a
32-iteration ceiling at joined propagation boundaries. An indivisible
trial can overrun. No measured pauses between requests are introduced.
Compare the sum per full tick, sum over the whole case and grant tails,
including each worst request. Report nearest-rank percentiles within
runs and medians across the six runs alongside maxima. These are
exploratory results, insufficient for a deployment decision.

Model 60 Hz releases and reads starting with an initial visible snapshot.
Stock services work continuously when due. Replay sliced costs both with
immediate resumption and with one grant at each available 120 Hz slot.
Also show 60 Hz grants to test a driver tied to presentation. A missed
slot is lost. Never repay debt by truncating or discarding a tick.
A read sees all publications at that instant, before counting a new
request as due. Report repeated views, skipped committed snapshots,
longest gap between changed views, maximum backlog and its return to
zero. Include dispatch lag and the interval during which a command
arriving just after dispatch must wait for the current tick to finish.
These are schedule projections. No display, OS pacing or GPU is timed.
The game has its own stop and lag policy. The model deliberately keeps
all requests so debt and recovery stay visible.
