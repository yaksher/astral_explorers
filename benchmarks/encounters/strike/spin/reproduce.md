# Reproduce the spin trial

Use the repository root, a fresh directory, cached Cargo dependencies, Python 3.11+ and GNU timeout. The scripts export `745014cfc0dc218d7e23eb528278aedfe56a8138`, models 451/452. All commands below use independent release targets and one offline Cargo job per build. The original [Saturn V example](../../../../examples/saturn_crash.rs) is unchanged. The smaller input driver uses the prior [fixture exporter](../../high-speed/work/fixture.py), with only test scene constructors and their reach helper exposed. No solver instrumentation enters the timed builds.

## Establish the work first

```sh
set -eu
d=benchmarks/encounters/strike/spin
x=target/spin
mkdir -p "$x"
bash "$d/export.sh" "$x/profile" profile
(
  cd "$x/profile"
  export CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= CARGO_NET_OFFLINE=true
  timeout -k 2 350 cargo build --frozen --offline --release --no-default-features --example saturn_crash --example fast_work
)
bash "$d/count.sh" "$x/profile"
```

This stock diagnostic sets a thread-local owner while in the pilot and debris integration loops. Process totals across workers include discarded attempts. Each trace request resets the counters before stepping and reads them before hashing. Calling an internal timer in an example supplies no comparable measurements here.

## Build and verify

```sh
for arm in base trial; do
  for mode in small saturn; do
    p="$x/$arm-$mode"
    exe=fast_work
    if [ "$mode" = saturn ]; then exe=saturn_crash; fi
    bash "$d/export.sh" "$p" "$mode"
    if [ "$arm" = trial ]; then bash "$d/install.sh" "$p"; fi
    bash "$d/build.sh" "$p" "$exe" > "$p.build" 2>&1
  done
done
bash "$d/control.sh" "$x/base-small" "$x/trial-small"
python3 -B "$d/run.py" identity "$x" > "$x/ids.csv"
python3 -B "$d/run.py" check "$x" "$x/check-1-4" 1 4
python3 -B "$d/run.py" check "$x" "$x/check-2-5" 2 5
```

The primary trace includes the active ship, companions, debris, structural damage, contact starts and encoded terrain at every tick. The second pass discards durations before comparing every work and result column with [the reference](../../high-speed/work/ticks.csv). The 16 additional cases use the new base's own records because the earlier tapes predate the change to compression.

```sh
p="$x/shadow"
bash "$d/export.sh" "$p" small
bash "$d/install.sh" "$p"
python3 -B "$d/profile.py" "$p" shadow > "$p/fields.csv"
bash "$d/build.sh" "$p" fast_work > "$p.build" 2>&1
bash "$d/verify_shadow.sh" "$p"
```

The separate observer toggles the branch on and off. Its original solver recomputes every proposed omission. Compare the complete lunar contact-entry rows, including rejected work, in sequence on one worker and as sorted multisets on four. Per-step publications remain ordered in both. Each row stores owner, epoch, duration, position, velocity, attitude axes and angular momentum as floating-point bit patterns.

## Separate timing windows

The guarded confirmation uses `da99c757e98f0ca870d13290200e7152faed7723`, as pinned in [install.sh](install.sh). The 12-pair pilot used the earlier [pilot delta](pilot/arm.patch), before the torn-section exclusion and pose-only endpoint. For that arm only, run the build loop in a different fresh root and replace installation with `(cd "$p"; patch -p1 -f -F 0 < "$OLDPWD/$d/pilot/arm.patch")`. Run the identity and parity commands under that root. Do not apply the pilot patch on top of spin. The second window uses freshly built pairs from the guarded arm only.

Reserve a quiet slot before the following commands. Hold all other builds and simulations. Confirm binary identity, the completion of prior jobs and a clear live preflight. Keep all output under a new directory. The deadline here caps the whole launcher in addition to the 35 s child timeout.

```sh
mkdir "$x/pilot"
top -l 3 -s 1 -o cpu -n 14 -stats pid,command,cpu > "$x/pilot/preflight.log"
python3 -B "$d/run.py" identity "$x" | cmp "$x/ids.csv" -
timeout -k 1 52 python3 -B "$d/run.py" clock "$x" "$x/pilot/clock" 12 > "$x/pilot/order.log"
python3 -B "$d/run.py" identity "$x" | cmp "$x/ids.csv" -
```

