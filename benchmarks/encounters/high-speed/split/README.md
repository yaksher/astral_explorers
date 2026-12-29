# 23-fast-split · Stop advancing a collar far beyond rupture

The stock two-spacecraft test [79a9288a](../pair/) isolated an excessive **internal** step. The ships meet on time. Before the seams separate, a whole vibration step can drive the pilot capsule and its own tank into one another. Resolving the newly detached bodies later cannot erase that peak.

## Change and scope

The guard in [respond_row](../../../../src/transient.rs) uses the already solved midpoint trajectory, including the work-limited acceleration. It checks the total compression at a continuous socket, including both lever arms. A reversed edge uses its installed sign. A row containing any re-seated socket keeps its original grid because an accepted fold can move its reference. This applies even when a different joint would otherwise trigger refinement. A proposed end beyond twice the sum of sleeve crush and fracture travel, **plus one fracture length**, retries on the existing finer grid. This happens before work, tail decay, crew dose, material history, damage, accepted time or motion bounds are charged. Invalidating a grouped step first returns to the ordinary grid. The regular step can then halve at most seven times from 1/960 s. Each accepted step recomputes force, decay and work at its own duration. Only the existing damage law opens the joint.

This test is specific to axial collar compression. The material's fold metric counts half the normal travel, hence the factor of two. In these craft axial rupture is at **154.300 mm** and the retry threshold is **174.300 mm**. A 100 mm limit would require a different physical model. These dimensions depend on the installed hardware. Independent pressure endpoints must keep their common grid, so coupled steps are excluded. So are zero-incoming-energy intervals, noncontinuous links, an already open start and steps at or below 1/122880 s. This guard neither bounds arbitrary swept geometry nor tightens all contacts. It leaves the low-speed laws, pulse budget, damage ratings, rigid impulse, sweep, orbiter and game clock alone.

## Aligned and shifted encounters

See [natural boundaries and counts](evidence/cases.csv), [requested and observed recovery](evidence/recovery.csv) and [inventory](evidence/ledger.csv). All 620 candidate requests matched the plain snapshot digest, a repeated run and the accepted-motion observer. Ten of fourteen retained the original step records, including the stock playable preset, both glances, all dry tank cases, both slow controls and both near misses. Head, common shift, opposed and warp changed after initial response. All progressed without a cap exit. Warp still interrupts at first contact.

| Closing setup | Stock peak mm | Revised peak mm | Revised owner count at end |
|---|---:|---:|---:|
| 8 km/s head or common shift | 240.258 | 166.804 | 4 |
| ±8 km/s | 392.392 | 171.854 | 4 |
| 8 km/s warp interruption | 240.258 | 168.757 | 4 |
| 8 km/s rendezvous preset | 159.901 | 159.901 | 4 |
| Reflected glances | 72.589 | 72.589 | 22 |

Each positive first response stays at the original contact. In particular, opposed first hits at 9.375 ms. The pilot cuts at 9.887695 ms with 155.886 mm axial closure. The other collar is then still intact and cuts at 9.920756 ms at 171.854 mm. This later peak belongs to the target. Every observed first boundary at or after T+1/60 and T+2/60 has depth within 50 µm. The reported actual epochs can be later. The independent checks distinguish co-timed recovery from observations on either side. A clear sample is not evidence of rest or continuous clearance.

### Phase sensitivity

[Stock](evidence/stock.csv), [candidate](evidence/split.csv) and [finer diagnostic](evidence/fine.csv) each vary only the initial free-flight lead at 18 head and 15 opposed phases. The finer variant divides the overshoot length and step floor by four. In each run the observer follows the first two continuous seams through their actual breaking step. The three control values for each socket are its relative normal compression at the start, its initial tangent extrapolated for half the step, and its midpoint-method endpoint. Their maximum bounds that scalar over the accepted quadratic. It does not bound every point of a rotating part. The 124 candidate segments contain 66 real openings with no initially open collar. No middle control exceeds both endpoints. All 33 candidate runs end with four bodies, with zero estimated cross-owner penetration at the first boundaries on or after one and two control ticks.

