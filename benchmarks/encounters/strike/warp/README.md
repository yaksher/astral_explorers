# Million-fold time warp

`12-strike-warp` source `9085b6d73b1c67199512db7507e775a13d7639a8`
on `745014cfc0dc218d7e23eb528278aedfe56a8138`. Only the
time ladder, altitude catalogue, automatic rate request and clock labels
change at runtime. The ninth rate uses the existing byte index 8. All
previous index values keep their meaning. A comparison against the base
confirmed all 26 catalogue rows retain their seven lower altitude floors. Playback of a Warp to Node
command can take fewer ticks, so the combined model change and tape
refresh belong to the integration owner. These checks use 451/452.

## Flight and time reached

A full unobstructed game tick at 1,000,000× advances 16,666⅔ simulated
seconds. The endpoint ratio in this check is measured in **game ticks**.
This is a correctness run without a host CPU or wall-clock benchmark.

| Test | Observed result |
| --- | --- |
| Solar transfer between Earth and Mars orbital radii | 258.865826745 days in 1,342 ticks at 1M× or 13,420 at 100k×, including the fractional final tick. Both and the restored 1M× run reached the exact same position, velocity and original coast as a single direct advance. |
| Independent ellipse solution | Maximum sampled position and velocity differences at 1M× were 0.090674 m and 1.081 × 10⁻⁸ m/s. At the destination the position difference was 0.000110 m or less. |
| Lunar sphere entry after a predicted 3,150 m/s prograde impulse | Earth to Moon exactly once. An independent radius bisection and the accepted coast epoch agreed at 217,945.250196883 s. The maximum and restored trials took 134 ticks through one second after entry. The lower selection took 250. |
| Automatic target | A 20,000.123 s node stopped at that exact time both live and after a save. The existing 50× low Earth orbit case also cancels and reaches a fractional target without consuming queued ticks after arrival. |
| Earlier contact | For a Moon-centred counter-orbit with both nominal endpoints over 1,000 km apart, the same node request yielded to pair [0, 1] at 7,999.999223333 s and 1,609.441611 m/s. The pilot was lost. Comparing a manual 1M× advance with ten 100k× slices stopped at the same collision. |
| Collision away from the pilot | Pair [1, 2] interrupted a 500 s node target at 31.999913863 s at the 1,200 km threshold and 34.429666310 s on the higher orbit. All three clocks matched the single contact in both cases. |
| Atmospheric dip between clear endpoints | Descent crossed the Earth 1M× floor at 7,652.926314517 s, agreeing with the eccentric anomaly solution. Live and restored clocks stopped manual time warp on entry at 8,331.940611669 s before periapsis. |
| Unresolved encounter | The bounded search stopped at 2,903.952464871 s. After restoration the next ordinary tick reached 2,903.969131537 s without refitting the coast. |
| Vesta approach | From 200,100 m the clock fell through 100k×, 10k×, 1k× and 100× and reached 1× for terrain proximity at 173.333759701 s while still flying. |

The first remote-pair probe required a hit in one tick at exactly
1,200 km. A band boundary shortened that first tick. The final test keeps
the exact-floor case, which reached contact on tick two, and checks a
second pair 5% farther from the centre, which must hit on tick one.
The Kepler contact reference for each agrees to 50 ns. The explicit
inbound floor test separately verifies slowing and recovery with index 8
still selected. Neither test changes the scheduler.

The solar ellipse is deliberately phased to miss both planets. The lunar
entry test starts from the forecast post-burn state. A separate unmodified
guided Saturn V test covers powered launch, staging, approach and landing.
The lower rate run also uses the common exact node stop for the final
fraction. No published replay, profile or fixture was replaced here.

## Reproduction

Run from the project root using the locked dependencies.

