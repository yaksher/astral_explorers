# Sliding across unequal caps

A sliding tank turns just enough to tilt the two flat ends during compression. If one end is wider, the contact disk can be much closer to one axis than to the other. Measuring the separation of the axes overstates or understates the compression at the disk. The pressure solver repeatedly shortens the step to reconcile the height it predicted with the height it measures. [Computing both heights at the disk](../../src/encounter.rs) removes the discrepancy without changing the 0.2 µm retry tolerance.

## Pressure before release

Run `cargo test --frozen --no-default-features --lib t04_tilted -- --nocapture`. The plane test intersects the contact normal with each original plane at both signs of tilt and in both orders, with one disk inside the other and with partial overlap. Before the change the first midpoint missed by 5.99 µm. The check now bounds twice the midpoint error and the gap error separately at 1 nm.

[The flight test](../../src/tilted_caps.rs) starts a pilot (`KSP7 0 AaBaDa`) and a loose 2,250 kg T-22 (`KSP7 0 Ba`) in the 180 km Earth orbit. From a 1 mm gap, close at 1.9 m/s with 0.8 m/s transverse slip. Vary the initial offset perpendicular to both velocities. Compare one advance to 160 advances of 25 µs each, stopping 4 ms after contact while the pressure disk is still active in all seven cases.