After the quiet period, pack the original measurements. These commands compare every measured nonclock field again and retain a reference row for every tick.

```sh
python3 -B "$d/reduce.py" pack "$x" pilot 12
python3 -B "$d/reduce.py" read "$x/pilot/raw.zip" 12 "$x/pilot/summary"
```

For the guarded confirmation, use a separate fresh root and run the following instead. The original run used `x=target/spin/final` and an external limit of 175 s (the remaining time to 06:32:25 UTC at launch). Reserve enough room for preflight, all eight warmups and 480 scored processes. Check that the preflight is clear before launch, and release the host after checking the final identities. Reduce offline after the timing holds end.

```sh
mkdir "$x/final"
top -l 3 -s 1 -o cpu -n 14 -stats pid,command,cpu > "$x/final/preflight.log"
python3 -B "$d/run.py" identity "$x" | cmp "$x/ids.csv" -
timeout -k 1 175 python3 -B "$d/run.py" clock "$x" "$x/final/clock" 60 > "$x/final/order.log"
python3 -B "$d/run.py" identity "$x" | cmp "$x/ids.csv" -
# Offline, after all reservations have cleared
python3 -B "$d/reduce.py" pack "$x" final 60
python3 -B "$d/reduce.py" read "$x/final/raw.zip" 60 "$x/final/summary"
```

Each case gets one complete unscored warmup per arm followed by 12 or 60 balanced, randomly ordered pairs of new four-worker release processes. The 16 small cases share one process per arm per block. Cases in that process keep their order. Sum the 1/60 s simulation calls (including a shortened impact request) without setup or trace hashing. Record all ticks starting at zero. Nearest-rank p95 and p99 include tick zero, matching the preceding integrated study. The short controls have only three to five calls, so both percentiles equal the maximum. For each case and metric take the median within-block saving, 100 × (1 − trial/base). The interval is the 2.5–97.5 percentile of 10,000 resampled whole-pair medians. Report the two first-position groups separately. These are elapsed headless physics measurements. They cannot establish application frame rate.

## Contact and restoration checks

Use a separate clean test export. The expanded set includes supported and grazing motion, rotating bodies, edit boundaries, splashdown, landing rings, restores, the guided landing, and the full ground fixture with the slow landing held through two seconds.

```sh
bash "$d/export.sh" "$x/tests" saturn
bash "$d/install.sh" "$x/tests"
bash "$d/tests.sh" "$x/tests" > "$x/control-tests.log" 2>&1
bash "$d/resume.sh" "$x" > "$x/resume.log"
```

The [restore harness](resume.rs) links the same clean release libraries by path from Cargo's build messages. It drives one continuous run and another deserialized from the preceding published state before **every** tick. It compares the interruption flag and the serialized `Run` including the flight and terrain, then compares all eight trajectories across builds and worker counts. This is a simulation state round trip, without the outer user save envelope. No user saves enter the test.

## Companion wall trial

Use the companion revision by itself as the reference for this check. It deliberately changes some contacts. Do not compare those histories to unmodified `745014cf`. The [composition script](wall.sh) merges the spin changes over the wall patch in private copies, retaining the additional material witness passed to `solve_from`. The only adjacent change is the call spelling inside the pilot's contact branch. Check both the guard and the witness argument after any edits to those files.

```sh
git diff 745014cf 114f2fb7 -- src > "$x/114f2fb7.patch"
shasum -a 256 "$x/114f2fb7.patch"
# b3ea198a56059483124eda4b68d2a3481db2e59b883be1cd093fd1281727079a
w="$x/bed"
bash "$d/wall.sh" "$x/base-small" "$w" "$x/114f2fb7.patch"
for arm in base-small trial-small shadow; do
  bash "$d/build.sh" "$w/$arm" fast_work > "$w/$arm.build" 2>&1
done
WORKERS="1 2 4 5" bash "$d/control.sh" "$w/base-small" "$w/trial-small"
WORKERS="1 2 4 5" bash "$d/verify_shadow.sh" "$w/shadow" > "$w/shadow-sums.txt"
bash "$d/resume.sh" "$w" > "$w/resume.log"
```

