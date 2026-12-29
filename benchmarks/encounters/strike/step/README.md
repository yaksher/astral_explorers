# Inspect one paused flight tick

`32-strike-step` on `745014cfc0dc218d7e23eb528278aedfe56a8138`, with the existing models 451 and 452. These are functional checks. See the [8 km/s reference](../../high-speed/README.md) for penetration and timing measurements.

In a solo pilot view with an active craft, set **1×** and press **P**. The flight computer shows **Flight paused**, elapsed simulation seconds when they fit and **Step 1 tick** alongside **Resume**. Tap or click the button, or press **7** once. Rotate and zoom while paused, then step again. Press **P** or choose **Resume** for ordinary flight.

The control follows the requested warp. A higher selection limited to 1× still requires a return to 1×. Resume or cancel a pending maneuver trip. At the node, P releases the node hold and a subsequent P requests a flight pause. A stationary pad and a fully stopped wreck have no tick to take. A crashed pilot may still have a companion, airborne wreck, leak or debris in motion. The same clock gate applies during normal flight and inspection.

## Writer and publication

The pilot HUD sends one FIFO command to the solo writer on a fresh press. It ignores held keys, a focus loss and competing menu, view, warp or resume inputs. A click and a key press in one frame count as one action. The input interface reports a hit bit per key per display frame, so presses delivered together on one key can coalesce. Separate frames can queue several steps before a reader refreshes. The control is absent from map, replay, LAN, EVA, menu and debug camera views. Help blocks stepping.

The writer checks the current pause, suspension, warp and active clock again. An accepted action records the existing Pause edge to release the flight, runs the ordinary timed session tick and records Pause again. A rejected action adds no edges. The intermediate running state stays private. The writer publishes before dequeuing a further step, checkpoint or resume. As in live flight a slow reader may see only the latest complete publication. Resume starts a fresh wall epoch. No renderer integration, additional partial tick, recording opcode, model bump or orbital change is involved.

## Results

A stock Rendezvous hypervelocity approach runs naturally up to tick 479. The writer then steps once through the collision. A suspended snapshot is restored before two rapid keyboard steps. The direct writer, paused writer and decoded KMR replay agree byte for byte on suspended KSS at the checkpoints. Live checks compare published state and FIFO checkpoints, including the impact before reload and tick 482 after it. The test also compares the writers’ transient batches of collision starts on the first hit, including closing speed within 0.001 m/s of 8,000. The mailbox presents the cursor and latest event.

| Tick | Time (s) | Pilot | Collision count | Debris entries | Active mass (kg) | KSS bytes | KMR bytes |
| ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 479 | 7.983333333333 | Flying | 0 | 1 | 4452.606691 | 51278 | 347 |
| 480 | 8.000000000000 | Crashed | 1 | 3 | 950.000000 | 62949 | 357 |
| 482 | 8.033333333333 | Crashed | 3 | 3 | 950.000000 | 64910 | 377 |

Active mass is the pilot craft alone. The snapshot comparison includes the other hardware and saved collision state. KMR lengths describe these stepped recordings, including pause commands. An uninterrupted control tape has different edges.

The guided lunar launch matched at ticks 1 and 12 with autopilot still on, including the live checkpoint at 0.2 s. A pilot program waking after 0.00034 s ended its first step at precisely that boundary and displayed 0.0003 s. The flight computer shows four decimal places below 10,000 s and three thereafter, subject to available width. A separate hard landing continued to the natural wreck stop and then rejected further steps. A preloaded pause, two steps and resume on an overdue worker epoch published step counts 1, 2, 2 with pause states true, true, false. A live resume by mouse continued on the same trajectory as an unpaused reference.

## Reproduce

Run from the repository root, with the stock content. No user flight files are required.

```sh
export CARGO_TARGET_DIR="$PWD/target" RUSTC_WRAPPER= CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0
export CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=0 CARGO_PROFILE_DEV_DEBUG=0
cargo test --frozen --bin astral-explorers -- paused_step physics_worker:: hypervelocity_worker_publishes hypervelocity_menu t09_save_follows flight_touch:: --test-threads=1 --nocapture
cargo test --frozen --bin astral-explorers lan_cannot_send_a_solo_step -- --ignored --test-threads=1
cargo test --frozen --lib -- hypervelocity_ t09_formation_and_impact physics_warp_does_not_charge --test-threads=1
cargo test --frozen --lib flight::tests::guided_landing -- --exact --test-threads=1
cargo build --frozen --bin astral-explorers
```

The desktop selection passed 27 tests. Its one ignored LAN case passed separately on a temporary loopback socket. The five library checks passed, as did the full guided Moon landing, quarter-rotation hold and relaunch. A separate flight-menu check queued a step, suspension and Save before polling the writer, loaded the result, closed the menu and repeated the sequence. Both saved generations matched the suspended control snapshot and reopened paused without any extra steps.

`cargo clippy --frozen --bin astral-explorers --tests --message-format=short` completed with existing warnings outside the changed lines. The debug build and targeted Rust formatting checks passed.

Pointer and touch tests feed the game input path at 70%, 100% and 120% UI scale including a half-size window. Keyboard tests inject native-style press edges and held states. Physical device testing and the new Saturn practice origins belong to combined validation.

## Metal captures

The offscreen command finishes the normal fixed-tick approach and starts a parked writer for a single pilot view. The new `--paused` flag is optional. Map, saved-flight and recording views reject it. It also rejects duplicate flags, menus, settings, debug camera and an uncapped live profile. The four linked captures are 1440 × 900. At 120% the UI uses the narrow layout.

```sh
mkdir -p target/step/captures
set -e
ASTRAL_EXPLORERS_UI_SCALE=70 target/debug/astral-explorers --capture target/step/captures/paused-479.png rendezvous --hypervelocity 7.983333333333333 --paused
ASTRAL_EXPLORERS_UI_SCALE=120 target/debug/astral-explorers --capture target/step/captures/paused-480.png rendezvous --hypervelocity 8 --paused
ASTRAL_EXPLORERS_UI_SCALE=100 target/debug/astral-explorers --capture target/step/captures/paused-482.png rendezvous --hypervelocity 8.033333333333333 --paused
ASTRAL_EXPLORERS_UI_SCALE=120 target/debug/astral-explorers --capture target/step/captures/default-480.png rendezvous --hypervelocity 8
```

| Frame | UI scale | Observation |
| --- | ---: | --- |
| [Before contact](paused-479.png) | 70% | Both ships visible, 133.3 m range, flight computer at 7.9833 s |
| [Contact](paused-480.png) | 120% | Paused, 8.0000 s, 18 parts lost, Resume and Step both visible |
| [Two ticks later](paused-482.png) | 100% | Paused, 8.0333 s, debris still active |
| [Default contact capture](default-480.png) | 120% | Running at 1×, Vehicle lost, no step action |

The ordinary impact flash fills the scene on the contact frame, with or without pause, and remains bright two ticks later. Repeating the tick 482 capture with `--camera free 0.05` showed the edge of the flash and the horizon from 162 m away, still paused at 8.0333 s. It is possible to inspect the scene by zooming out while paused.

In separate CLI checks the map, menu, graphics, debug, duplicate flag and uncapped live profile combinations each returned an error before producing a file. The saved-flight and recording combinations are excluded by the same parser guard as map.

The existing whole-second MET display truncates the value immediately below 8 s to 7 at contact. The flight computer rounds the same value to 8.0000 s. Neither readout drives the simulation.
