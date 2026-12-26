# Exposure after flex and joint motion

A braked inspection arm took **371 ns at p95**, down from 640 ns, for geometry refresh and its first load. A single moving Kestrel member cost 1.26 µs, down from 1.88 µs. The active arm and actual Kestrel launch changed by less than 1% in either direction. Dense panel motion cost 0.98% more at p95.

## What changed

The [hull](../../src/contact.rs) already writes each new pose. Compare its bits with the old pose in the same slot and move the [airframe sites](../../src/airframe.rs) from the first change through the last. Refresh any [axial seam](../../src/exposure.rs) with either neighbour in that range. Leave an unchanged pair of hull and airframe alone. Keep computing the collision bound for the whole hull.

A new layout, a dirty hull, recovery to rest or a folded hull needs a full pass. When both ends flex without joint or crush offsets, assume a dense change to avoid comparing poses. Rebuild all seams when the affected span covers at least half the sites or there are already exposed shoulders. This preserves load order when a shoulder disappears. Stage creation, trial geometry and new fragments still initialize every site.

## Comparison

[The fixture](../../src/refresh_fixture.rs) uses the last flying group with its original fuel and stowed gear. Each call includes pose updates, site and seam refresh, mass properties and a first aerodynamic load with individual forces, moments, heating and eight thermal zones. The air velocity in m/s is 315 × (0.06, 1, −0.04), the angular velocity in rad/s is (0.031, 0.007, −0.026), the air density is 0.41 kg/m³, the sound speed is 300 m/s and the temperature is 223 K.

- **Drive** and **braked** replay the first and last 180 of 600 recorded structural inputs at 60 Hz. In Earth orbit the inspection arm's targets are 100%, 100% and 48%. The last 180 inputs are identical. **Launch** replays the first 180 inputs of a full-throttle Kestrel launch.
- **Held** repeats the same offset on the first member. **Sparse**, **half** and **dense** cycle four bends on the middle member, the first half or all members. The arm, Kestrel, panel fixture and column bank have 6, 18, 64 and 512 members respectively.
- Input acquisition and hashing are outside the timer. All rows use the same prescribed air, even for poses recorded in orbit. These are isolated CPU costs. Actual flights vary in airspeed, heating, fuel, control inputs and the share of time spent updating geometry.

The [series](exposure/live.csv.gz) has 240 randomized process pairs, 120 per order, on an Apple M3 Max running arm64 macOS 27.2.1 and Rust 1.95.0. Both builds used release, thin LTO, one codegen unit and no desktop features. After warm-up each process contributed 101 thread CPU samples per case. Each sample averages 4–424 calls, for 144,082,560 timed calls in total. Every pair matched on the fingerprints of inputs, hulls, airframes and readouts for all 19 cases.

Each time column gives the median of the process p95s. Changes are medians of paired percentage differences with 95% intervals from 10,000 resamples of process pairs. Negative means less CPU time. The highest p99 upper bound was +1.78% on the densely flexing panels.

| Craft and input | p95 before → after (ns) | p95 change [95% interval] | p99 change [95% interval] |
|---|---:|---:|---:|
| arm, drive | 644.5 → 647.5 | +0.48% [−0.31, +1.24] | −0.14% [−1.13, +1.15] |
| arm, braked | 640 → 371 | −41.84% [−42.49, −41.29] | −41.50% [−42.15, −40.94] |
| kestrel, launch | 1893.5 → 1880 | −0.23% [−0.87, +0.16] | −0.39% [−0.85, +0.30] |
| arm, held | 523 → 275 | −47.73% [−48.12, −47.31] | −46.95% [−47.48, −46.61] |
| kestrel, held | 1920 → 1228.5 | −36.88% [−37.44, −36.35] | −36.35% [−36.87, −35.83] |
| wings, held | 9718.5 → 6967.5 | −28.58% [−29.00, −28.25] | −28.59% [−28.83, −28.12] |
| columns, held | 92546.5 → 76067.5 | −17.93% [−18.61, −17.27] | −15.84% [−16.54, −15.20] |
| arm, sparse | 550.5 → 366 | −33.49% [−33.75, −33.08] | −33.06% [−33.46, −32.27] |
| kestrel, sparse | 1883 → 1264.5 | −33.65% [−34.14, −33.14] | −32.79% [−33.47, −32.18] |
| wings, sparse | 9738.5 → 7096 | −27.06% [−27.56, −26.68] | −27.12% [−27.79, −26.64] |
| columns, sparse | 92109 → 76583 | −16.71% [−17.42, −16.34] | −15.19% [−15.93, −14.37] |
| arm, half | 575 → 452 | −22.06% [−22.53, −21.49] | −21.34% [−22.08, −20.92] |
| kestrel, half | 2061 → 1730.5 | −16.52% [−16.97, −15.82] | −16.29% [−16.89, −15.59] |
| wings, half | 9891 → 8603.5 | −12.87% [−13.28, −12.53] | −12.45% [−12.98, −11.97] |
| columns, half | 102083 → 95874.5 | −6.94% [−8.17, −5.79] | −6.43% [−7.51, −5.37] |
| arm, dense | 585.5 → 589 | +0.52% [−0.33, +1.42] | +0.67% [−0.17, +1.33] |
| kestrel, dense | 2057.5 → 2066 | 0.00% [−0.54, +0.71] | +0.05% [−0.73, +0.69] |
| wings, dense | 9840.5 → 9947.5 | +0.98% [+0.49, +1.27] | +1.03% [+0.18, +1.78] |
| columns, dense | 108916.5 → 109202.5 | −0.36% [−1.40, +0.46] | −0.05% [−0.97, +0.88] |