| Lead m | Speed km/s | Stock max mm | Revised mm | Finer mm |
|---|---:|---:|---:|---:|
| 126.57 | 8 | 174.504 | 161.428 | 156.330 |
| 126.58 | 8 | 174.098 | 174.098 | 155.930 |
| 127.07 | 8 | 154.442 | 154.442 | 154.442 |
| 127.08 | 8 | 652.907 | 167.059 | 157.265 |
| 259.00 | 16 | 960.883 | 173.495 | 158.602 |

The numerical threshold is visible. A 10 mm shift from 126.57 to 126.58 m raises pilot rupture time from 16.560990 to 16.666667 ms and the next pilot–tank loss from 55.66 to 63.67 MJ, compared with 55.66 to 55.56 MJ on the finer grid. Both tanks burst in either case. At the physical threshold, 127.07 m breaks at 154.442 mm, while 127.08 m reaches 154.046 mm without opening and advances another 32.552 µs before breaking. At 259 m, opposed advances from 134.927 to 173.495 mm in 65.104 µs. The maximum over all phases falls from 960.883 to 174.098 mm and then to 158.602 mm. Shortening the grid reduces overshoot without forcing a break before the existing threshold. It does not eliminate phase sensitivity.

### Which hardware failed

The [source map and contact losses](evidence/transfer.csv) follow the original parts through the changing dense indices. At head-on in stock, the released pilot tank group is owner 2. Two 2.4 kg Apollo R-4D jets, 0-5-9 and 0-5-10, now extend 31.321 mm into capsule solid 0/6. Their contacts account for 39.561 and 39.775 MJ. Their fittings see 3.362 and 3.379 MN and fail at 20.833333 ms. The jets become owners 4 and 5. Opposed does the same at 11.266850 ms with 2.069 and 2.104 MN. See the accepted [joint histories](evidence/seams.csv.gz) for force, ratios, prior and final damage, compression and interval duration.

With the revised grid the two jets clear that capsule by 48.947 mm head-on and 53.255 mm opposed. The mounts peak at 48.49 and 48.03 kN respectively and remain undamaged on owner 2. The two main collars still open. The new four-body result accounts for the same 22 original parts and 3,046.026 kg of dry hardware as the six-body result.

The change also redirects the secondary impulse into pilot tank 0-1-0. In stock, 0.260 MJ of normal loss on that tank produces 49% wear. The revised four rows account for 58.982 MJ and cause 100% wear. Tank 694 has a dry-scaled 262.837 kJ rating (1.05 MJ × 463.093194 / 1,850). Half the loss with the normal speed factor gives about 130 kJ of wear in stock and 29.49 MJ in the revision. The existing sudden-failure rule now empties **both** tanks. The changed second rupture is a consequence of the earlier geometric separation. The ratings and routing are unchanged.

| Head-on discharge | Epoch ms | Group before → after kg | Outflow X speed m/s | Linear balance N s |
|---|---:|---:|---:|---:|
| Stock target 1-1-0, owner 3 | 19.791667 | 3464.207 → 553.813 | 3818.615 | 1.86e−9 |
| Revised pilot 0-1-0, owner 2 | 19.531250 | 3502.607 → 592.213 | 3816.751 | 5.59e−9 |
| Revised target 1-1-0, owner 3 | 19.563802 | 3464.207 → 553.813 | 3818.629 | 1.86e−9 |

Each release removes 2,910.393497 kg. The [burst table](evidence/bursts.csv) compares the states directly around `drain_tank` in `combustion::sudden`, before applying the blast. It subtracts each discharged mass times its **source velocity** from the change in retained momentum. All ten revised drains balance within 1.46e−8 N s. The following blast is a separate open-system impulse of up to 1,965 N s. Its 6.403 MJ reservoir per tank feeds kinetic motion, structural work and heating. The remainder leaves the simulated hardware. Gas is not an independently propagated body. The table cannot close a later whole-system ejecta ledger.

### Cut and pulse checks

