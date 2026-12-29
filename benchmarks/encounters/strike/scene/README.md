# Saturn V impact practice

Select **Scenarios → Saturn V impact**. Choose **1** for 500 m/s or
**2** for 250 m/s. Either speed opens paused. With neutral controls,
press **P** to run or tap **Resume**. The first tick contains contact.
The camera looks at the rotating launch deck in Auto. Drag to orbit,
pinch or scroll to zoom, **V** follows the pilot and **C** resets.
**Esc → Restart Scenario** repeats the paused approach. Loading a manual
save makes that instant the new retry point. Each speed keeps a separate
practice save.

## Reproduce the comparison

Run from the repository root with the locked dependencies cached. This
check uses the ordinary solver and has no wall-time qualification.

```sh
export CARGO_TARGET_DIR="$PWD/target/cargo" CARGO_BUILD_JOBS=1
export RUSTC_WRAPPER= ASTRAL_PHYSICS_THREADS=1
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cargo test --frozen --lib --bin astral-explorers -- saturn_strike joint_name_leaves data_switch_hides guided_landing main_menu::tests:: mission::files::tests:: recording::tests:: hypervelocity spatial::flight_camera::tests:: --test-threads=1
cargo test --frozen --bin astral-explorers -- mission::flight_touch::tests:: --test-threads=1
python3 benchmarks/encounters/strike/scene/verify.py
```

[verify.py](verify.py) compiles a private test copy of the unchanged
[benchmark](../../../../examples/saturn_crash.rs) with [checks.rs](checks.rs)
appended. Only the relative path of the trace module is expanded. The
benchmark's own `parked`, `DT` and `digest` serve as the reference. The
benchmark timer and main function never run. Find the 364 rows of
`parity.csv` and both generated KMR inputs under
`$CARGO_TARGET_DIR/strike-check`.

Both starts use `Session::recorded(Craft::lunar(), Start::SaturnStrike(speed))`
with `StrikeSpeed::Mps500` (KMR origin 13) or `StrikeSpeed::Mps250` (14).
The empty target field is intentional. The second vehicle is an independent
copy of the stock lunar ship, without a docking target. The deck ship
settles for one 1/60 s step before control tick 0. The other ship starts
inverted with a 1 m nose gap. Time in the table includes that setup step.

| m/s | Control tick | Epoch (s) | Step (s) | Cumulative hits | Debris | Pilot parts lost | Terrain revision |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 500 | 1 | 0.03333333333333333 | 0.01666666666666667 | 196 | 10 | 17 | 3 |
| 500 | 21 | 0.35034975371799548 | 0.00034975371799550 | 1022 | 16 | 17 | 7 |
| 500 | 181 | 3.01701642038465678 | 0.01666666666666661 | 1594 | 29 | 20 | 454 |
| 250 | 1 | 0.03333333333333333 | 0.01666666666666667 | 154 | 10 | 18 | 1 |
| 250 | 40 | 0.67652014103076130 | 0.00985347436409423 | 271 | 10 | 18 | 4 |
| 250 | 181 | 3.02652014103075517 | 0.01666666666666661 | 466 | 25 | 19 | 875 |

Observed on the 745014cf stock model 451. Ticks 21 and 40 are the first
shortened steps, respectively. Each call uses the next natural clock tick,
without adding the unused fraction to a later step. Both runs continued
through 181 ticks without a contact limit. See [selected rows](samples.csv)
for digests and mass. Mass is the sum of both current ship masses and
all tracked debris. It changes during breakup in the reference too.
The check compares the serialized ships, ordered contact starts, debris
and terrain at every boundary. Restart and decoded replay compare to
the same reference digests.

The suspended snapshots at ticks 0, 1 and 33 round-trip byte for byte.
At tick 0 the standard Suspend command clears the sticks. Negating
zero yaw in `Flight::steer` changes one serialized byte from 0 to 128
compared with the untouched reference. The same commands on both sides
give the same state. The resumed runs match the direct reference on
every subsequent tick. The live-writer test also saves and loads both
slots before and after contact, checks both roster rows and retries the
loaded instant.

The check establishes setup and replay parity with this build. It does
not measure interactive frame rate or bound overlap between samples.
The [high-speed report](../../high-speed/README.md) covers the known slow
500 m/s step. A model or physics change requires a fresh comparison.

## Offscreen views

On macOS with Metal, use the same build as the comparison. The optional
`--tick` counts natural control ticks after setup. Omitting it captures
the paused opening. Other normal capture options such as `--camera` work
after it.

```sh
cargo build --frozen --bin astral-explorers
app="$CARGO_TARGET_DIR/debug/astral-explorers"
out="$CARGO_TARGET_DIR/strike-check"
ASTRAL_EXPLORERS_UI_SCALE=120 "$app" --capture "$out/list.png" scenarios
ASTRAL_EXPLORERS_UI_SCALE=120 "$app" --capture "$out/speeds.png" scenarios --saturn
"$app" --capture "$out/opening.png" saturn 500
"$app" --capture "$out/breakup.png" saturn 500 --tick 33
"$app" --capture "$out/joint.png" saturn 250 --tick 65
"$app" --capture "$out/debris.png" saturn 250 --tick 181
"$app" --capture "$out/replay.png" recording "$out/strike-500.kmr" --tick 33
```

[Choose speed](speeds.jpg) · [Paused 500 m/s](opening.jpg) ·
[500 m/s, tick 33](breakup.jpg) · [250 m/s, tick 181](debris.jpg)

Metal rendered the list, speed chooser, both paused openings and
500/33 and 250/65 breakup frames at 1440 × 900 for UI scales 70%, 100%
and 120%. Replayed inputs showed the same deck view with the writer in
its recorded running state. The direct capture pauses at the requested
tick. The JPEGs above are reduced to 1152 pixels wide for review.
The 800 × 450 menu checks used synthetic input and measured text. They
do not establish physical touchscreen usability on a particular phone.
