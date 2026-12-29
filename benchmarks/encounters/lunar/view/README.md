# Inspect a fresh crater while paused

Pause solo flight and press **8** or tap **Hide flashes**. The same view now shows the crater geometry from the published impact state. Press **8** again or tap **Show flashes** to recover the ordinary view, including any remaining delay before the crater appears. The normal delay is 90 ms from contact. The earlier strike report documents the original inspection gap. [Strike-era results](../../strike/view/README.md)

| Flashes shown, 10.5000 s | Flashes hidden, 10.5000 s |
| --- | --- |
| [![Two active impact flashes](watch-shown.png)](watch-shown.png) | [![Two freshly excavated craters](watch-hidden.png)](watch-hidden.png) |

## Meteor Watch check

The desktop test advances Meteor Watch with stock physics through two excavating impacts. Their 90 ms flash-rise windows overlap. It parks a real writer at each listed epoch, clicks **Hide flashes** on the same frame, then uses the keyboard to restore the original view. The two craters already exist in the published terrain in all five cases. The rendered terrain snapshot and its tessellated mesh are both checked. Matching cut counts alone would miss an incorrect surface.

| Mission time (s) | Flashes shown | Flashes hidden |
| ---: | ---: | ---: |
| 10.500000000 | 0 craters | 2 craters |
| 10.577115872 | 0 craters | 2 craters |
| 10.577215872, first reveal | 1 crater | 2 craters |
| 10.584520684 | 1 crater | 2 craters |
| 10.584620684, second reveal | 2 craters | 2 craters |

At the two impact sites, the body-fixed surface heights drop from 29.513 to 23.355 m and from 34.724 to 28.570 m. Showing the flashes restores both the appropriate surface heights and the terrain vertex data at each epoch. The complete before and restored KFR packets compare equal. A second test reuses a terrain cache through camera motion, a single step, switching to the map and back, menu suspension, a checkpoint reload and resume.

When hiding or restoring flashes changes the displayed terrain, the renderer completes the terrain mesh on that frame. This can require a synchronous rebuild of affected grids. Steady inspection and ordinary flight use the existing streaming behavior. KSS checkpoints match the uninspected reference. The flash switch remains local to the paused pilot view and the native backend derives the same lighting from the restored effect packets.

## Regression results

28 desktop checks and five library checks passed. The desktop run covered both Saturn V speeds and the 8 km/s Rendezvous at ticks 479, 480 and 482. The library run covered the guided Moon landing and relaunch, fast ground cases, a lunar impact speed comparison and an edited-wall checkpoint. Nine focused desktop checks were repeated after the pointer capture guard was finalized. The separate LAN loopback test passed. Eight invalid CLI combinations were rejected, including map, menu and uncapped profiling.

Metal replay PNGs and KFR packets matched byte for byte before hiding and after showing again at all three exported Meteor Watch epochs. The native capture pair above shows both craters at 10.5 s. Both Saturn practice speeds also rendered with flashes shown and hidden at tick 1. Vulkan, touch hardware, the separate lunar practice and the cost of a synchronous rebuild on a large set of craters await further checks.

## Reproduce

Run from the checkout root. The recorded frames use the desktop test font and native Metal for replay. The case labels identify epochs, not control tick counts.

```sh
export CARGO_TARGET_DIR="$PWD/target" RUSTC_WRAPPER= CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=0 CARGO_PROFILE_DEV_DEBUG=0
mkdir -p target/lunar/{frames,final-frames,metal}
ASTRAL_FLASH_TEST_FRAMES="$PWD/target/lunar/frames" cargo test --frozen --bin astral-explorers meteor_crater_inspection -- --test-threads=1 --nocapture
cargo test --frozen --bin astral-explorers -- saturn_strike paused_step local_lights:: t09_save_follows --test-threads=1
ASTRAL_FLASH_TEST_FRAMES="$PWD/target/lunar/final-frames" cargo test --frozen --bin astral-explorers -- flashes:: held_step_camera_menu scaled_touch_and_mouse --test-threads=1 --nocapture
cargo test --frozen --bin astral-explorers lan_cannot_send_a_solo_step -- --ignored --test-threads=1
cargo test --frozen --lib -- guided_landing fast_ground crater_reveal_waits a_slow_lunar_contact --test-threads=1
cargo build --frozen --bin astral-explorers
for frame in 800 802 804; do
    for view in shown hidden restored; do
        target/debug/astral-explorers --replay-frame "target/lunar/final-frames/$frame-$view.kfr" "target/lunar/metal/$frame-$view.png"
    done
    cmp "target/lunar/final-frames/$frame-shown.kfr" "target/lunar/final-frames/$frame-restored.kfr"
    cmp "target/lunar/metal/$frame-shown.png" "target/lunar/metal/$frame-restored.png"
done
target/debug/astral-explorers --capture target/lunar/metal/watch-shown.png meteors 10.5 --paused
target/debug/astral-explorers --capture target/lunar/metal/watch-hidden.png meteors 10.5 --paused --hide-flashes
for speed in 500 250; do
    target/debug/astral-explorers --capture "target/lunar/metal/saturn-$speed-shown.png" saturn "$speed" --tick 1 --paused
    target/debug/astral-explorers --capture "target/lunar/metal/saturn-$speed-hidden.png" saturn "$speed" --tick 1 --paused --hide-flashes
done
```

`800` is the overlap at 10.5 s, `802` is the first reveal boundary and `804` is the second boundary. The raw KFRs, PNGs, command logs and CLI guard script are retained in `target/lunar`. [Capture hashes](SHA256SUMS)
