# 23-skid-copy release pilot

Use the two [release pins](pins.sha256) from the same corrected source.
Only [pages.patch](pages.patch), SHA-256 `67967b81`, differs.
Both replace the Saturn example's main with [the same driver](release.rs).
Full example SHA-256 is
`b0704d7aa2f4f1df4e6f1e9ba1af399cc2a03ad942eb2d7820bd3de70a71fe16`.
No diagnostic allocator, counters or modified library control flow in these
builds. First check each accepted call's work, clock, ordered digest and
retained reads on one and four workers with all clocks disabled.

## Design

Run six whole four-worker blocks in the [frozen order](order.csv)
`378108b7d8cbe5eb68423bbc1518956f9adb374f8dd2b9fd3a3ca669a1584dd8`.
Each case occupies each position once. Adjacent pairs alternate the
first arm for each case across blocks. Keep all 72 fresh processes,
including startup stalls. No warmup launch, replacement or trimming.
Allow 180 seconds for clocks only under an exclusive grant. Verify
identities, signatures, power, thermal status, competing jobs, four
successive idle samples ≥85% and free space before and after. Stop on
failure and retain partial observations.

Parked 500/250 m/s run 1,800 natural requests, then in separate processes
1,800 common targets with all retries charged to their original target.
Keep the first 181 as the short case, 0–59 opening, 60–599 middle,
600–1799 late and full totals separately. Fly pitches on tick 120 and
runs 1,800 natural requests, with the 1,200-request prefix and first
600 no-edit requests reported separately. The low-speed control repeats
the first six requests of 80 fresh Earth nose drops at 0.5 m/s. Check
touchdown in 0.4–0.6 m/s and zero edits.

Record elapsed nanoseconds separately for step and copying Flight into
three rotating views. Add both intervals per target. This excludes
input, digest, setup and drawing. Preserve every call's work and final
state digest for comparison against the unclocked controls. After the
last step, measure each retained terrain at zero-based targets 180,
599, 1199 and 1799 when present. Sample a 33×33 grid spanning ±64 m in
Earth-fixed apron coordinates. Time surveys and mesh samples (0.5 m
spacing) separately from TER encode and decode. Verify round trips and
a digest of all sampled values and saved bytes.

## Report

For each process and window report sum, nearest-rank p95 and p99,
largest cost and first peak tick, counts over 1/60 and 1/30 s. Show
paired median savings as 100 × (1 − pages / stock) and each order
separately. Show both absolute maxima and all stall counts across
launches. Flag sign reversals, slower tails, controls and snapshot
reads. Six pairs provide a screen for follow-up only. No claim about
displayed frames, physics accuracy or universal improvement.