[Same-epoch transfers](evidence/cuts.csv) cover head, common shift, opposed, warp and preset. Slow is an additional negative control. Across the nine revised cut epochs the largest discrepancies were 6.01e−8 N s in momentum, 1.45e−4 N m s in angular momentum about initial pilot COM, 2.39e−7 J in bulk plus vibrational kinetic energy, and 1.87e−9 J between released elastic energy and the cut ledger. For example the pilot's 58.982 MJ increase in bulk kinetic energy at 19.531250 ms is matched by a drop in vibration energy.

The pulse is an upper budget for how much impact loss can drive internal motion. In the [advance ledger](evidence/pulse.csv.gz), the initial budget equals signed work plus loss plus pending budget to 1.12e−8 J across 1,844 revised advances. The ledger takes the earliest same-epoch state before new impulses top up the budget. In the revised head-on pilot the first 35.551 GJ splits into 87.950 MJ work, 1.092 GJ decay and 34.371 GJ pending. The budget can also expire at separation. A detached single part has no deformable frame in `Debris::assemble`. The retired column measures this difference separately, including 34.160 GJ from the revised head-on target and 33.813 GJ in the stock cut. Those amounts were never turned into recoverable energy.

### A previous tear changes the retry decision

A rejected trial (v2) subtracted the moving rest of each re-seated joint. Even when testing another joint, a retry advances the **entire row**. Each accepted fold can move that rest again. The [tear control](evidence/tear.txt) compares stock, v2 and the final guard in a disposable build.

* A synthetic Aa–Ba starts with 800 m/s of relative compression, a 1 J pending budget and no new force. At fixed reference the physical threshold is 115 mm. Stock reaches 485.468 mm. The guard and v2 reach 119.696 mm and break at 162.760 µs. Reversing traversal gives identical results.
* Starting 80 mm into a re-seated socket, v2 adds 502.847 mm without breaking. Stock and the final guard add 485.468 mm and break at 1,041.667 µs. These are artificial **socket displacements**. This control contains no measured separated-surface overlap.
* In mixed Aa–Ba–Ba, the ordinary collar could trigger refinement next to a re-seated one. Changing only the zero-force budget from 0 to 1 J changes v2 from one call to two, starting with a 130.208 µs interval. Stock and the guard retain a single full interval and byte-identical structural state under either budget. A real wall tear can leave a re-seated fitting connected to other intact joints. The bypass avoids changing that assembly's material history.
* In the actual Ba–Ba wall tear from the existing 75 kN s central-load test, all three modes have identical serialized flight fingerprints at the 14.583333 ms cut and the next two ticks. The minimum cross-owner static support gaps at those epochs are approximately 0, +1.552 and +59.559 mm. Mass is unchanged across the cut. Linear and angular discrepancies are 1.03e−9 N s and 4.23e−7 N m s or less. The singleton retires 135.442 kJ of the 270.883 kJ remaining pulse. This is a sampled tear control, with no general geometric guarantee for previously torn rows.

The raw rows give TEAR (time, mass change, linear and angular errors, budget before and change), TEAR_STATE (tick, epoch, bodies, minimum gap, cumulative fingerprint), SEAM (reversed, re-seated, additional travel, limit, returned and callback time, damage, work, loss, pending), MIXED (budget, damage, calls, first interval, work, loss, pending) and MATCH (same serialized structure under 0 and 1 J).

## Timing and workload

The coordinated **final guard** comparison ran on the shared arm64 host on 2026-12-29, 04:29:32–04:30:13.562 UTC. [Preflight](evidence/guard-host.txt) recorded 90, 93 and 94% idle, with a background plugin-container at 26.1% of one CPU. No timed case was dropped. Each new process alternated arm order across blocks, rotating the case order. Block 0 is a separate first pass, with no assumption that caches are cold. The [run order](evidence/order.csv), [per-step times](evidence/clock.csv.gz) and [summary](evidence/cost.csv) exclude startup and file writes from each advance. The timing screen measures CPU flight calls only. It excludes graphics and wall-clock scheduling of the game. The test harness serializes between small-ship calls outside that boundary.

One first pass and 12 measured pairs ran the release Saturn example with four physics workers. Every uninstrumented row except wall time matched. [Separate trace runs](evidence/traces.csv) agree on every tick with both one and four workers. The table gives first-pass total, median measured total, median **paired** total change, pooled nearest-rank p99 and largest individual step, all in ms. Paired differences and differences of independent medians can have different signs.