```sh
export CARGO_TARGET_DIR="$PWD/target/warp-build" CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0
export CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_TEST_OPT_LEVEL=1
mkdir -p target/warp-check
cargo test --offline --locked --config 'profile.test.package.astral-explorers.opt-level=0' --lib million_ -- --include-ignored --nocapture --test-threads=1
cargo test --offline --locked --lib -- --test-threads=1 \
  t01_ t02_ warp guided_landing catalog_has t10_a_held_forecast t10_a_node_stop \
  t10_display_steps_stop t10_only_a_clock_brake t10_an_anticipated_collision \
  t10_a_delayed_brake t10_only_the_displayed_vote t10_impaired_link_cannot_reuse \
  t10_guest_touchdown t09_formation_and_impact all_commands_have_bounded \
  t09_restore_before_a_command t06_slide_wakes t06_program_ t07_program_can_wait \
  t10_checkpoint_rejects
cargo test --offline --locked --lib t10_only_a_clock_brake -- --ignored --test-threads=1
cargo test --offline --locked --config 'profile.test.package.astral-explorers.opt-level=0' \
  --bin astral-explorers -- --test-threads=1 warp t01_ t02_ physics_worker station_time t09_save_follows
```

[Test output](results.txt) lists the exact cases. All 11 focused cases,
127 ordinary library checks and 21 desktop checks passed. The library
filter skipped eight opt-in workloads and one loopback check. The
loopback check passed separately with a local socket. Counts overlap.
The optimized guard binary preceded the final test-only remote pair
adjustment. The complete focused suite ran with that adjustment at
package optimization level 0. The six Vulkan frames preceded only the
test-only remote case correction and the Cocoa exclusion on the ignored
capture helper. The runtime sources matched in every run.

## Desktop clocks

The actual keyboard controls reach 1M× and step down to 100k×. The cockpit,
map, solo station and LAN station tests click all nine rates at 70%, 100%
and 120% scale. The station also refuses clicks and key steps past its
limit. The tests cover a queued selection followed by a suspended writer
checkpoint and cancellation, a cold station restart, replay of a rotating
pad, the two-player vote, host journal and guest digest agreement.

For the native offscreen captures on this Mac, the Rust test harness uses
SDL and MoltenVK. The Cocoa host requires the process main thread. Run
each case in its own process so the real font atlas supplies label widths.
The test checks the full rendered clock text **04:37:46** and **1Mx** after
one accepted tick. Every PNG is a 1920 × 1200 application frame.

```sh
export SDL_VIDEODRIVER=offscreen
export VK_DRIVER_FILES=/usr/local/share/vulkan/icd.d/MoltenVK_icd.json
for scene in pilot map station; do
  for scale in 70 120; do
    ASTRAL_WARP_CAPTURE=$scene ASTRAL_WARP_SCALE=$scale \
      cargo test --offline --locked --config 'profile.test.package.astral-explorers.opt-level=0' \
      --features vulkan --bin astral-explorers capture_million_warp -- --ignored --test-threads=1
  done
done
```

The strips below are lossless crops in cockpit, map and station order.
All nine hit regions and the selected rate fit. The smaller labels at 70%
are dense, with an exact rate provided on hover. No physical display,
touchscreen or live internet session was tested. The [full frame
hashes](frames.sha256) identify the retained PNGs from this run. Rendering
can vary across drivers and devices.

![70% cockpit, map and station clocks](clocks-70.png)

![120% cockpit, map and station clocks](clocks-120.png)

Regenerate the strips with ImageMagick.

```sh
cd target/warp-check
magick \( pilot-70.png -crop 224x70+0+0 +repage \) \
       \( map-70.png -crop 224x70+0+0 +repage \) \
       \( station-70.png -crop 725x70+265+0 +repage \) +append clocks-70.png
magick \( pilot-120.png -crop 380x127+0+0 +repage \) \
       \( map-120.png -crop 380x127+0+0 +repage \) \
       \( station-120.png -crop 1150x127+470+0 +repage \) +append clocks-120.png
```