Compare the sum of relative kinetic energy, both spins, frame strain and vibration, stored contact energy and reported loss against free flight at the same epoch. At 400 mm the old residual was 0.34497% in one advance and 0.34496% in 160 advances despite 4,175 and 4,393 accepted steps. The corrected runs took 26 and 160 steps at every offset. The largest absolute residual was 0.000154%. The largest differences between schedules were 0.742% for peak force, 0.0403% for the impulse vector and 0.0613% for loss. These are refinement checks using the [T04](../../design/validation.md#t04--shared-loaded-cut-fixture) limits. The separate loaded-cut reference remains necessary.

## CPU through release

The [archive](tilted_caps.csv.gz) covers 30 randomized release process pairs on an Apple M3 Max, arm64 macOS 27.2.1, Rust 1.95.0, 15 pairs per order. Both executables use `0f4e3a6f` with the same test overlay, differing only in `cap_disk`. For each offset each process warms up once, then measures 101 fresh advances of 50 ms starting at contact. The [thread CPU clock](../../examples/common/thread_clock.rs) covers `step_to` through release, excluding setup and cloning. Each run completes one encounter, exits compression and reaches its deadline. The step count covers coupled pressure only.

| Offset (mm) | Steps before → after | p95 CPU (ms) before → after | Paired p95 change (95% interval) | Paired p99 change (95% interval) |
|---:|---:|---:|---:|---:|
| 0 | 145 → 144 | 0.885 → 0.828 | −2.49% [−6.68, +3.84] | −1.57% [−10.95, +3.47] |
| 20 | 184 → 145 | 1.127 → 0.846 | −17.72% [−21.52, −15.05] | −17.19% [−23.24, −11.82] |
| 80 | 1,549 → 159 | 9.977 → 0.967 | −88.83% [−90.16, −87.62] | −88.56% [−90.40, −87.35] |
| 100 | 2,312 → 137 | 15.799 → 0.855 | −93.87% [−94.34, −92.57] | −93.38% [−94.24, −92.74] |
| 120 | 2,820 → 94 | 18.053 → 0.598 | −95.77% [−96.71, −95.34] | −95.86% [−96.84, −95.40] |
| 200 | 3,967 → 49 | 24.466 → 0.450 | −98.10% [−98.31, −97.85] | −98.14% [−98.36, −97.83] |
| 400 | 5,373 → 28 | 35.374 → 0.382 | −98.82% [−99.00, −98.64] | −98.83% [−98.96, −98.64] |

Times are medians of per-process nearest-rank percentiles. Percentages are medians of changes within pairs. The [report](tilted_caps.py) resamples entire pairs 10,000 times. Both intervals include zero at zero initial offset. This comparison covers a specific contact workload. It excludes rendering, populated fleets and unrelated flight work.

The two models give different physical results. For example, at 400 mm the normal impulse changes from 2,591.006 to 2,592.481 N·s and the recorded loss from 2,058.842 to 2,044.632 J. Steps, peak force, both logged impulse components and loss must repeat exactly within each build. The Rust check also compares all three impulse components on each repetition. The 4 ms energy bound applies only while the disk is engaged. A full energy check after handoff has to include the residual vibration and its subsequent damping.

## Spin correction on release

For [21-S5](../../tracker/21.md#spin-during-position-correction-21-s5), repeat the same seven cases on model 359 (`1c23ba92`) and model 361 (the commit adding `src/intercraft/separation.rs`). Each binary includes the timing fixture. Use the build and collection commands below, extracting the two complete revisions without an overlay or geometry patch. Change the pair count to 40. To read the [independent sample](tilted_spin.csv.gz), run `python3 -B benchmarks/encounters/tilted_caps.py benchmarks/encounters/tilted_spin.csv.gz --pairs 40`.

All seven pressure step counts stayed fixed across 56,560 advances. Median paired p95 changes ranged from −0.82% at 20 mm to +2.36% at 400 mm. At 120 mm the correction raised the median of process p95 times from 1.182 to 1.193 ms, with a paired change of +2.00% [−0.57, +5.81]. All seven p95 and p99 intervals included zero. Other builds were running on the same M3 Max during this sample. Use the within-pair comparisons. Absolute times depend on system load and differ from the earlier geometry trial.

## Reproduce

From the repository root, validate the archive and the reader.

```sh
python3 -B benchmarks/encounters/tilted_caps.py benchmarks/encounters/tilted_caps.csv.gz --pairs 30
python3 -B -m unittest discover -s benchmarks/encounters -p test_tilted_caps.py
```

For a new sample, use a checkout with the source history and cached Cargo dependencies. The benchmark retains the old model identifier in both temporary source trees to isolate the geometry change. The collector requires a fresh output file.

```sh
set -eu
unset ASTRAL_STOCK_PARTS ASTRAL_KSP_PARTS
rev=$(git log -1 --diff-filter=A --format=%H -- src/tilted_caps.rs)
lab=$(mktemp -d)
export RUSTC_WRAPPER= CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=3
for side in before after; do
    mkdir "$lab/$side"
    git archive 0f4e3a6f | tar -xf - -C "$lab/$side"
    git archive "$rev" src/compression.rs src/encounter.rs src/tilted_caps.rs |
        tar -xf - -C "$lab/$side"
done
python3 - "$lab/before/src/encounter.rs" <<'PY'
from pathlib import Path
import subprocess, sys
path = Path(sys.argv[1])
old = subprocess.check_output(["git", "show", "0f4e3a6f:src/encounter.rs"], text=True)
new = path.read_text()
def disk(src):
    return src[src.index("pub(crate) fn cap_disk("):src.index("/// Inscribe a disk")]
assert disk(old) != disk(new)
path.write_text(new.replace(disk(new), disk(old)))
PY
for side in before after; do
    export CARGO_TARGET_DIR="$lab/target-$side"
    cargo test --frozen --release --no-default-features --lib --no-run \
        --manifest-path "$lab/$side/Cargo.toml" --message-format=json >"$lab/$side.json"
    python3 - "$lab/$side" <<'PY'
from pathlib import Path
import json, shutil, sys
base = Path(sys.argv[1])
binary, = (r["executable"] for line in base.with_suffix(".json").open()
           if (r := json.loads(line)).get("executable")
           and r["target"]["name"] == "astral_explorers")
shutil.copy(binary, str(base) + "-test")
PY
done
"$lab/after-test" t04_tilted --nocapture
python3 -B benchmarks/encounters/tilted_caps.py "$lab/run.csv.gz" \
    --pairs 30 --collect "$lab/before-test" "$lab/after-test"
```

Running `"$lab/before-test" t04_tilted --nocapture` reproduces both failed checks. The report prints p50, p95 and p99 in nanoseconds and percentage changes.
