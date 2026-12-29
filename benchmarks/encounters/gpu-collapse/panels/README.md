# Swept sphere against a deforming panel

**23-metal-panel · Offline experiment.** A small projectile can pass between every pair of node spheres on a bonded wall. The Metal kernel tests the material spanning three nodes throughout an affine predictor step. A coarse S-IC wall catches the central probe, but its geometry puts the first contact several milliseconds late. Extending the triangles toward the nominal radius can also seal an intended hole. Keep both variants out of flight.

## Run the checks

Use an Apple Silicon Mac with Metal, the macOS 15 SDK or newer and stable Rust. From this directory run the following commands. The first two use only the files here. The third adds the Saturn probes from `23-metal-parts` at `5f614cce`. Supply an absolute path to that commit's `benchmarks/encounters/gpu-collapse/fixtures/generated` directory as a single argument if working in separate checkouts.

```sh
./run.sh --controls-only
./run.sh panel-hole.scene triangle.panel
./run.sh
```

[run.sh](run.sh) builds a private executable under `target/metal-panel` without Cargo dependencies. The [native host](host.m) requires a real Metal device and compiles [panel.metal](panel.metal) at runtime with safe math and precise single-precision functions. It dispatches the same immutable batch three times, changing the fill pattern on the output before each dispatch. Every byte of each result, the input and a 64-byte guard must match. These are untimed runs.

The input is a floorless, zero-gravity v1 scene in local SI units. [The loader](input.rs) reads dense node and bond IDs. A sidecar names one `projectile P` and one or more explicit `face A B C` records. All three perimeter bonds must exist. Optional `duration SECONDS` defaults to 0.010, `cut BOND SECONDS` ends every incident face at that time, and `disabled` suppresses all faces. The face is two-sided. A projectile attached to a face node is rejected. The bond solver would supply the moving nodes and the first break epoch. There is no structural integration here.

## Contact contract

Each 160-byte query contains four positions and velocities, radii and masses, the horizon and three cut times, enable flag, work limit and optional material reach. Rust subtracts the initial projectile position in binary64 before packing local floats. One Metal lane returns a 128-byte candidate with status, work counts, witness times, barycentric coordinates, normal, normal speed, inverse effective mass, impulse and four post-impact velocities. Inputs stay immutable.

1. Clip the step at the first cut. For each interval take the closest point of the finite triangle at its midpoint. Try the face projection and the three clamped edges, which include their endpoints. Use the vector from that point to the projectile as a separating direction.
2. For fixed direction **n**, each projected relative corner is affine in time. If all six endpoint values exceed the combined radius times |**n**| plus the guard, every convex combination at every intermediate time is outside. This rejection remains valid in real arithmetic even if the direction is a poor choice. A midpoint sample alone can never reject an interval.
3. Otherwise search left before right, down to 23 dyadic levels or 1/16 of the allowed bracket. Keep the first unexcluded time. Require an interior witness deeper than the guard, within both 0.9 µs and 0.9 mm of relative travel from that frontier. Twelve bisections improve the point used for response. They do not discard the original bracket. The default limit is 256 interval visits.
4. Status 1 means clear until the horizon or cut, 2 means a hit on a vertex, edge or face (feature 1, 2 or 3), 3 requires refinement, and 4 means disabled. Initial proximity or bad scale (4), exhausted work (5), uncertainty (6) and poor reaction geometry (7) all preserve velocities and the last clear frontier. Stop there and retry from the source state. A retained query counts as unresolved even when the oracle knows the answer.

The distance guard is two parts per million of the largest local position norm plus travel bound, with a one-metre floor. Reject guards at least 0.2 mm or 10% of the tested radius. This is an engineering allowance. There is no proof covering all binary32 errors, changing topology within an interval or curved trajectories.

### Reaction and independent reference

For material weights `b` and unit normal **n** from panel to sphere, measure the normal speed `vn` against the weighted corner velocity at impact. The frictionless inelastic response uses

```text
K = 1/m_projectile + Σ bᵢ²/mᵢ
J = -vn/K                       for vn < 0
Δp_projectile = J n
Δpᵢ = -bᵢ J n
```