The composed observer passes the real per-attempt start witness to the copied solver. It logs every successful wall witness as the epoch, duration, arm and correction vector in binary64 bits. On one worker compare in order. On multiple workers compare sorted multisets as well as the ordered publications. A missing wall log fails the check. For a combined build, export the identical integrated model once with the spin commit and once with just that change reverted. Keep the wall guard and pass the start witness into the ordinary solve. Expose the same fixtures in both exports, instrument a third copy of the former and rerun controls, shadows and restores. The new model needs its own tapes.

## Distant orbit check

Use [range.sh](range.sh) after preparing the base and wall controls above. The first argument must refer to the completed guarded confirmation tree. The output root must be fresh. Pass the source revision identified in the report. The script keeps the previous base release binaries read-only, constructs private release targets for the additional candidate, checks both terrain configurations, repeats the full worker grid and compares restores with the saved controls. Never time the diagnostics.

```sh
range_revision=969b1b7d81254e779058b59c1291f7cacb5e88b3
bash "$d/range.sh" "$x" target/spin/range "$range_revision"
python3 -B "$d/run.py" identity target/spin/range > target/spin/range/ids.csv
python3 -B "$d/verify.py" "$x/profile" "$x" target/spin/range > "$x/release-checks.csv"
cmp "$d/checks/release.csv" "$x/release-checks.csv"
```

The [diagnostic export](distance.py) counts entries to `clear_turn_contact`, calls reaching its final clearance test, calls farther away than the stock upper terrain shell plus the current contact range and direct `Terrain::levels` requests made inside those distant checks. It does not count the rest of the simulation as contact work. The one-part pod uses the game's circular Moon orbit template with SAS off. From the same vehicle and state the test constructs a single loose piece and advances it independently to the pilot's exact time. Do not add the piece to the encounter world. Repeat 600 game ticks at 1/60 s. The second input is the existing guided landing test from launch until the mission's first confirmed landing. Compare the two run logs with [the counts](checks/orbit.csv).

[verify.py](verify.py) compares the one-worker profile with the clean reference, checks the raw per-tick files at all four worker counts, compares all restored snapshots again and checks the lunar pose and wall logs. Its output has one row per **shadow run**. The standalone guarded shadow used 1 and 4 workers. The guarded wall check and both follow-up shadows used 1, 2, 4 and 5. There are no timing comparisons with the follow-up. The original profile remained in `target/spin/profile` while the guarded confirmation went under `target/spin/final`. For that layout use `python3 -B "$d/verify.py" target/spin/profile target/spin/final target/spin/range`.

Within [identity.csv](final/identity.csv) the four columns are executable name, arm, executable SHA-256 and example source SHA-256. The [confirmation](final/preflight.txt) and [pilot](pilot/preflight.txt) excerpts include the first cumulative sample. Use the last two for current load. The host clock in those excerpts is Central time (UTC−6). The process orders in the raw archives use UTC.

## Recompute the reports without a build

```sh
d=benchmarks/encounters/strike/spin
python3 -B "$d/test_results.py"
mkdir -p target/spin
python3 -B "$d/reduce.py" read "$d/pilot/raw.zip" 12 target/spin/recheck-pilot
python3 -B "$d/reduce.py" read "$d/final/raw.zip" 60 target/spin/recheck-final
```

Each ZIP retains the order including warmups, binary and example hashes, reference states and every measured tick. `summary.csv` contains medians across blocks, maximum over all scored calls, most expensive tick frequencies and total late calls. `effects.csv` contains paired median savings, bootstrap limits, execution-order splits and fixed ticks. `pooled.csv` treats all calls within one scene and arm as one distribution. The archived `deadlines.csv` shows both arms at each requested position and every position with at least one late call in either arm. The generated `positions.csv` gives the distribution and two deadline miss counts separately at **every** tick number. `blocks.csv` gives every individual process result including block −1, the unscored warmup. Never combine unrelated scenes into a weighted score.
