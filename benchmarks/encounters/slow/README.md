# Slow motion during paused inspection

`32-impact-slow` from `750d48284f627835dc38b1920085a995864a3465`, models 453 and 454. This is a functional check. The [Saturn V practices](../strike/scene/README.md), [8 km/s Moon impacts](../lunar/README.md) and [Rendezvous inspection](../strike/step/README.md) keep their original launches.

## Try it

Choose either Saturn V speed or Moon approach. Both open paused. For another active solo flight request 1× and press **P**. Press **9** or tap **Slow 0.1×** above **Resume**. The button lights and reads **Stop 0.1×**. Use **8** for a clear view, drag to orbit, scroll or pinch to zoom, and use **V** to change follow mode. Press **9** again to hold the scene or **7** to stop and take a single step. **P** resumes normal flight.

## Writer and input

The HUD counts display intervals only while enabled. Enabling starts at zero. After at least 1/6 second of eligible intervals the HUD asks the solo writer for one step and discards excess time. Input handling runs first, including toolbar buttons. A busy writer blocks further requests without blocking the renderer as it waits for publication. No elapsed intervals accumulate while the writer is pending. Slow frames, a late publication and shortened steps can reduce the nominal 0.1× speed.

The FIFO request carries a cancellation flag and a single completion result. Before advancing, the writer checks cancellation and the usual explicit pause, active clock, suspension, EVA and requested 1× rules. A governor limiting a higher rate to 1× does not qualify. An accepted request uses the same Pause, timed session tick and Pause sequence as **7**. It ends at the actual stop, publishes paused and requires the reader to see at least that specific completed step number before another request. Earlier manual commands and unrelated publications cannot satisfy this test.

Stopping withdraws queued work. A tick the writer has already accepted finishes normally. Even immediately switching slow motion back on cannot create another pending request until the old one has been resolved. The ordinary keyboard and pointer step paths stay independent, including consecutive manual requests. Manual step takes priority over a simultaneous keyboard toggle. Pointer input owns a press frame. A selected higher warp, menu or map transition, help, focus loss, suspension, exiting the pilot view, resume or the clock coming to rest ends slow motion. Each new or restored mission starts with the control off. This state lives on the desktop mission, outside checkpoints and input recordings.

## Reproduction

Run from the project root with the bundled content. The desktop test binary uses synthetic frame intervals, the game input and layout code and real solo workers. A test-only FIFO reader inspects the writer's transient contact starts and recording, and can hold the queue until the test releases it. No performance samples or graphics device are needed.

```sh
mkdir -p target/slow
export CARGO_TARGET_DIR="$PWD/target/slow-cache" RUSTC_WRAPPER= CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0
export CARGO_PROFILE_TEST_OPT_LEVEL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_OPT_LEVEL=0 CARGO_PROFILE_DEV_DEBUG=0
cargo test --frozen --offline --bin astral-explorers -- paused_step physics_worker:: flight_touch:: lunar_impact_live_save hypervelocity_worker_publishes --test-threads=1 --nocapture
```

The first selection passed 43 tests with one LAN check excluded. The runner's post-test zsh wrapper tried to assign the read-only variable `status` and exited with an error after the harness printed its passing summary. Run the Cargo command above directly. For the following selections use the same compiled test harness printed by Cargo on the `Running unittests src/main.rs` line as `TEST`. The first needs a temporary loopback listener.

```sh
"$TEST" --ignored lan_cannot_send_a_solo_step --test-threads=1
"$TEST" saturn_strike_chooser lunar_impact_picker flight_computer_keeps data_switch_hides practice_restarts_the_selected_scenario t09_live_flight_reloads warp_keys_follow_atmosphere --test-threads=1
"$TEST" paused_step::tests::slow:: --test-threads=1 --nocapture
```

The LAN exclusion passed with local socket access. The six other functional checks passed. The second selection also matched an ignored release timing test, which was left out. All eight new tests passed again directly on the same binary with identical results for the six flights.

## Results

The manual control uses the existing single-step command on a recorded session. The slow arm starts a live writer from the same session and drives the HUD with **9**, then two simulated 1/12 s display frames per request. Neither the activation frame nor the frame requesting a step advances the displayed flight. Each row compares every published step through the listed endpoint. Flight bytes, ordered events and the writer's transient collision starts matched. The input recordings matched byte for byte, and replaying each recording gave the same suspended snapshot as both arms. Loading that snapshot with slow motion off, turning it on and taking one further step matched a control with the same suspension edges.

| Stock case | Slow steps | End time (s) | Collision counter | Debris entries | KMR bytes | KSS bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Saturn V 500 m/s | 34 | 0.56701642038466238 | 1520 | 27 | 729 | 158814 |
| Saturn V 250 m/s | 46 | 0.77652014103076161 | 334 | 18 | 849 | 159120 |
| Moon vertical | 8 | 0.12119827280848297 | 1 | 1 | 181 | 8924 |
| Moon angled | 8 | 0.11891426285578019 | 0 | 1 | 181 | 7496 |
| Rendezvous 8 km/s | 3 | 8.03333333333331190 | 3 | 3 | 377 | 64910 |
| Guided Moon launch | 12 | 0.19999999999999998 | 0 | 0 | 519 | 108776 |

The collision counter tracks intercraft contacts. Ground impact is checked by the accepted time and flight state. Saturn starts after its normal 1/60 s setup. Step 21 at 500 m/s ended at 0.35034975371799548 s, and step 40 at 250 m/s ended at 0.67652014103076130 s. The Moon first steps ended at 0.004531606141816321 s and 0.0022475961891135353 s. Rendezvous ran normally for 479 ticks before slow steps 480–482. A separate pilot program cut its first step at 0.00034 s. The existing manual Saturn regression ran 181 requests at each speed against continuous flight.

The cadence check produced six requests for 60 synthetic 1/60 s frames with immediate publication. A long frame produced one request, and repeated overdue frames during a stall produced no extra requests. The gate stayed closed when two preceding manual steps had appeared but the automatic step had yet to publish. A blocked writer received a cancellation and a rapid restart, then two manual presses. Only the manual pair advanced. Simulated mouse and touch worked at 70%, 100% and 120% UI scale in full and half-size windows. Tests also cover held keys, flash and camera changes, resume, stale requests, stopped clocks, invalid warp, focus loss, help, map, menu, free camera, EVA, replay and LAN.

These checks used the desktop test harness only. They do not establish physical touch behavior, native text metrics, GPU appearance, delivered wall cadence or performance. The guided control covers launch. Full Moon landing, packaging and cross-platform verification remain separate. No changes to the simulation, orbit evaluator, collision policy, save layout, recording formats or version numbers.
