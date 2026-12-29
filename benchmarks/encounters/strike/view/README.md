# Inspect the impact through a flash

`30-strike-view` follows [single-step inspection](../step/README.md) on `e75694d14f77a27639cd90d47159a1d2e75d5a5b`, models 451 and 452. Pause solo flight with **P**. Press **8** or tap **Hide flashes** above **Step 1 tick**. Rotate, zoom or step with **7**. Press **8** again to show the burst at its current age. Resuming also restores ordinary rendering.

| First impact, 8.0000 s | Same paused frame after hiding the flash |
| --- | --- |
| [![Visible flash](480-shown.png)](480-shown.png) | [![Both damaged ships over Earth](480-hidden.png)](480-hidden.png) |

The whiteout obscured both craft in the [original capture](../step/paused-480.png). At the same approach speed and camera distance, the right image reveals both hulls. [Two ticks later](482-hidden.png) sparks remain visible around the wreckage. All three images are unedited offscreen Metal captures.

## What changes

The paused pilot view filters the completed effect list before the host draws particles and collects local lights. It uses the same definition of a flash as local lighting, covering nondirectional explosions and ground ejecta. Cannon pulses, sparks, fragments, fire, vents, glow, entry effects and exhaust keep their original order and budget. Smoke or dust bundled inside an explosion or ejecta packet disappears with that packet. The toggle leaves the event history, audio path, damage, steering, terrain and actual debris unchanged. It sends no command to the flight writer and adds no persisted setting.

Only the paused solo inspection clock takes whole seconds from the precision shown on the flight computer. Tick 480 is just below 8 s. Both displays now show 8 s there. Tests cover either side of a rounding boundary, minute rollover, and the change to millisecond precision at 10,000 s. Running flight keeps its old clock.

For ground impacts, [Flight::display_terrain](../../../../src/meteors.rs) can still show the previous surface during the first 0.09 s of the flash. Hiding the burst does not reveal the new crater early. Physics sees excavation at contact.

## Checks

The live worker starts paused at 479, advances one tick to the first impact, then two ticks to 482. At each boundary the input test records a frame, presses **8**, records the hidden frame and presses **8** again to restore it, without advancing. The headers, hull geometry, member poses, draw records and terrain match with the flash hidden. The full restored KFR and its offscreen Metal PNG each matched the original byte for byte. Suspended KSS at each boundary also matched direct motion and decoded KMR replay. Recording and snapshot formats are unchanged.

| Tick | UI capture scale | Effects shown → hidden | Draw records | Restored KFR and PNG |
| ---: | ---: | ---: | ---: | --- |
| 479 | 70% | 0 → 0 | 12 | Identical |
| 480 | 120% | 5 → 4 | 3 | Identical |
| 482 | 100% | 29 → 24 | 3 | Identical |

The test-frame triplets use the test font metrics at fixed 1440 × 900. The UI captures above use native fonts and the indicated scale. The two routes are compared separately. The unpaused tick 480 image matched both the locally built parent and its checked-in capture. [SHA-256 results](SHA256SUMS) identify the retained files in `target/view/final` including `captures/base-live.png` from the parent.

49 focused checks passed. The one ignored loopback check passed separately. Tests include age and audio mix on resume, preserving unrelated lights, keyboard edges, focus loss, menu, map, help, replay, LAN and touch plus mouse at all three scales and two window sizes (1340 × 850 and 670 × 425). The CLI rejected a missing or late `--paused`, duplicate hiding, map, menus, settings, debug and uncapped live profiling. Targeted Rust formatting and diff checks passed. Clippy completed with existing warnings outside these changes. Physical touch devices, native Vulkan and the two Saturn practice origins were not exercised on this branch.

## Reproduce

Use a fresh output directory in the checkout. The input test emits its nine KFRs when the environment variable below is set. The second loop renders those frames through the normal replay path. Pixel equality is a same-host comparison.

```sh
export CARGO_TARGET_DIR="$PWD/target" RUSTC_WRAPPER= CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0
export CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=0 CARGO_PROFILE_DEV_DEBUG=0
mkdir -p target/view/final/{captures,frames,rendered}
ASTRAL_FLASH_TEST_FRAMES="$PWD/target/view/final/frames" cargo test --frozen --bin astral-explorers -- paused_step paused_flash_clock local_lights:: effects::tests:: flight_touch:: t08_replay_reuses hypervelocity_worker_publishes --test-threads=1 --nocapture
cargo test --frozen --bin astral-explorers lan_cannot_send_a_solo_step -- --ignored --test-threads=1
cargo build --frozen --bin astral-explorers
cargo clippy --frozen --bin astral-explorers --tests --message-format=short
set -e
app=target/debug/astral-explorers
dir=target/view/final
for tick in 479 480 482; do
    case $tick in
        479) seconds=7.983333333333333; scale=70 ;;
        480) seconds=8; scale=120 ;;
        482) seconds=8.033333333333333; scale=100 ;;
    esac
    ASTRAL_EXPLORERS_UI_SCALE=$scale $app --capture "$dir/captures/$tick-shown.png" rendezvous --hypervelocity $seconds --paused
    ASTRAL_EXPLORERS_UI_SCALE=$scale $app --capture "$dir/captures/$tick-hidden.png" rendezvous --hypervelocity $seconds --paused --hide-flashes
    for mode in shown hidden restored; do
        $app --replay-frame "$dir/frames/$tick-$mode.kfr" "$dir/rendered/$tick-$mode.png"
    done
    cmp "$dir/frames/$tick-shown.kfr" "$dir/frames/$tick-restored.kfr"
    cmp "$dir/rendered/$tick-shown.png" "$dir/rendered/$tick-restored.png"
    echo "same frame and image restored $tick"
done
ASTRAL_EXPLORERS_UI_SCALE=120 $app --capture "$dir/captures/astral-explorers-live.png" rendezvous --hypervelocity 8
cmp "$dir/captures/astral-explorers-live.png" benchmarks/encounters/strike/step/default-480.png
```