| Case | First stock → guard | Median stock → guard | Paired change | p99 stock → guard | Worst stock → guard | Over 16.67 ms |
|---|---:|---:|---:|---:|---:|---:|
| Parked 500, 181 calls | 511.47 → 503.86 | 506.97 → 503.71 | −3.504 | 17.050 → 16.849 | 26.795 → 25.815 | 24 → 23 |
| Parked 250, 181 calls | 252.66 → 257.92 | 258.53 → 258.05 | −0.185 | 7.093 → 7.222 | 8.236 → 7.973 | 0 → 0 |
| Fly 120, 1,200 calls | 448.00 → 449.98 | 450.16 → 449.97 | +1.418 | 2.329 → 2.327 | 10.764 → 9.974 | 0 → 0 |

Both arms used the same numbers of trials, casts and refinements per run. Parked 500 had 3,340 / 31,394 / 1,088, parked 250 had 2,204 / 10,295 / 506, and fly had 4,379 / 29,942 / 799. All budget overruns in these sets were at ticks 32 and 33 of parked 500. The guard had lower total time in 9, 6 and 5 of the respective 12 pairs. This change addresses correctness. A large-craft stall remains.

The 14-case play-profile suite used one physics worker, one first pass and 20 measured pairs. For ten calls, head median total went from 4.581 to 3.810 ms, opposed from 8.982 to 4.139 ms. All 20 paired totals fell in each. Head's trials/casts changed from 166/151 to 143/73. Opposed changed from 267/300 to 160/83. These are **different post-breakup workloads**. The unchanged 490-call preset went from 6.281 to 6.294 ms. The slow pair's median paired total change was +0.023 ms. The largest revised individual step was 13.580 ms in a glancing impact. No small case reached 16.67 ms. The [earlier v2 comparison](evidence/v2/cost.csv) used a different guard, including a +4.114 ms paired fly change and 24 → 24 over-budget steps at 500 m/s. Its results remain separate.

The [binary and function hashes](evidence/identity.csv) cover both implementations of `Structure::respond_row` in each timed executable. Distinct private source roots kept the original 79a9288a harness and model tags fixed, changing only the runtime guard. The revised measured `src/transient.rs` has SHA-256 `072bad18b91447d236dac093d6be746944c899893e03fcd137c67652c953c285`. The committed file appends test-only controls. Initial exploratory builds that reused a stale Cargo result were rejected before timing. The fresh corrected build, original build and prior trial have distinct function sizes and hashes. Opposed first-publication digests are `e0987f013c3647de` stock and `6790921fb56370df` guard.

## Verification and replay

The [independent clearance check](../checks/deadline/) found positive separation over the accepted intervals containing the free-hit upper endpoint plus two game ticks, conditional on the recorded motion bounds. That check covers 12 positive cases, including ≥51.887 mm clearance for the preset, ≥49.12 mm opposed and ≥51.63 mm head. The reviewer matched all 56 raw file hashes, 600 positive-case step rows and 422 motion records to the corrected guard. Those findings apply to the matching captures. They say nothing about earlier peaks or unobserved times in the shifted runs.

The shared physics change increments stock and imported model IDs to **451 and 452**. KMR 18 and KSS 51 layouts are unchanged. Recordings and snapshots reject mismatched models. The revised source passed five focused tests, 272 structural, debris, ground and intercraft tests, and 62 recording tests including replay after impact, restore and stale-model rejection. The focused tests overlap the mechanics suite. Seven mechanics tests and one recording test are normally ignored, including the private export driver run separately. No installed imported-parts catalogue was used. All 620 steps on the final four-worker test executable matched the single-worker flight digests. Full mission recordings and the combined preset belong to the integrated build.

### Reproduce

Use fresh output directories from this revision. The [baseline](../pair/) describes the poses and coordinate frame. The extra material rows have their own sample sequence because they include states immediately around sudden tank discharges. The test binaries are the executable paths printed by Cargo. Keep a separate Cargo target for every source export.