## Earlier trials

These used only the 16 prescribed cases at `8a6a1842`. Compare within pairs because the machine load varied across runs.

| Trial | Pairs | Result |
|---|---:|---|
| [span](exposure/span.csv.gz) | 120 | Checking every previous pose helped sparse Kestrel by 32.84% at p95. For dense columns the p99 upper bound reached +5.02%. |
| [fused](exposure/fused.csv.gz) | 180 | Moving sites during the pose walk increased dense arm p95 by 14.03%. |
| [edges](exposure/edges.csv.gz) | 180 | Searching inward from both ends increased dense arm p99 by 6.30% and dense Kestrel p99 by 4.73%. |
| [elastic](exposure/elastic.csv.gz) | 180 | Assuming dense motion when both ends flex retained a 33.07% sparse Kestrel gain at p95. The highest p99 upper bound was +2.39%. |

The final comparison uses `2cdd96c2`, which includes the fix for [removing a joint pose](../../tracker/40.md#removing-an-actuator-pose-40-s2). When a joint rig exists, the refresh can also skip looking for an active elastic member.

## Reproduce

Run from the project root. The first commands check the recorded samples without rebuilding.

```sh
python3 -B benchmarks/parts/test_paired.py
python3 -B benchmarks/parts/paired.py benchmarks/parts/exposure/live.csv.gz --suite exposure --pairs 240
for name in span fused edges elastic
do
    count=180
    if [ "$name" = span ]
    then
        count=120
    fi
    python3 -B benchmarks/parts/paired.py "benchmarks/parts/exposure/$name.csv.gz" --suite prescribed --pairs "$count"
done
```

For a new comparison use a shell with the stock assets and cached Rust dependencies. The script builds the same test fixture on both versions, runs the numerical comparison in both binaries and writes a new series under `$work`. Leave `TRIAL` unset for the final test. Set it to a trial name above to restore that trial's fixture and source changes.

```sh
set -eu
export RUSTC_WRAPPER= CARGO_INCREMENTAL=0
unset ASTRAL_KSP_PARTS ASTRAL_STOCK_PARTS
root="$PWD/benchmarks/parts"
work=$(mktemp -d)
revision=$(git log -1 --diff-filter=A --format=%H -- benchmarks/parts/exposure/live.csv.gz)
trial=${TRIAL:-live}
pairs=180
case "$trial" in
    live) pairs=240 ;;
    span) pairs=120 ;;
    fused|edges|elastic) ;;
    *) exit 1 ;;
esac
for build in before after
do
    tree="$work/$build"
    mkdir -p "$tree"
    if [ "$trial" = live ]
    then
        git archive 2cdd96c2 | tar -x -C "$tree"
        git archive "$revision" src/lib.rs src/craft/routing/performance.rs \
            src/flight.rs src/refresh_fixture.rs | tar -x -C "$tree"
        if [ "$build" = after ]
        then
            git archive "$revision" src/airframe.rs src/contact.rs src/debris.rs \
                src/exposure.rs src/frame.rs src/ground.rs src/robotics.rs | tar -x -C "$tree"
        fi
    else
        git archive 8a6a1842 | tar -x -C "$tree"
        git archive "$revision" src/refresh_fixture.rs | tar -x -C "$tree"
        (
            cd "$tree"
            export GIT_CEILING_DIRECTORIES="$work"
            gzip -dc "$root/exposure/fixture.patch.gz" | git apply -
            patch="$root/exposure/$trial.patch.gz"
            if [ "$build" = before ]
            then
                gzip -dc "$patch" | git apply --include=src/flight.rs -
            else
                gzip -dc "$patch" | git apply -
            fi
        )
    fi
    if [ "$build" = before ]
    then
        (cd "$tree" && python3 -B - <<'PY'
from pathlib import Path
p=Path('src/refresh_fixture.rs')
s=p.read_text()
a=s.index('        self.hull\n            .update_geometry(')
b=s.index('    fn sample',a)
p.write_text(s[:a]+"""        if self.hull.articulate(flex, rig) {
            self.hull.update_sites(&mut self.air, self.row);
        }
    }

"""+s[b:])
PY
        )
    fi
    CARGO_TARGET_DIR="$tree/target" cargo test --release --frozen --no-default-features \
        --manifest-path "$tree/Cargo.toml" --lib --no-run --message-format=json > "$tree/build.json"
    python3 -c 'import json, shutil, sys
for line in sys.stdin:
    item = json.loads(line)
    if item.get("executable") and item["target"]["name"] == "astral_explorers":
        shutil.copy(item["executable"], sys.argv[1])
        break
else:
    raise SystemExit("missing library test executable")' "$work/$build-test" <"$tree/build.json"
    "$work/$build-test" t07_moving_seams
done
if [ "$trial" = live ]
then
    python3 -B "$root/paired.py" "$work/live.csv.gz" --pairs "$pairs" \
        --collect-exposure "$work/before-test" "$work/after-test"
else
    (cd "$root" && python3 -B - "$work" "$trial" "$pairs" <<'PY'
import paired, sys
from pathlib import Path
d = Path(sys.argv[1])
paired.collect(d / (sys.argv[2] + ".csv.gz"), [d / "before-test", d / "after-test"],
               int(sys.argv[3]), exposure=True)
PY
    )
    python3 -B "$root/paired.py" "$work/$trial.csv.gz" --suite prescribed --pairs "$pairs"
fi
```
