# 23-fast-pair · The first structural step after an orbital impact

Baseline `4d371a116782c2a6d87f27c48b97ba2ba857f063`, production Rust flight. **The opposed stock pair exceeds the 0.30 m ceiling.** It reaches 392.392 mm at 10.286458 ms. The distinct 8 km/s closing and preset cases exceed the preferred 0.10 m target. All recover in the observed samples. This is a regression and diagnosis, with no live solver, orbital or model changes.

## Reproduce

Run from the repository root on the benchmark revision. Use the test executable printed after each Cargo build. This host uses an isolated target and one build job. The driver sets one physics worker and a 30 s external timeout per case. Use new directories for every run.

```sh
export CARGO_BUILD_JOBS=1 RUSTC_WRAPPER= CARGO_TARGET_DIR="$PWD/target"
D=benchmarks/encounters/high-speed/pair
cargo test --offline --frozen --no-default-features --profile play --lib t02_fast_pair -- --test-threads=1
cargo test --offline --frozen --no-default-features --profile play --lib --no-run
# Set PLAIN to that test executable.
python3 -B "$D/run.py" "$PLAIN" target/plain
python3 -B "$D/run.py" "$PLAIN" target/repeat
python3 -B "$D/probe.py" target/observed
(cd target/observed && CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_INCREMENTAL=1 cargo test --offline --frozen --no-default-features --lib --no-run)
# Set OBSERVED to the second test executable.
python3 -B "$D/run.py" "$OBSERVED" target/poses
python3 -B "$D/report.py" target/poses target/plain target/repeat target/report
```

[Inputs, regressions and plain clock](../../../../src/intercraft/fast_pair.rs) use `Flight::rendezvous_test(Approach::Impact)` in a 180 km Earth orbit. The independently built trainer and passive unfired target have 19 and 3 physical parts respectively. The second family uses two dry, closed Ba tanks. The normal fixtures disable SAS and RCS and set initial separation along inertial +X to the projected reach of both facing hulls plus 150 m, 0.03 m for slow. The pilot has circular velocity +7800.362868 m/s, target −199.637132 m/s for head. Opposed sets each to ±8000 m/s. Bulk adds +7500 m/s along Z to both. Glance and mirror shift the target ±0.76 of combined Y reach. Clear leaves 5 mm beyond combined reach. Slow closes at 3 m/s. Preset uses the supplied orbital back-propagation vector with original controls for an approximately 8 s approach. Its intercept is centred on the craft centres, so the leading hardware meets earlier.

The analytic free-path times along +X are 18.750 ms head and 9.375 ms opposed, or 10 ms slow. Gravity remains active. The offset tank caps still overlap in projection. The offset stock case first contacts on an oblique surface at 19.101609 ms, with 5,821.91 m/s normal closure. The independent straight-path calculation should use all the free initial profiles, not the axial gap alone. Each positive case has an actual normal impulse with a simultaneous arrival gap within 1 nm. Both translational near misses cross clear without starts, body loss or control loss. The ordinary two-body, structural and impact paths run throughout.

## Observation contract

The [private source generator](probe.py) adds [read-only samples](observe.rs) to a separate Cargo root and tags unfired target descendants in that export only. No collision queries execute inside the simulation to measure depth. Geometry is evaluated after flight. SHA-256 [file identities](baseline/digests.csv) cover the full raw CSV sets. All 620 ordinary requests matched row for row between plain, repeated plain and diagnostic flights, including their per-step bincode flight digests, start counts, clock and work counters. A same-toolchain 64-bit digest is a change detector. Preserve all four raw files per case under `target/fast-pair/<case>/` in the original worktree, along with `target/fast-plain`, `target/fast-repeat` and `target/pair-probe`.

* **steps.csv** records actual and requested time, stop, body and collision counts, work and optional wall time. Ordinary calls are `step(1/60)` from the prior actual epoch. Some return early on loss. Warp first requests 10× through 166.667 ms, stops at 18.750 ms on a real collision, then resumes 1×. No limit exits. Diagnostic substeps never truncate an ordinary call.
* **events.csv** gives times since initial state. The monotonically increasing sample ID orders equal-time changes. Arrival is a solve entry. Response is after impulse transfer and before positional correction. Push marks each positive normal row there with full impulse on B, work and IDs. Corrected is after settlement. Advanced and accepted straddle the material cut. Tick is ordinary publication. No reserved private sweeps or coupled steps occurred here. Unknown brackets stay blank.
* **path.csv** has one row per posed convex primitive at end_s. Earth inertial XYZ in metres from initial pilot COM and inertial point velocity in m/s. Base-to-top axis, full length, base and top radii or box half-vectors U and W supplement the shape centre. Owner changes at release, index is the dense current solid and source_id is origin craft, logical index and physical column. Part appends the torn section. Kind is the catalogue code. Edited gives wear percent. Count part mass once per owner and physical slot. The normal points to the closest other owner, S is this primitive's support along that normal. The solver's signed static estimate can overstate penetration on oblique faces. Same-owner members are excluded until separate. The aligned cut analysis below includes their pre-release positions.
* **bodies.csv** retains each current centre of mass, mass, inertial velocity, angular velocity and intrinsic angular momentum. [Energy](baseline/energy.csv) removes instantaneous common translational velocity and includes rigid spin. [Inventory and impulse](baseline/ledger.csv) separate tank discharge from dry mass. This is an instantaneous bulk balance. It excludes the time evolution of internal mode energy, gravity work and escaping fuel.

