# Water loads at the shoreline

On an M3 Max, p95 for a mixed 16-cell pass fell from **4.68 to 3.39 µs**. The paired reduction was 27.66% with a 95% interval of 27.00–28.15%. Keep the simpler traversal in [displacement.rs](../../src/displacement.rs). Each face is already contiguous. The first clip can read it directly and each cutting plane needs just one output polygon. Edge direction, intersection arithmetic, winding and tetrahedron order stay the same.

## Work and checks

[The driver](../../examples/shoreline_loads.rs) calls `Water::load` and reduces volume, force, torque and the damping bound for 16 prescribed cells. Each pass includes both clips where needed, buoyancy and translational and angular drag. Cell construction, checks, contact with the ground, rigid-body integration and rendering are outside the timer.

The shore uses the two normals from `physics_perf`. **Tilted** rotates the hull 1.12–1.61 rad away from upright. **Grazing** cuts the lower rim with the sea alone. **Ocean** is the straight-sided midsection shortcut. The mixed approach takes four different shapes at each of four states, from dry through upright and tipped shoreline crossings to fully submerged. It is a fixed load sequence without feedback.

Both builds returned the same 13 fingerprints across all processes. Each covers volume, first moment, wet fraction, total and drag forces, both torques and the damping rate. [The independent wedge test](../../tests/shoreline.rs) gives 2 m³ at (2/3, −2/3, 0) m before rotation and translation, with 20 kN of buoyancy. For 17,010 further cuts the volume and first moment of the union agreed when the two planes exchanged roles. The largest residual across volume (m³) and moment (m⁴) was 1.15 × 10⁻¹⁴. Drag never supplied positive power. Both release checks produced `70e4c6e23161a118` on this host.

## Timings

Apple M3 Max, arm64 macOS 27.2.1, Rust 1.95.0 release, one codegen unit, thin LTO, desktop disabled. The [raw series](shoreline.csv.gz) contains 180 paired processes per build with 90 runs in each order, 32 warm-up passes and 401 thread CPU samples per case. A sample averages 2–128 passes. The smallest case has 144,360 timed passes per build. Columns show the median process p95 in ns per **16-cell pass**, then the median paired change and 95% interval from 10,000 resamples of whole process pairs. Negative values mean less CPU time. The largest p99 upper bound was +1.96% on dry tanks.

| Shape and path | p95 before → after (ns) | p95 change [95% interval] | p99 change [95% interval] |
|---|---:|---:|---:|
| tank, shore | 10489.5 → 7656.5 | −26.07% [−27.03, −23.14] | −23.24% [−24.25, −21.90] |
| box, shore | 3401 → 2604 | −23.06% [−23.99, −21.64] | −21.57% [−23.66, −19.60] |
| taper, shore | 11343.5 → 7927 | −28.82% [−29.60, −27.60] | −26.20% [−27.22, −25.56] |
| cone, shore | 11687 → 7708 | −32.65% [−33.39, −31.91] | −30.19% [−31.20, −29.21] |
| tank, tilted | 8666 → 7135 | −16.72% [−17.37, −16.17] | −15.54% [−16.74, −14.68] |
| box, tilted | 3283.5 → 2755 | −15.07% [−16.01, −14.04] | −13.71% [−15.29, −13.16] |
| taper, tilted | 8729 → 7167 | −16.24% [−17.40, −15.54] | −15.55% [−16.48, −14.69] |
| cone, tilted | 9354 → 7646 | −17.07% [−17.89, −15.83] | −14.95% [−16.29, −13.21] |
| landing, mixed | 4677 → 3385 | −27.66% [−28.15, −27.00] | −26.65% [−28.00, −25.38] |
| tank, dry | 139 → 139 | +0.00% [−0.72, +1.36] | +0.30% [−1.23, +1.96] |
| tank, deep | 666 → 661 | −0.60% [−1.63, +0.30] | −0.18% [−2.28, +1.87] |
| tank, ocean | 991 → 995.5 | +0.00% [−0.48, +0.69] | +0.17% [−0.54, +0.88] |
| tank, grazing | 5807 → 4010 | −30.59% [−31.11, −30.10] | −29.47% [−30.79, −27.98] |

## Reproduce

From a revision containing this change, run the following in the project root. Both builds use the same inputs and differ only in the clipping code. The reference is `bd3aface`. To keep this comparison fixed, use the change's own revision as `rev` if later work changes the driver or clipping again.

```sh
set -eu
export RUSTC_WRAPPER= CARGO_INCREMENTAL=0
unset ASTRAL_KSP_PARTS ASTRAL_STOCK_PARTS
rev=$(git log -1 --format=%H --diff-filter=A -- examples/shoreline_loads.rs)
mkdir -p target
out=$(mktemp -d "$PWD/target/shore.XXXXXX")
for build in before after
do
    src="$out/$build"
    mkdir -p "$src"
    git archive bd3aface | tar -x -C "$src"
    git archive "$rev" examples/shoreline_loads.rs tests/shoreline.rs | tar -x -C "$src"
    if [ "$build" = after ]
    then
        git show "$rev:src/displacement.rs" > "$src/src/displacement.rs"
    fi
    (
        cd "$src"
        export CARGO_TARGET_DIR="$src/target"
        cargo test --frozen --release --no-default-features --test shoreline -- --nocapture
        cargo build --frozen --release --no-default-features --example shoreline_loads
    )
done
python3 -B benchmarks/parts/test_paired.py
python3 -B benchmarks/parts/paired.py "$out/new.csv.gz" --pairs 180 --collect-water \
    "$out/before/target/release/examples/shoreline_loads" \
    "$out/after/target/release/examples/shoreline_loads"
python3 -B benchmarks/parts/paired.py benchmarks/parts/shoreline.csv.gz --suite water --pairs 180
```
