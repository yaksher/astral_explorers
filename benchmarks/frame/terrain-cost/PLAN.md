# Terrain preparation pilot, model 455

Compare the ordinary desktop source at `517a4c4c` with the same source
plus [candidate.patch](candidate.patch). The two later ticket commits
in the worker checkout have no build inputs. No other pilot patch, asset,
compiler profile, worker count or graphics change is eligible. Keep the
candidate offline. A failed or weak result stops this version.

## Eligibility before timing

- Regenerate both 181-tick parked two-Saturn V inputs with the
  [independent parked check](../../encounters/strike/scene/checks.rs).
  Match the earlier [inputs](../shore-grid/) outside the stock model ID
  and checksum. Use the current guided [lune](../../mission/lune.kmr)
  recording without edits for control. All three start at tick 0.
- Require the candidate's terrain, landscape and timeline tests, including
  unfiltered scalar references, edited apron boundary, overflow, signed
  cells, cone edges, separated clusters, restore and camera cuts.
- Use separate observer builds for both arms. Compare all 633 callbacks
  including cold and held startup. Require identical SHA-256 of each
  encoded full KFR, lights, packet metadata, physical state and both terrain
  journals. Compare ordered generation, admission, leaf, deferral, grove
  invalidation and eviction streams, remaining budget and cache counts.
  Check all 121 sample positions and fields from every regenerated grid
  against direct cold terrain evaluation, including copied ghost posts.
- Require matching stock and trial Metal KFRs, PNGs and replay PNGs at
  frame 180 on each timeline. Repeat from tick zero with final frame
  32, 37, 38 and 39 at 500 m/s and 98 at 250 m/s. Check every nonclock
  field on all prefixes against the full stock run. Require complete
  guided mission output parity, successful landings and frozen file hashes.
- Build and pin each executable while holding the project Cargo lock.
  Force local compilation inside the lock, check compiler invocations and
  source differences. Use separate uninstrumented release builds for timing.
  Only the existing native timeline counters and thread clocks run there.

## Timing and gates

Reuse the [shore-time plan](../shore-time/PLAN.md), its exact
[balanced order](../shore-time/order.csv) and [reducer](../shore-time/reduce.py).
Obtain an exclusive host window first. Require quiet AC-powered M3 Max,
nominal thermal state, low power off and over 2 GiB free. Stop at 350 s
or any input, identity, host, correctness or resource failure. Keep partial
data, never replace a process. No comparable timing outside this window.

Each of 12 independent blocks pairs one ordinary stock process with one
trial process per scene. All 72 fresh processes use private homes, four
physics workers, 3456 × 2234 offscreen Metal at 4× MSAA and one in
flight. Exclude the first 30 held tick-zero callbacks. Frame 0 advances
to tick 1. Preserve the natural clocks and all 181 advancing frames.
Match the ordinary control's nonclock rows, endpoint KFR and PNG each time.

The primary screen requires a median paired full-frame p95 saving of at
least 10% at **each** impact speed, positive in both order splits. Flag
any overall p99 loss over 5% on any span or case, or over 5% loss on
full or callback wall at any fixed frame. Report unchanged flight
separately. Show paired medians, 10,000 whole-pair bootstrap intervals,
peak locations, totals and strict misses above 16.67 and 33.33 ms.
Include 500 m/s frame 32 and the previous saturation failures. Use
the same nearest ranks, fixed frames and interval seed 9959 as shore-time.
For interpretation, subtract the same-frame step CPU from callback CPU
before reduction as an additional diagnostic. This includes nonterrain
render work and is outside the decision gates.

This small pilot cannot establish adoption under
[the performance decision rule](../../../design/validation.md#when-to-adopt-a-faster-path).
Even a positive screen needs independent confirmation, at least 30
paired blocks and 10,000 warm frames per workload with supported bounds.
For these short 181-frame traces, 56 blocks would supply 10,136 frames.
