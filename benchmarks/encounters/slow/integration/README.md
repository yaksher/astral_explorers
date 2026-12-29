# Combined impact slow-motion review

`23-impact-review` combines the accepted [local Moon contact evidence](../../lunar/local/)
and [paused slow-motion feature](../README.md) on the reviewed pool record.
The standard build keeps four physics workers. Models 453 and 454 and
the save and recording formats stay as described in the
[Moon acceptance report](../../lunar/README.md).

The first merge `e6d58a6080505ac20b89593860e1be0cf13eed99` brings
`c246d0203f430916444c65447223611344b45e75` onto
`7bf5060d14cb3b40180cf3e3128e68395a02a728`.
The second merge `283f38998af5544779aead3e6fd7c0a537f0dfde` brings
`bc1376c9ba4931a63f30aef6e0f94140c7af8aad` onto that result.
Both appendices in tracker/20 and tracker/23 were preserved in order.
The runtime and contents equal the slow-motion tip byte for byte.
The pool and contact reports are evidence only. The reviewed tree IDs
before adding this report are `423261e7717c5e8a3899d3430818fd0f44df8d57`
for lunar/local and `7c0d4bc14a0b38988a9d4632a9ca400788b5552c` for slow.
The runtime src tree is `2871912b00f8e7e027466822e6973f65789061f0`.

## Check results

- The ordinary arm64 release ran the full guided mission from
  /private/tmp with private data directories. Its output matched the
  verified Moon run at T+468991.0 s, touchdown at 0.35 m/s, 8.5% fuel,
  and 633 m/s remaining.
- [The natural controls](parity.csv) match all 2,329 publication rows at
  one and four workers. Each parked Saturn V pair at 500 and 250 m/s ran
  181 ticks, the fly-at-120 control ran 1,200, and the 14 pair and eight
  ground cases include both 8 km/s Moon approaches and fast Rendezvous.
  Fresh driver digests and work rows match the retained ordinary histories.
  The driver has its stopwatch disabled. The pair and ground exporter
  uses the retained ordinary release library test binary. Its library
  sources and fixtures are identical, and the fresh desktop writer
  independently reproduced both ground KMRs at each worker count.
- Eight new slow tests passed with one worker and again with four. They
  checked each publication against manual step, including ordered events,
  transient collision starts, exact flight bytes, recorded commands and
  reloaded snapshots. The twelve exported KMR and KSS files matched
  between worker counts. Both Saturn interruptions and both Moon first
  cuts matched the approved endpoints. The programmed cut stopped at
  0.34 ms. The request gate discarded excess time, even with a blocked
  writer or after rapid cancellation. Focus, menu and suspension
  withdrew work. A separate fixture took a slow step, stopped via menu,
  saved, loaded and restarted at the saved epoch with slow off.
- The focused desktop selection passed 49 tests, including the eight
  slow tests. The separate ordinary library warp selection passed 11.
  The opted-in loopback test passed separately. The excluded test
  measures memory and timing. All 74 legacy replay and recovery files
  matched the prior release byte for byte, including eight negative
  controls and both save generations at both Moon approaches. The
  release replays include fast Rendezvous hit/miss, both Saturn speeds,
  guarded warp, imported parts and the guided landing at tick 123469.

## Offscreen Metal

The unmodified release produced six KFR and PNG pairs and rendered all
six packets back to identical PNGs. The [Saturn V 500 m/s release view](previews/release-saturn-500.png)
shows the ordinary paused controls. Exact emission commands live in
[release.py](release.py).

The [wide vertical first split](previews/wide-active-hidden.png) shows
**Stop 0.1×** after synthetic key 9, with flashes hidden before the
first accepted step at 4.532 ms. The [narrow angled crater](previews/narrow-held-hidden.png)
shows **Slow 0.1×** and **Show flashes** at step 4, at 52.248 ms.
[Restoring the effects](previews/narrow-held-shown.png) shows the bright
flash at that same epoch. At both 1440 × 900 and 800 × 450, a second hide
matched the prior hidden packet and PNG exactly. The four controls fit
in both frames. The narrow frame has smaller text and the wide frame
crops part of the crater rim to show the pieces.

These eight captures use [synthetic input](fixture.rs) on real solo
writers, with the ordinary release rendering their KFRs through Metal
on the main thread. The first fixture tried native capture from a
Rust test worker, where the Metal host rejected it. The failed test,
source and binary remain with the raw evidence. The corrected fixture
records the frame in the test and replays it on the native main thread.
The fixture font differs from the ordinary capture font. These checks
cover selected layouts and behavior. Physical inputs, actual wall
cadence, frame-rate performance and other platforms remain unmeasured.

## Reproduce

