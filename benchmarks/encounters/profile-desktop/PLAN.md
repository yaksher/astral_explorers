# 23-profile-desktop preregistration

Compare only the two desktop releases from [23-profile-confirm](../profile-confirm/README.md)
off 04ffed92, with the same game profile trained on 350 and 450. No builds
of either game. [Identities](inputs.csv) include the helper checks and
[launch order](order.csv) has SHA-256
`24dcff842c0dcb973369385535c5e0bf3658fc5eff07ff3357cc9c28e8c163ee`.

- Twelve independent process pairs per case. Shuffle cases within each block
  and assign each arm first six times per case using Python 3.15 and seed 590499.
  Fixed 72 launches, four configured physics workers, private empty homes,
  full-panel 3456×2234 offscreen M3 Max, 4× MSAA, CPU counters on.
  No replacement, tuning, timings of helpers, old pilots or correctness runs.
- Both parked Saturn V cases and independent lune launch start at tape tick
  zero. Hold 30 frames at that boundary, exclude them, then measure
  181 successive calls. Frame i reaches tick i+1. Fixed frames 32,33 at
  500 and 0,45,101,102 at 250 follow the zero-based example numbering.
  Extra 68-step impact is parity only.
- Primary endpoint per speed is p95 replay advance plus publication wall
  time. Assess the 10% target separately and inspect fixed peaks, order
  reversals and >5% p99 regressions. Include calling-thread step CPU,
  callback wall and CPU, submission wall and CPU, GPU and offscreen
  end-to-end duration. Overlapping spans are separate. No live FPS inference.
- For each process and span record nearest-rank p95/p99, maximum with
  first frame index, total, fixed calls and strict >16.67 and >33.33 ms
  counts. Report pooled frames descriptively. Estimate median paired
  gain 100 × (1 − trial/base) and 95% percentile interval from 10,000
  whole-pair resamples (seed 9959) overall and split by order. Use
  base minus trial for counts. This small transfer check cannot establish
  universal improvements or change the default build.
- Start only under an exclusive grant with clear peers, no competing
  project jobs, nominal thermal and power settings and idle live preflight.
  Verify retained identities before and after. Stop on mismatch, errors,
  insufficient space or deadline. Retain partial results. Validate each
  nonclock row and the final KFR and PNG. Preserve every raw CSV, log,
  per-launch SHA-256 and output path. Hardlink only byte-equal image and
  frame records to this study's matching verified control after hashing.