## Results

[Per-case peaks and work](baseline/cases.csv) and [target and actual epochs](baseline/recovery.csv) use the first response time, coincident with the observed first arrival, as the time origin for recovery. Each requested offset has the first available boundary and first publication on or after it. They may be later. Zero sampled depth does not certify intervening spans. Internal samples are accepted global intervals and equal-time states. They exclude discarded trials and any unobserved internal quadrature. Only measured violations are conclusive.

| Case | First contact ms | Peak mm | Publication peak mm | Final bodies | Collision starts |
|---|---:|---:|---:|---:|---:|
| Head / common shift | 18.750 | 240.258 | 240.180 | 6 | 7 |
| Opposed | 9.375 | 392.392 | 392.392 | 6 | 5 |
| Preset | 7999.200 | 159.901 | 159.901 | 4 | 4 |
| Reflected glances, each | 19.102 | 72.589 | 0 | 22 | 133 |
| Warp then 1× | 18.750 | 240.258 | <0.001 | 6 | 7 |
| Slow stock | 10 | 0 | 0 | 2 | 1 |

All dry tanks stay within 0.05 mm at measured boundaries. The first available boundary at or after T+2/60 is within 0.05 mm on every positive case. Warp shows why publication alone is insufficient. No part disappears. Stock retains all 3,046.026 kg dry. It starts with 5,820.787 kg propellant, ends with 2,903.958 kg at head-on and zero at opposed, glance and preset endpoints. At the first impulse, linear momentum mismatch is below 2×10⁻⁸ N s and kinetic loss agrees with row loss within 0.0001 J. The glances still have 6.704 GJ relative kinetic energy and peak spin above 21,000 rad/s at the endpoint, so geometric recovery is distinct from rest. Each reached 422 trials, 2,693 casts and 15 refinements on the busiest single publication, including 130 new impacts.

**Cause.** The two noses meet first, followed by the same pilot's capsule base and adjacent tank. Their opposing parallel cap depth is half the sum of their lengths minus their centre spacing along X. Samples 5→6 in opposed load that joint by 392.392 mm in 0.911458 ms while intact. The 861.02 m/s final closure times half that duration accounts for the displacement in the implicit midpoint step. Sample 7 reassigns tank solid 7 to owner 2 solid 0 with unchanged separation. It remains this deep at publication 11. [The independent review](../checks/) confirmed the post-release translation depths. Head goes from zero to 240.180 mm before release and gains another 0.077 mm later. Preset already reaches 159.901 mm at the cut. Subsequent intercraft correction cannot remove the earlier peak. A separate material-step experiment is warranted.

## Single-worker wall screen

On Dec 29, 2026 UTC, the reserved 04:01:00–04:01:35 slot began after two one-second aggregate samples of 90% and 94% CPU idle, disk0 24.60 and 12.06 MB/s. Finished 04:01:04.500. This was a shared arm64 host. No exclusion or timeout. Play profile without desktop, one physics worker, executable SHA-256 `43d3d8e42622aec2be90f9fc313b7e4d96fd0b7613bb4a856c4a8b6e0de2edf4`. A warmup block preceded 20 blocks of all fourteen cases in alternating order. Each case starts a fresh process. Time covers one requested Flight advance through publication, excluding setup, serialization, CSV and rendering. The digest pass between calls can affect caches. These numbers are headless costs. They do not measure frame rate or establish a maximum latency.

All 12,400 measured requests reproduced their control digest and counters. The two glances are the expensive cases. Their median worst step was 12.773/12.744 ms and overall maxima 13.252/13.252 ms. No call exceeded 1/60 s. Opposed peaked at 1.930 ms, head at 0.813 ms and preset at 0.878 ms. Preset includes 479 approach calls before impact. Its pooled quantiles are dominated by empty coasting.

See [costs](baseline/cost.csv), [observed order](baseline/order.csv), [step times](baseline/clock.csv.gz). P95 and p99 use nearest rank over all calls of each case excluding block 0. Only in a reserved slot use `python3 -B "$D/clock.py" "$PLAIN" target/clocks target/plain 20`. Recompute with `python3 -B "$D/clock.py" target/clocks target/report`, then `gzip -n -9 target/report/clock.csv`.
