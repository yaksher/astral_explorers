# Clearance through the two-tick deadline

The preset's smallest lower bound is **51.887 mm** for both stock and the second fracture trial. This covers the accepted interval from 8.032291666666666 to 8.033333333333312 s. Both the free-reference deadline (8.032533242559602 s) and the response-based deadline (8.032533242557570 s) fall inside it. Of 686 eligible pairs among 52 solids on four bodies, the limiting pair is owner 0 solid 6 against owner 2 solid 0. The least X projection before allowances is 52.131 mm. The two motion margins total 0.2431 mm there.

All 12 positive cases per arm have a positive separation bound over the specific interval containing the free-reference deadline, subject to the motion assumptions below. The [stock](stock/bounds.csv) and [second trial](bounds.csv) results cover 6,898 and 6,386 cross-owner pairs respectively. These results apply **only to matching trajectories**, including their accepted interval inputs. They give no bound on peak depth over the preceding impact or on other leads, ground strikes or craft. The two misses have their own approach checks in the [baseline audit](../README.md#negative-controls).

| Case | Stock clearance (mm) | Second trial clearance (mm) |
|---|---:|---:|
| Head and bulk | ≥1.91 | ≥51.63 |
| Opposed | ≥76.00 | ≥49.12 |
| Glance and mirror | ≥1,096 | ≥1,096 |
| Preset | ≥51.88 | ≥51.88 |
| Warp | ≥1.86 | ≥53.48 |
| Slow | ≥3.89 | ≥3.89 |
| Dry tank head | ≥61.61 | ≥61.61 |
| Dry tank glance | ≥77,300 | ≥77,300 |
| Dry tank opposed | ≥47.03 | ≥47.03 |
| Dry tank slow | ≥1.91 | ≥1.91 |

Use the upper endpoint of the independent free-touch bracket plus 2/60 s. Keep response plus 2/60 in its own column. For stock head and bulk the response-based value is about 5 × 10⁻¹⁷ s earlier than the start due to clock rounding. The bound starts at the reported time. The ordinary tick and warp requests are unchanged. No shortened step supplies the deadline.

## How to reproduce

Run in the parent checks directory. The first three commands need only Python and the retained files.

```sh
python3 -B -m unittest -v
python3 -B deadline/check.py
python3 -B deadline/check.py --report baseline --evidence deadline/stock
```

To regenerate, set `PAIR_TARGET` to the pair owner's target directory and `OUT` to a fresh private directory. The [test-only exporter](export.py) uses the pair fixture at 79a9288a on 4d371a11. It archives source, builds offline with a private cache, one job and no incremental compilation, and launches one untimed test process per case with a 45 s timeout. The [extra observer](export.rs) works in a separate workspace on the accepted start and trial end before any cuts. It reconstructs each body's proxy, including solids outside the candidate set. No response flag is used as evidence of clearance.

```sh
python3 -B deadline/export.py "$PAIR_TARGET/fast-pair" baseline "$OUT/plain"
python3 -B deadline/export.py "$PAIR_TARGET/split-v2" split-v2 "$OUT/retry" \
  --transient "$PAIR_TARGET/split-v2.rs"
python3 -B deadline/check.py --report baseline --evidence "$OUT/stock-report" \
  --pack "$PAIR_TARGET/fast-pair" "$OUT/plain"
python3 -B deadline/check.py --evidence "$OUT/retry-report" \
  --pack "$PAIR_TARGET/split-v2" "$OUT/retry"
```

Compare the two generated `bounds.csv` files. Repacking verifies the original pose and step hashes and compares every reproduced step to its corresponding control. All 600 step records per arm matched, including the digest of the serialized flight, encounter counters, times and status. The 490 preset records also matched across arms and the original plain run. The stock and second trial transient source SHA-256 values are `de1c4fcd2e53f3b64576c17b3b33103c06b140bdffeb0408c6a9869bc30eb548` and `56c3b53d8e1601a3ed92f58e31e2853c6fb23d6f9b8ef0de4cc55db9c5ff8687`. Each arm retains 422 per-solid coefficient rows in `motion.csv.gz` and both boundary poses for every case in `poses.csv.gz`. Each gzip file contains ordinary ASCII CSV. Raw export roots in the review worktree are `target/fast-review/interval-reference` and `target/fast-review/interval-coefs`.

## What is bounded

[The reducer](check.py) projects each original solid independently. It verifies the projected supports against the initial proxy and the end pose against the charged envelope. It rejects missing identities, remaps, changed wear, active thrust, gear motion, ground projection, air correction, folds, static pose jumps and unsupported unloads. Motion is conditional on the accepted trial's interpolation and on the recorded elastic excursion enclosing intermediate material steps. It does not establish that a new solve to a shorter time would generate the same motion.

For an interval of length *h* and fraction *u*, use the fitted chord velocity. For each side charge the following.

- A point at reach *R* moves at most *R* times the rotation angle. Take at least the hull radius and at least the solid's centre offset plus its enclosing radius. Use the larger of the quoted tip speed and the fitted spin bound, including the constant bulk rate for symmetric free turns.
- The angular correction is *h u(1−u)* times the bend plus higher terms. Bound the polynomial by the sum of the bend and the three asymmetric coefficient norms. Charge *h/4* times that sum times *R*. Include the flex translation and rotation rates at the same origin. Keep at least the reported arc deviation. The formulas follow [the motion representation](../../../../../src/swing.rs) and [proxy construction](../../../../../src/intercraft.rs).
- For recorded multi-step excursions also bound motion about the bulk chord with the bulk spin and twice the bend rate, twice the full fitting excursion and the difference between the two chord velocities over *h*. Keep the larger allowance. These excursions use the quadratic segment control points from [the material step](../../../../../src/transient.rs).
- Charge *h/4* times the bulk drift norm for translational curvature on each unpowered coast. Add the 120 µm support band per solid, 0.1 µm arithmetic margin and 1 nm for zero-time publication. The [packer](evidence.py) rejects pose changes over that last allowance and checks every same-time state at the end. A stock head/bulk fuel discharge at publication shifts centres by less than 0.05 nm. The interval itself has constant mass.

For each eligible pair take the minimum of its two endpoint **chord** gaps along a fixed axis and subtract both margins. A positive result on any one axis suffices throughout. Also report the minimum X bound separately. When all three Cartesian tests overlap, try a fixed separating plane radial to a round solid at the start. Four such pairs per stock head, bulk and warp involve a tank beside two detached jets. Negative X bounds represent overlapping projected ranges and cannot diagnose physical penetration.

The two dry tanks in the glancing test followed a free coast with no candidate trial. Each had a single 250 kg unpowered body. Check the mass and geometry centres coincide, then use a 1.06 m enclosing sphere per tank for every possible orientation. Bound departure of each centre from its chord by 11 m/s² × *h²*/8 for an orbital coast above 6,000 km radius, with no thrust or atmosphere. The Y bound alone exceeds 77 m. This argument would not apply to an off-centre or deforming assembly.

## Linking the corrected guard

The third trial keeps the original material step for an assembly that already has a reseated joint. Reusing any earlier bound requires identical motion at the same accepted epochs. In particular, equal published endpoints alone do not establish equal swept motion. The historical second trial's geometric results do not qualify its handling of other damaged assemblies.

To repeat the cross-check, prepare the corrected capture with the pair producer, then run the following commands in the parent checks directory. The reference in the first command is intentionally the earlier trial. A changed publication stops the export. The independent reader checks the new raw captures against the four earlier input hashes per case. It also checks freshly exported motion against the **uncompressed ordered coefficients**, including the per-solid angular polynomial and flex fields. For the dry tank glance the unforced argument uses the centre and body records instead.

```sh
python3 -B deadline/export.py "$PAIR_TARGET/split-v2" split-v2 "$OUT/v3" \
  --transient "$PAIR_TARGET/v3-plain/src/transient.rs"
python3 -B deadline/match.py "$PAIR_TARGET/paths-v3" "$OUT/v3" "$OUT/links.csv"
```

All 56 original step, path, event and body files matched for the 14 cases in `paths-v3`. The [independent comparison](match.py) and [hash table](links.csv) also confirm 600 step records from the 12 positive cases and 422 per-solid motion records. Both clear controls have no deadline. Repacking with the third trial as input reproduced the same bounds and both complete compressed CSV files.

```sh
python3 -B deadline/check.py --pack "$PAIR_TARGET/paths-v3" "$OUT/v3" \
  --evidence "$OUT/v3-report"
cmp deadline/bounds.csv "$OUT/v3-report/bounds.csv"
```

The review worktree retains `target/fast-review/interval-v3` and `target/fast-review/packed-guard`. The transient source in the independent export has SHA-256 `072bad18b91447d236dac093d6be746944c899893e03fcd137c67652c953c285`. The pair producer's `probe-v3/src/transient.rs` also has an appended test for reseated and reversed collars. The conditional bounds apply to the 12 matching positive cases only. This comparison does not transfer results to other leads, vehicles, model versions or the integrated build.
