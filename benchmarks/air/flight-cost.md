# Aerodynamic cost across flight and design

On this arm64 Mac, searching from Mach 0.05 to 5 on a complete aircraft took 75–80% less CPU time. Spear's search fell from 5.63 ms to 1.41 ms. With rotation, computing forces alone took 14–23% less CPU time across the four fixtures. Computing moments, part loads and heating as well saved 4.5–6.9%. The entire high-altitude cruise and replay used 5.5% less CPU time.

All tables use release builds with Rust 1.95.0. **Before** and **After** are separate medians. **Time saved** is the median of `100 × (1 − after / before)` calculated within each pair. **Faster pairs** counts strict improvements. A row near zero with half the pairs faster gives little evidence of a change. Timings depend on the machine, other workloads and code placement.

## Flight

The [load test](README.md#flight-loads) steps through Mach 0.18–5 at angles from −20° to +20°. Force-only samples model the intermediate trajectory evaluations. Full samples include aerodynamic heating at fixed wall temperatures. The 64-part case places 56 panels around eight central parts. Every accumulated load sum matched its reference. [Thread CPU measurements](flight-loads.csv).

| Craft | Spin | Flight load calculation | Before (ns) | After (ns) | Time saved | Faster pairs |
|---|---|---|---:|---:|---:|---:|
| Kestrel | No | Force only | 763.6 | 628.5 | 18.0% | 21/24 |
| Kestrel | No | Full | 929.8 | 900.8 | 3.1% | 22/24 |
| Kestrel | Yes | Force only | 1,109.9 | 954.0 | 13.9% | 24/24 |
| Kestrel | Yes | Full | 1,370.5 | 1,303.0 | 4.5% | 22/24 |
| Spear | No | Force only | 562.7 | 438.9 | 22.3% | 23/24 |
| Spear | No | Full | 717.3 | 666.2 | 8.2% | 22/24 |
| Spear | Yes | Force only | 766.6 | 590.2 | 22.7% | 24/24 |
| Spear | Yes | Full | 938.7 | 879.6 | 6.9% | 24/24 |
| Dove | No | Force only | 562.2 | 448.7 | 20.9% | 24/24 |
| Dove | No | Full | 714.0 | 678.0 | 5.9% | 21/24 |
| Dove | Yes | Force only | 790.7 | 628.8 | 20.2% | 24/24 |
| Dove | Yes | Full | 962.7 | 907.8 | 5.7% | 20/24 |
| 64 parts | No | Force only | 2,779.7 | 2,381.5 | 16.3% | 22/24 |
| 64 parts | No | Full | 3,619.3 | 3,595.9 | 0.3% | 12/24 |
| 64 parts | Yes | Force only | 5,215.5 | 4,321.5 | 17.5% | 22/24 |
| 64 parts | Yes | Full | 7,036.7 | 6,563.1 | 5.0% | 19/24 |

For steady flight with 64 parts, full loads were faster in only half the pairs. The 0.3% median saving is inconclusive.

In a separate [cold-skin comparison](flight-cold.csv), a fixed cold surface replaces the live temperature field. Wall time fell 4.7–12.3% across eight rotating and steady cases. The fixture named Section in that file is the cambered jet.

## Airfoil editor

The [panel timing](../../src/editor/airfoil/optimize/timing.rs) measures the section search alone. The [aircraft timing](../../src/editor/airfoil/optimize/aircraft.rs) includes fitting, testing the linked copies and building the before and after chart. Both use 4° incidence. Each launch contributes the median of 41 panel searches or 11 aircraft searches. [Worker CPU measurements](flight-search.csv).

| Design | Mach interval | Before (ms) | After (ms) | Time saved | Faster pairs |
|---|---|---:|---:|---:|---:|
| Panel | 0.20–0.50 | 0.062 | 0.018 | 71.0% | 24/24 |
| Panel | 0.60–0.90 | 0.068 | 0.022 | 67.6% | 24/24 |
| Panel | 1.20–2.00 | 0.078 | 0.026 | 66.7% | 24/24 |
| Panel | 0.05–5.00 | 0.148 | 0.069 | 53.4% | 24/24 |
| Cambered | 0.30–0.80 | 1.324 | 0.609 | 54.0% | 24/24 |
| Cambered | 0.05–5.00 | 4.722 | 1.119 | 76.2% | 24/24 |
| Spear | 0.30–0.80 | 1.834 | 0.789 | 57.1% | 24/24 |
| Spear | 0.05–5.00 | 5.635 | 1.405 | 75.1% | 24/24 |
| 64 parts | 0.30–0.80 | 6.393 | 3.186 | 50.1% | 24/24 |
| 64 parts | 0.05–5.00 | 28.343 | 5.584 | 80.3% | 24/24 |

The shortcuts reuse the [same chord coordinates](../../tracker/42.md#sampling-a-drawn-section) and the force curves of unchanged panels. During ranking, the [fixed-direction pressure calculation](README.md#fixed-direction-pressure) reduces a speed sweep to two force coefficients per design. The full tunnel still confirms the winner. Repeating all trials with a separate tunnel per candidate gave the same results on [twelve aircraft searches](../../tracker/42.md#fixed-direction-pressure).

## Wind tunnel and powered flight

The [tunnel program](../../examples/panel_perf.rs) runs 22 batches of 16,384 samples per launch. Process CPU time includes startup and the first warm batch. CPU time per sample fell 11.8–22.5%. The three fixtures kept identical sums of lift, drag and pitch. [Tunnel measurements](flight-wind.csv).

| Wind tunnel | Before (ns) | After (ns) | Time saved | Faster pairs |
|---|---:|---:|---:|---:|
| Kestrel | 998.0 | 851.4 | 11.8% | 16/16 |
| Survey | 641.6 | 518.3 | 16.8% | 16/16 |
| 64-part | 3,954.3 | 3,040.2 | 22.5% | 16/16 |

The [cruise comparison](compare_cruise.py) includes startup, the runway climb, the high cruise, the throttle cut and reacceleration, recording, replay and snapshot verification. Each execution flies 25,715 ticks twice. Inputs and flight reports matched across all pairs. These are headless process CPU seconds. [Flight measurements](flight-cruise.csv).

| Powered cruise and replay | Before (s) | After (s) | Time saved | Faster pairs |
|---|---:|---:|---:|---:|
| Spear, high cruise | 0.540 | 0.512 | 5.5% | 16/16 |

The full flight includes engine, controller, structural, thermal and trajectory integration. It excludes rendering. These tests measure the cost of preserving the game model. They do not establish real-aircraft accuracy.

## Reproduce the comparison

The reference is `4a99c40c`, which already has Mach-dependent sections, ailerons, structural tuning and the aircraft search. The two builds use that revision's model 337, stock catalogue, example aircraft and flight programs. Both builds use the same instrumentation. The tuned build also takes the aerodynamic changes from `7589acdf`. This keeps concurrent changes to other solvers out of the timings. To make two isolated trees, run the following in Bash from the repository root.

```bash
work=$(mktemp -d)
for name in base tune; do
    mkdir "$work/$name"
    git archive 4a99c40c | tar -xf - -C "$work/$name"
    git archive 7589acdf src/air_performance.rs examples/aero_trace.rs |
        tar -xf - -C "$work/$name"
done
git archive 7589acdf src/{air_sweep,airfoil_mesh,airframe,body_wave,craft,exposure,panels,slots,strips,wind}.rs \
    src/craft/{airfoil,config}.rs src/editor/airfoil/{optimize/aircraft,section}.rs \
    src/panels/section.rs src/recording/snapshot.rs | tar -xf - -C "$work/tune"

unset ASTRAL_KSP_PARTS CARGO_TARGET_DIR
export ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
for name in base tune; do
    (
        cd "$work/$name"
        cargo test --frozen --release --no-default-features --lib --no-run
        cargo test --frozen --release --bin astral-explorers --no-run
        cargo build --frozen --release --no-default-features \
            --example panel_perf --example supersonic --example aero_trace
    )
done
```

Use the two printed library test paths for `LIB_BASE` and `LIB_TUNE`, and the two desktop test paths for `APP_BASE` and `APP_TUNE`. Run the scripts from the repository root on macOS or Linux with quiet background activity. Keep the paired executable paths the same length. Each pair uses the same environment padding, cycling four sizes with both execution orders.

```bash
base="$work/base/target/release/examples"
tune="$work/tune/target/release/examples"
python3 -B benchmarks/air/compare_kernel.py "$LIB_BASE" "$LIB_TUNE" 24 \
    --flight --same-physics --vary-layout > "$work/loads.csv"
python3 -B benchmarks/air/compare_kernel.py "$LIB_BASE" "$LIB_TUNE" 24 \
    --same-physics --vary-layout > "$work/cold.csv"
python3 -B benchmarks/air/compare_search.py "$APP_BASE" "$APP_TUNE" 24 \
    --vary-layout > "$work/search.csv"
python3 -B benchmarks/air/compare_panels.py "$base/panel_perf" "$tune/panel_perf" 16 \
    --same-physics --vary-layout > "$work/wind.csv"
python3 -B benchmarks/air/compare_cruise.py "$base/supersonic" "$tune/supersonic" 16 \
    --vary-layout > "$work/cruise.csv"
```

For a separate [comparison of all four flight histories](README.md#compare-flight-observations-at-every-tick), use the same builds. The paired runs matched every input, printed flight report and observation byte over 62,357 ticks, counting their shared climb each time. Each program also replays its recording and checks the final snapshot within that build. The change to stored wake data makes snapshots from different builds unsuitable for byte comparison.

```bash
set -eu
for level in cruise high-cruise; do
    for cycle in '' --cycle; do
        for build in base tune; do
            prefix="$work/$build-$level$cycle"
            "${!build}/supersonic" "--$level" $cycle "$prefix.kmr" > "$prefix.txt"
            "${!build}/aero_trace" "$prefix.kmr" > "$prefix.bin"
        done
        for ext in kmr txt bin; do
            cmp "$work/base-$level$cycle.$ext" "$work/tune-$level$cycle.$ext"
        done
    done
done
wc -c "$work"/base-*.bin
```