Use an ordinary Apple silicon build and a Metal-capable session for the
offscreen steps. Run from the integration checkout. Existing evidence
lives under `target/impact-review`. Choose a fresh private output for
new runs on a volume with room for about 1.2 GiB of artifacts and
transient compiler output in addition to the host’s 1 GiB reserve.
The fixture linker reads the exact ordinary Cargo command for
the desktop binary and changes the entry source to a private test copy.
Its saved command and output identify the inputs. No alternate compiler
profile is used. Keep the calling shell’s home for Cargo and rustc so
rustup and the offline cache stay available. Private temporary files
are used throughout. Game and test processes get a private home
after compilation.

```bash
set -euo pipefail
repo="$PWD"
review="$repo/benchmarks/encounters/slow/integration"
lunar=/private/tmp/astral-23-lunar-check-04ffed92-7a4/target/lunar-check
strike=/private/tmp/astral-23-strike-integration-745014cf-7a4/target/strike-integration
reference=/private/tmp/astral-31-lunar-practice-04ffed92-c79/target/lunar/baseline
python=/opt/homebrew/bin/python3
run="$(mktemp -d /private/tmp/impact-review.XXXXXX)"
mkdir "$run"/{logs,home,tmp,serial,parallel,visual,controls}
export CARGO_TARGET_DIR="$run/cargo" CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0
export CARGO_NET_OFFLINE=true RUSTC_WRAPPER= ASTRAL_KSP_PARTS=
export ASTRAL_STOCK_PARTS="$repo/content/parts.toml"
export ASTRAL_PHYSICS_THREADS=4
export TMPDIR="$run/tmp"
git merge-base --is-ancestor 283f3899 HEAD
git diff --exit-code 283f3899 -- src native content Cargo.toml Cargo.lock build.rs Makefile
git rev-parse 283f3899 > "$run/logs/source"
cargo build --frozen --offline --release -j 1 --bin astral-explorers -vv > "$run/logs/build" 2>&1
app="$run/cargo/release/astral-explorers"
"$python" -B "$review/fixture.py" "$run"
bash "$review/counters.sh" "$run"

with_private_home() {
    env HOME="$run/home" "$@"
}

for item in 1:serial 4:parallel; do
    ASTRAL_PHYSICS_THREADS="${item%:*}" REVIEW_EXPORT="$run/${item#*:}" \
        with_private_home "$run/fixture-tests" paused_step::tests::slow:: --skip review_slow_ \
        --test-threads=1 --nocapture > "$run/logs/slow-${item%:*}" 2>&1
done
diff -rq "$run/serial" "$run/parallel"
REVIEW_SLOT="$run/controls/menu-save" with_private_home "$run/fixture-tests" review_slow_stops --test-threads=1
with_private_home "$run/fixture-tests" paused_step physics_worker:: flight_touch:: lunar_impact_live_save \
    hypervelocity_worker_publishes saturn_strike_chooser lunar_impact_picker \
    flight_computer_keeps data_switch_hides practice_restarts_the_selected_scenario \
    t09_live_flight_reloads warp_keys_follow_atmosphere --skip review_slow_ --test-threads=1
with_private_home "$run/fixture-tests" --ignored --exact mission::paused_step::tests::lan_cannot_send_a_solo_step \
    --test-threads=1
lib="$lunar/build/release/build/astral-explorers/83163102a1ad31b7/out/astral_explorers-83163102a1ad31b7"
with_private_home "$lib" million_ --include-ignored --test-threads=1
with_private_home "$python" -B "$review/parity.py" benchmarks/encounters/lunar/verify.py "$strike" "$reference" \
    "$lib" "$run/fixture-tests" "$run/counters" "$run/counters" "$run/parity" > "$run/logs/parity.csv"
with_private_home "$python" -B "$review/release.py" "$app" "$run" "$lunar/../31-lunar-app" "$repo/content"
with_private_home bash "$review/replay.sh" "$run" "$lunar" "$strike/../23-strike-package"
REVIEW_CAPTURES="$run/visual" with_private_home "$run/fixture-tests" review_slow_native_frames --test-threads=1
for frame in "$run/visual/"*.kfr; do
    with_private_home "$app" --replay-frame "$frame" "${frame%.kfr}.png"
done
with_private_home "$python" -B "$review/verify.py" "$run" "$lunar/../31-lunar-app"
```

[SHA-256 manifest](outputs.sha256) covers 621 retained artifacts, including
both fixture builds, the counters, exact release, controls and raw
captures. Check it from `target/impact-review` using
`shasum -a 256 -c "$PWD/../../benchmarks/encounters/slow/integration/outputs.sha256"`.
The ordinary release SHA-256 is
`7397f0de4dba2a36f90b074038b315bf9187ba59d000e36306a22ca9c67bc674`.
Test-only outputs use separate paths. The Cargo directory also contains
intermediate cache objects alongside the retained ordinary executable.
The private fixture source and recordings are evidence. Identical loaded
KFR duplicates within the new run were compared before copy-on-write
cloning. Their paths, hashes and independent inodes were verified.
