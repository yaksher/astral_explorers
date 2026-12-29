# Confirmation of Metal submission time at 250 m/s

One follow-up to the [failed initial screen](../profile-lunar/README.md)
at 99b99a9afaba7bf1a66ca396139683164d4d258b. The first 12 pairs remain
separate. The only new launches are the [120 in this order](order.csv),
SHA-256 `9f43a69e92680703fad25af54e4e02e80295aa7f38005b306cfec44fe0a98c92`.
Python 3.15 Random(2909250) shuffles five repetitions of [base, trial]
per block with one generator across six blocks. Each entry selects
the first arm in a consecutive pair of fresh processes.

[Run](run.py) checks the earlier 295-path manifest, compiler profile
02e26223, desktop hashes ce133871 and df780650, control imagery,
method and relevant raw references before launch. Use the frozen
[identities](../profile-lunar/identity.csv) and the same 250 tape and
configuration. Apple M3 Max, Metal offscreen 3456 × 2234, 4× MSAA,
one frame in flight, four configured physics workers, fresh private
homes. Exclude 30 held views at tape tick zero. Frames 0–180 reach
ticks 1–181 for 10,860 measured frames per arm. Require all nonclock
fields and endpoint KFR and PNG identity. Record hashes before linking
identical new captures within this series. Recheck identities at exit.

Require exclusive clearance and idle, thermal, power, disk and process
checks before the reserved start. Cap at 510 seconds. Stop and preserve
all data on interference, identity, timing, thermal or control failure.
No interim analysis, replacement, retry, trimming or pooling.

## Decision

Use nearest rank per process. The primary p99 is the second slowest
submission among 181 frames on both wall and calling-thread CPU clocks.
They span the same work and are correlated. For each clock take the
median of 100 × (1 − trial/base) per matched pair. Use 10,000 bootstrap
samples of whole pairs with replacement and seed 9959, resampling once
per group in order overall, base first, trial first. Use sorted draws
250 and 9,750 (one-based) as 95% interval endpoints. Report each block
descriptively. Also show median paired differences in microseconds.

Hold if either submission p99 lower bound is ≤−5% overall, either
clock's order-specific point estimate is below −5%, any other overall
p99 estimate is below −5%, step p95 saves <10%, full-frame p95 saves
≤0%, any fixed step shows material regression (conservatively flag
any negative paired median), or eligibility fails. A pass permits
review alongside both original collision cases and remaining stalls.

Report step, callback and submit wall and calling-thread CPU, GPU and
offscreen end-to-end times. These overlap. Preserve p95, p99, maxima,
totals, strict counts above 16.67 and 33.33 ms, and fixed frames
0, 45, 47, 101, 102 and 169. Report the frame indices of submission
peaks and p99 and concurrent full-frame costs descriptively. Avoid
causal interpretation of frame attribution and live FPS inference.