```sh
export CARGO_BUILD_JOBS=1 RUSTC_WRAPPER= CARGO_INCREMENTAL=0
export CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_TEST_OPT_LEVEL=0
D=benchmarks/encounters/high-speed/pair
S=benchmarks/encounters/high-speed/split
O="$PWD/target/split-reproduction"
mkdir -p "$O"
CARGO_TARGET_DIR="$O/check" cargo test --offline --frozen --no-default-features --lib -- \
  fast_pair craft::structure:: flight::intercraft:: flight::debris:: flight::ground:: recording:: --test-threads=1
# Set PLAIN to the test executable above.
python3 -B "$D/run.py" "$PLAIN" "$O/live"
python3 -B "$D/run.py" "$PLAIN" "$O/repeat"
python3 -B "$D/probe.py" "$O/observer"
python3 -B "$S/tear.py" "$O/tear"
for arm in stock split fine
do
  python3 -B "$S/record.py" "$O/$arm" "$arm"
done
for arm in observer tear stock split fine
do
  (cd "$O/$arm" && CARGO_TARGET_DIR="$O/$arm-build" cargo test --offline --frozen --no-default-features --lib --no-run)
done
# Set OBSERVER, TEAR, STOCK, SPLIT and FINE to those five executables.
python3 -B "$D/run.py" "$OBSERVER" "$O/poses"
python3 -B "$D/report.py" "$O/poses" "$O/live" "$O/repeat" "$O/summary"
python3 -B "$S/tear.py" "$TEAR" "$O/tear.txt"
python3 -B "$S/alignment.py" "$O/phase" "$STOCK" "$SPLIT" "$FINE"
for arm in stock split fine
do
  case "$arm" in
    stock) bin=$STOCK ;;
    split) bin=$SPLIT ;;
    fine) bin=$FINE ;;
  esac
  python3 -B "$D/run.py" "$bin" "$O/raw-$arm" pair-head pair-bulk pair-opposed pair-warp pair-preset pair-slow
done
python3 -B "$S/balance.py" "$O/balance" "$O/raw-stock" "$O/raw-split" "$O/raw-fine"
python3 -B "$S/transfer.py" "$O/raw-stock" "$O/raw-split" "$O/raw-fine" > "$O/balance/transfer.csv"
```

For matched timing use clean source from 79a9288a for both arms. In the guard arm replace `src/transient.rs` with this revision through the end of `t04_light_centered_pulse_groups_substeps_and_preserves_momentum`, omitting only the newly appended tests. Build each with its own target using `cargo build --offline --frozen --release --no-default-features --example saturn_crash` and `cargo test --offline --frozen --profile play --no-default-features --lib --no-run`. In separate `$A` and `$B` directories save their executables as `saturn` and `pair` respectively, stock in A, guard in B. On macOS arm64 check [the function fingerprints](identity.py) and the actual opposed digests before measuring. Use the paired driver only in a reserved slot.

```sh
python3 -B "$S/identity.py" "$A" "$B" > "$O/identity.csv"
python3 -B "$S/saturn.py" "$O/traces" "$A/saturn" "$B/saturn"
python3 -B "$D/run.py" "$A/pair" "$O/stock-plain"
python3 -B "$D/run.py" "$B/pair" "$O/guard-plain"
python3 -B "$S/paired.py" "$O/timing" "$A/pair" "$B/pair" "$O/stock-plain" "$O/guard-plain" "$A/saturn" "$B/saturn"
python3 -B "$S/cost.py" "$O/timing" "$O/summary"
```

Original raw data remain under the pair worktree's `target/`. The final runs use `paths-v3`, `live-v3`, `replay-v3`, `guard-4`, `jointlog-guard`, `phase-v3`, `guard-ledger`, `tear-actual.txt`, `saturn-v3`, `guard-timing` and `timed-{stock,guard}`. All 198 shifted CSVs and all 36 nominal material CSVs reproduced the prior trial byte for byte. Its fixed-reference stock and fine controls remain under `joint-phase` and `jointlog-{stock,fine}`. An early exploratory `mat-v2` and `phase1` accidentally reused a Cargo artifact from a different source root and are excluded.
