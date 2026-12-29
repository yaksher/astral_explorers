# Flight shoreline admission pilot

At e85bf475, compare ordinary release against precisely the
[charged grid reuse patch](../shore-charge/candidate.patch).
Use one new process per arm per case and block, with private homes.
Twelve blocks use Python 3.15 Random(512905), shuffling six of each
first arm per case and then shuffling cases in every block.
[Order](order.csv) SHA-256
`15b5c819fe033b31b7d9ffc339a6b9530445add55174d2651cbd9b0ccaaeb3ba`.
Verify [inputs](identity.txt) before and after. Require an exclusive
window with quiet host, nominal thermals and power, and over 1 GiB free.
Allow 350 seconds. Retain all rows and any partials, stop on eligibility,
identity, visual, control, resource or timing failure. No replacement.

Use both 181-call parked Saturn V tapes (500 and 250 m/s) and the first
181 calls of lune as an independent flight with zero terrain edits.
Apple M3 Max offscreen Metal, 3456 × 2234, 4× MSAA, four configured
physics workers, one frame in flight, 30 excluded held views of tick 0.
Frame 0 reaches tick 1. Preserve natural clocks. Verify every nonclock
field, patch count and final KFR/PNG against the ordinary lunar reference.
Keep hashes before releasing transient duplicates. Retain mismatches.

## Decision and analysis

Seek ≥10% median paired offscreen end-to-end p95 savings separately
at each collision speed, positive in both orders, and no loss of visual
work. Flag any overall p99 loss above 5% on any measured span and case,
or material fixed-frame loss (over 5% on end-to-end or callback wall).
A weak, order-dependent or failing pilot stays offline. Even a favorable
pilot needs independent confirmation before any adoption decision.

Report step plus publication, callback and submission wall and calling-
thread CPU, GPU and full offscreen wall time. The spans overlap. Use
nearest-rank p95 and p99 per process, maximum and peak location, total
and strict misses over 16.67 and 33.33 ms. Compute the median of
100 × (1 − candidate/stock) over pairs, or stock minus candidate for
miss counts. Use 10,000 whole-pair bootstrap draws with seed 9959
and sorted endpoints 250 and 9,750, overall and by first arm.
Use the same method on fixed frames 2, 32, 33, 37–40 and 44 at 500,
2, 0, 45, 47, 98, 101, 102 and 169 at 250, and 0 and 180 on lune.
Inspect unchanged displayed journals with zero charged tiles at 500
frames 2 and 44 and 250 frames 2 and 47. Prior saturation failures
were 500 frames 37–39 and 250 frame 98. Preserve native per-frame rows.