The reactions sum to zero. Their resultant acts through the barycentric point, collinear with the projectile centre and the radius-offset contact, so the net moment vanishes. The expected energy loss is ½ K J². Overlapping first brackets on different panels require a coupled solve. The harness reports contenders and never adds their independent impulses. An earlier unresolved frontier blocks selection of a later event. No step remainder or second collision is advanced here.

[The binary64 oracle](oracle.rs) instead forms the three point quadratics, three line quartics and plane sextic for the specified radius. It partitions each polynomial at derivative roots on normalized time, tests extrema for even roots and bisects sign changes. A separate Gram projection checks finite membership and discards extrapolated roots. The bead comparison solves continuous relative sphere motion for every other node. [Readback checks](checks.rs) use the original binary64 inputs, verify the time bracket and penetration witness, measure effective mass by applying a unit impulse, and compare both contact locations, node reactions, momentum, angular momentum about the fixed initial projectile centre, normal velocity and energy balance. The numerical reference has finite tolerances and does not certify arbitrarily close roots.

The design draws on [Wang et al., 2021](https://continuous-collision-detection.github.io/tight_inclusion/) for conservative interval rejection and the need to report uncertainty, and [Bridson, Fedkiw and Anderson, 2002](https://graphics.stanford.edu/papers/cloth-sig02/) for material velocity and barycentric impulse distribution. The separating-plane traversal, unequal-mass response and polynomial comparison were implemented independently for this experiment.

## M3 Max observations

The [recorded run](m3-max.txt) used macOS 27.2.1, Apple clang 21.0.0 and rustc 1.101.0. To reproduce with the exact full-rank fixtures from a local checkout that has commit `5f614cce`, run from this directory.

```sh
set -eu
dir=../../../../target/metal-panel
mkdir -p "$dir/fixtures"
for grid in coarse fine; do
    name=saturn-$grid-probe.scene
    git show "5f614cce:benchmarks/encounters/gpu-collapse/fixtures/generated/$name" > "$dir/fixtures/$name"
done
./run.sh "$dir/fixtures" > "$dir/recheck.txt"
cmp m3-max.txt "$dir/recheck.txt"
```

The run contains 22 named controls, 200 S-IC shots against eight faces each and 4,096 independently varied sweeps. The [case generator](cases.rs) fixes seed `0xabc0826b`. It varies velocity, obliquity, masses, window and corner motion. The varied set gave 2,470 hits and 1,626 clears. The full report matched on a second process and with the separately extracted fixture files. Identical bytes across hardware or compiler revisions are untested.

| Per dispatch | Observed |
|---|---:|
| Queries / intervals visited / intervals rejected by a plane | 5,718 / 119,277 / 44,040 |
| Most interval visits for one query | 90 |
| Hits on face / edge / vertex | 1,970 / 767 / 3 |
| Clear / disabled / unresolved | 2,969 / 2 / 7 |
| Widest hit bracket / largest absolute time error | 0.657 µs / 2.945 ns |
| Largest mismatch between reconstructed contact points | 3.673 µm |
| Peak weight / unit normal error | 2.64 × 10⁻⁷ / 5.82 × 10⁻⁶ |
| Peak relative impulse error / residual normal speed | 6.80 × 10⁻⁵ / 0.003154 m/s |
| Peak net impulse / angular impulse | 0.000310 N·s / 0.001866 N·m·s |
| Peak absolute energy imbalance divided by initial kinetic energy | 4.81 × 10⁻⁷ |

All 2,740 candidate hit brackets enclosed the reference root, with a verified interior sample. No clear lane hid an oracle hit. Every disabled, clear and unresolved result preserved all four velocities. The 1 µs and 1 mm gates come from [T02](../../../../design/validation.md#t02--intercept-and-fast-motion). The remaining error checks are experiment limits, including 0.001 N·s linear and 0.01 N·m·s angular impulse. This does not establish the tighter loaded-structure budget in T04.

**Coverage failures.** Six controls intentionally require refinement. An exact tangent, a 0.5 µm near miss, contact coincident with a cut, a three-visit budget, an initial overlap and a collapsed face retain their frontier without an impulse. The three-visit test stops at 2.5 ms before the 4.92 ms impact. The seventh unresolved lane, 379, is face 5 at 36.5625° and transverse offset 2.5 m with zero reach. It stopped at 20.297913 ms before the reference hit at 20.298418 ms. Another face already intercepted that path at 10.203843 ms. The unresolved later query does not determine the first event.

### Small controls

With [panel-hole.scene](panel-hole.scene) the 500 m/s sphere clears all three beads by 0.11 m yet hits the sheet at 4.920000 ms. The 48.387104 N·s impulse divides equally. With [panel-bead.scene](panel-bead.scene) the bead hit at 4.42 ms precedes the zero-thickness vertex contact at 4.92 ms. An engine retaining both representations would have to arbitrate their first event.

The grazing pass hits an edge at 4.982224 ms. Moving the path another 1.1 mm leaves a clear 0.1 mm gap. A moving panel intercepts a stationary projectile. On the deforming unequal-mass panel, reversing the winding preserved the 4.987917 ms hit and 39.913418 N·s impulse and exchanged the two reordered weights. The off-axis test uses a 10,000 to 1 mass ratio. The 20 km/s trial hits the entry face of the [thin target](../../../../design/validation.md#t02--intercept-and-fast-motion) at 0.499450 ms between two clear endpoint poses. Cuts at zero or 4 ms suppress the original hit, while an 8 ms cut leaves it intact.

### Saturn V wall

The full coarse probe scene has 127 vehicle nodes, 595 bonds and projectile 127, a 5 kg sphere of radius 0.25 m at (8, −85.61264, 0) moving at −500 m/s along X. Over 32 ms it clears every coarse bead by at least 0.39467936 m. The same continuous bead calculation on the fine probe first hits at 12.290551 ms.

[sic.panel](sic.panel) explicitly tiles the span of S-IC slot 15 between the outer rings at Y = −80.4194081785 and −87.86264 m. Faces are numbered from zero in file order. Entry face 0 uses nodes (87, 85, 82) and bonds (387, 371, 373). Exit face 1 uses (89, 83, 84) and (380, 376, 384). Six neighbours complete the band. The hub and internal braces contribute no faces. This is one circumferential strip on a stationary predictor. No end cap, other stage, acceleration or fracture propagation is represented.

The nominal cylindrical radius is 5.0292 m. The outer node centres lie at 0.76 times this radius, or 3.822192 m. The zero-thickness entry triangle intersects the centre line at X = 3.48378231 m, a 1.54541769 m inset. For the second variant, isotropically extend every triangle by the same missing radial distance at its nodes, **1.207008 m**. This rounds the edges and vertices and adds that amount to the sphere distance test. This material envelope comes from the node geometry alone. The fixture assigns no physical thickness to the wall.

| Impact parameter | Cylinder first contact | Zero thickness | Extended | First face |
|---|---:|---:|---:|---:|
| 0 m | 5.441600 ms | 8.526812 ms | 6.085644 ms | 0 |
| 2.5 m in Z | 6.700548 ms | 11.683390 ms | 8.231057 ms | 4 |

The independent cylinder reference for transverse offset b is `(8 − sqrt((5.0292 + 0.25)² − b²)) / 500` seconds for a crossing. For each variant rotate the whole trajectory about Y by `(i + 0.5)π/32` for i = 0…15, with b in {0, 2.5, 4.75, 5.25, 5.2793, 5.5} m. Of 64 cylinder crossings, the thin facets caught 32 and the extended facets caught 44. Worst delay among detected crossings was 5.006332 and 5.374270 ms respectively. Neither triggered more than 1 µs early or touched any of the 32 clear paths, including the 0.1 mm radial misses. Each triangle lies within the radius of its nodes. Adding the radial deficit cannot expand this band beyond the nominal infinite cylinder. The misses are geometric coverage errors even when the solver agrees with its triangle oracle.

**Tearing changes that conclusion.** At 4 ms cut bond 371. The unextended probe now passes the entry face and first touches the far wall at 22.461941 ms. Also cut 376 and all eight triangle paths clear. With the same two cuts the extended neighbours 4 and 7 overlap the opening at 6.452561 ms. Both cut faces still give zero impulse. This is false obstruction for the intended opening. Removing all eight facets suppresses even those candidates. The thickened geometry cannot represent this tear reliably.

This test does not qualify the solver for rollout. It leaves unresolved queries, simultaneous response, material geometry, shared-node scheduling, curved paths, repeat contacts and end-to-end performance open. Orbital physics and the other solver are unchanged.
