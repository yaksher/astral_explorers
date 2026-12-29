# Confirmation plan · 23-profile-confirm

Lock this before scoring. The source is `04ffed92d58354c07bd4daaa8f0612dd26bc92c1`
with stock desktop features. The pristine export manifest SHA-256 is
`55e4435fa8cae0fa984c4f6a67a5ef6b9b5be7a67205c5a8617752ea95978368`.
Fresh training consists only of parked 350 then 450 m/s, 181 ticks
each at four workers. No fixture changes, training from holdouts,
profile tuning, sequential stopping for effect size or release changes.

* Compare the original release example stock versus profile-use on
  the game library alone. Check hashes, actual ThinLTO inputs, flags,
  matching Metal binary and hot function profile coverage. Require
  1/2/4/5-worker parity with recorded states, events, epochs, motion
  and work before any timing. Check mission recordings and playback.
* Run exactly [this order](order.txt) using [plan.py](plan.py) and
  the existing [driver](../strike/spin/run.py), seed 230511.
  SHA-256 `09aee8b53f48134e57b669a280b09b4f16228956c3514753d7065c76d4fb060d`.
  Eight unscored process warmups then 60 paired blocks, 30 firsts per
  arm and workload, four physics workers. Shuffle workload order by block.
  Each pair uses adjacent fresh processes. No replacements, exclusions
  or pooling with the pilot. Stop on mismatched identity or work,
  interrupted processes or reservation expiry. Retain partial data.
* Score the two primary collisions separately, parked 500 and 250 m/s,
  181 calls each, plus flight control `fly 120 1200`. The fourth
  workload, `small`, runs the 16 pilot fixtures using only the frozen
  separate **headless pilot binaries and their original profile**.
  Report each independently as a supplemental check. Each fixture has
  only 3–5 calls per process. Their results cannot qualify the default
  desktop-feature profile. Do not time the desktop app in this study.
* Elapsed physics calls only. Within each process use nearest ranks
  for p95/p99, total, peak and its tick. Also measure 500 ticks 32/33,
  250 ticks 0/45/101/102, fly ticks 633/760, oblique and ridge 0–3.
  Report medians, absolute maxima, pooled distributions, strict misses
  above 16.67 and 33.33 ms. For each time metric compute the median
  paired saving, 100 × (1 − trial/stock), with a 95% percentile interval
  from 10,000 whole-block draws with replacement, seed 230451. Report
  each first-arm split. Pooled calls are descriptive only.
* Assess ≥10% p95 savings separately on both collisions. Flag an
  interval spanning the target, either order reversing direction,
  any fixed-peak worsening and p99 regressions >5%, including
  microsecond exceptions. Distinguish point estimates from supported
  gains (lower bound at least the target). Retain stock pending
  independent application checks even if primary tails improve.
