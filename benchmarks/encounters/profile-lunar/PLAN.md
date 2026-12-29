# Moon practice compiler transfer plan

The optional build uses only game inputs from b7be68861df16804e8f021db398f20d0155891eb.
The stock and profile-use twins share one workspace wrapper. Compare both to
independent ordinary and signed releases before starting. No previous profile
or scored binary contributes to the result. Training ends after two unscored
181-step parked runs at 350 and 450 m/s.

## Run

Use [the prior desktop method](method.py) from commit 24966e15 with the
[specified changes](prepare.py). Draw twelve paired blocks from seed 688699,
randomize case order in each, and balance each case to six stock-first and
six profile-first pairs. Follow [order.csv](order.csv) once. Each launch
uses an empty private home and working directory, four configured debris
workers and the Apple M3 Max at 3456×2234, 4× MSAA, CPU counters enabled.
Hold 30 views of tape tick zero. Frame 0 publishes tick 1 and frame 180
publishes tick 181. Compare the two parked Saturn V speeds and an independent
Moon mission launch. Keep the 68-step impact, 8 km/s rendezvous and two
8 km/s Moon approaches as correctness controls.

Require explicit exclusive clearance, nominal thermal state, live idle
preflight and verified hashes. Fail on any identity, order, power, step,
nonclock, image or host conflict. Keep every result and no replacement.
Verify identities again afterward. Link only identical new KFR and PNG
duplicates after comparing and recording the per-launch hashes. Keep all paths.

## Readout

Evaluate the median paired percentage saving in p95 wall time for replay
advance plus publication separately at each speed. Seek ≥10% at both,
positive end-to-end p95 and no material fixed-step or >5% p99 regression.
Examine order sensitivity and remaining stalls. Use nearest-rank process
p95 and p99, maximum and first peak frame, total, strict counts above
16.67 and 33.33 ms and fixed zero-based frames 32/33 at 500 and
0/45/101/102/169 at 250. Frame 169 was the earlier full-frame peak.
Report these for step wall and calling-thread CPU, callback wall and CPU,
submission wall and CPU, GPU and offscreen end-to-end. The spans overlap.
No inference about real-time presentation.

Use 100 × (1 − profile/stock) per pair and stock minus profile for counts.
Report median and percentile 95% interval from 10,000 whole-pair bootstrap
resamples with seed 9959, overall and separately for each first arm.
Pooled calls are descriptive. A favorable screen can recommend an optional
build for review. It cannot change the default or publish a package.

## Freeze after verification

* The [order](order.csv) has SHA-256
  `032b6732fb25d92fe513561747600ba13c287e49e0296753beb58dee41db74cc`.
* The [input manifest](inputs.csv) has SHA-256
  `bf307c767db8a62b50f387bd763b63b1f6ab07c6bd7a5fc61723acfc5c3ea8b6`.
  The inherited labels `confirm` and `desktop` refer to the new `target/lunar/build`
  and `target/lunar`, respectively. The executable and library hashes appear
  in [identity.csv](identity.csv). Use fresh `base` and `trial` only.
* Eight arm/worker checks passed. All 20 same-mode Metal controls replayed
  exactly. Across both arms the 26 additional captures matched all 56
  reference hashes for signed images, frames and final saves. No timing
  comparison uses these control launches.
* Allow 350 seconds inside one exclusive 360-second reservation. Start
  only after explicit clearance. Preserve any partial results and stop
  on failure. No extra launches.
