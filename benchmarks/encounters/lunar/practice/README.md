# Moon impact practice

[31-lunar-practice](../../../../tracker/31.md#moon-impact-practice-31-lunar-practice) · [Launch conditions](../../../../src/flight/lunar_impact.rs) · [Original test](../../../../src/ground/fast_ground.rs) · [Comparison](../../../../src/mission/paused_step/tests/lunar.rs)

Choose **Scenarios → Moon impact** and start either approach. **Vertical**
is perpendicular to the hillside. The instruments use the radial vertical,
so the same approach can show lateral speed and tilt. Both choices use a
1,050 kg capsule and empty T-22 tank. Both arrive at 8 km/s relative to
the moving ground. The angled approach has 4.8 km/s inward and 6.4 km/s
along the slope.

[Picker](picker.jpg) · [Vertical approach](vertical.jpg) · [Angled approach](angled.jpg) · [Vertical breakup](vertical-split.jpg) · [Angled breakup](angled-split.jpg)

## Reading the first tick

Start paused at 1×. Use **7** to make one ordinary step. The first step
stops early. Use **8** to show or hide flashes at the same instant, or
**P** to run or pause. Each has a clickable and touchable control.
**Auto** frames the nearby breakup, then settles on the original rotating
site. Scroll or pinch to zoom. Once the pieces fly away, **V** follows
the capsule and **C** returns to the site. Debris can leave the shot.

| Approach | Initial hull clearance | First stop in seconds | Tick 4 in seconds | Terrain revisions | Trials by tick |
|---|---:|---:|---:|---|---|
| Vertical | 8 m | 0.004531606141816321 | 0.05453160614181632 | 2, 4, 5, 5 | 25, 130, 106, 67 |
| Angled | 4.8 m | 0.0022475961891135353 | 0.05224759618911354 | 3, 6, 6, 6 | 41, 140, 15, 9 |

[Observed rows](ticks.csv) use the unmodified fixture's columns and
one-based control ticks. The first request is interrupted in both cases.
All eight reached states retain 1,050 kg, one debris body and an inactive
pilot. Neither approach hits the work limit.

## Independent comparison

The reference came from clean `04ffed92d58354c07bd4daaa8f0612dd26bc92c1`
before adding the practice code. Use the same compiler, profile and
thread setting for both. Set `out` to a new absolute directory accessible
from both checkouts. Run the first block at the reference commit.

```sh
export RUSTC_WRAPPER= CARGO_BUILD_JOBS=1 CARGO_NET_OFFLINE=true
export CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0 ASTRAL_PHYSICS_THREADS=1
export CARGO_TARGET_DIR="$PWD/target/lunar-control"
out="$PWD/target/lunar-observations"
mkdir -p "$out"
for case in ground-normal ground-oblique
do
  GROUND_CASE="$case" GROUND_OUT="$out" cargo test --frozen --lib -- \
    flight::ground::fast_ground::fast_ground --exact --test-threads=1
done
```

In the practice checkout, retain the environment and set a private target.

```sh
export CARGO_TARGET_DIR="$PWD/target/lunar-candidate"
LUNAR_REFERENCE="$out" LUNAR_OUTPUT="$out" cargo test --frozen \
  --lib --bin astral-explorers -- lunar_impact --nocapture --test-threads=1
```

`LUNAR_REFERENCE` enables independent comparisons at all four ticks per
case. With it, every serialized Flight byte matched the reference files
for uninterrupted input, paused command steps, live keyboard or pointer
input and decoded KMR replay. The test also compares the full CSV rows,
including requested and reached time, interruptions, terrain revisions,
mass, debris count and solver work. Bincode excludes transient caches.
Ticks 5–8 compare against continuously running input within the practice
build. The P key resumes the same writer, whose suspended snapshot agrees
after advancing to the published tick. No timing or continuous penetration
claim follows from these boundary checks.

The file test saves both broken craft at tick 4, restores the private slots,
checks the original site against a rotated point, retries the loaded instant
and advances once more. An ordinary lunar orbit with the same dry craft
retains its regular camera before and after save, load and retry. KMR v18
origins 15 and 16 reuse the existing byte with no target. Invalid origins,
a wet tank and a nonempty target fail even with valid checksums.
KSS stores the approach via the existing practice vessel name.
Models remain 453 and 454. No solver, controller, trajectory or reference
fixture changed.

## Offscreen Metal

Run on a Metal host with a private profile. The generated four-tick
recordings are optional test products. No tape is required to play.

```sh
cargo build --frozen --bin astral-explorers
bin="$CARGO_TARGET_DIR/debug/astral-explorers"
mkdir -p "$out/home"
export HOME="$out/home"
"$bin" --capture "$out/picker.png" scenarios --lunar-impact
for angle in vertical angled
do
  "$bin" --capture "$out/$angle.png" lunar-impact "$angle" --paused
  "$bin" --capture "$out/$angle-split.png" lunar-impact "$angle" --tick 1 --paused --hide-flashes
done
"$bin" --capture "$out/replay.png" recording "$out/ground-oblique.kmr" --tick 4
```

The images use the practice branch alone. Paused presentation of freshly
excavated terrain is tracked separately in `30-lunar-view`.

## Verification on Apple silicon

The focused run used the two environment variables above and these
filters with one test thread.

```sh
cargo test --frozen --lib --bin astral-explorers -- \
  lunar_impact saturn_strike main_menu::tests:: mission::paused_step::tests:: \
  mission::files::tests:: recording::tests:: spatial::flight_camera::tests:: \
  guided_landing hypervelocity --nocapture --test-threads=1
```

36 library and 57 desktop tests passed. Four opt-in tests stayed ignored
(one imported catalogue, two loopback networking checks and isolated
reload timing). Both Saturn speeds, the previous hypervelocity exercise
and the guided Moon landing passed. The standalone `--mission` completed
at T+468991.0 s, with 0.35 m/s surface contact and 8.5% fuel. Formatting
and Git whitespace checks passed.

The menu test uses simulated keyboard, mouse and touch input and checks
labels at 800 × 450 at 70%, 100% and 120%. Camera tests project both
pieces at the first split and the rotating site through tick eight, with
a separate 3× zoom check. The 28 offscreen Metal captures include the
scenario list, picker, both openings, first splits and fourth ticks at the
same three scales, plus both first flashes and both fourth-tick replays.
A first-tick part can be hidden by the old surface on this branch while
the renderer waits for the flash. Projection alone does not test occlusion.
The linked JPEGs are reduced previews from the 100% captures.

Raw PNGs (`lunar-*.png`), independent exports (`baseline/`), recordings,
`reg2.log` and `guided.log` remain in
`/private/tmp/astral-31-lunar-practice-04ffed92-c79/target/lunar/`.
