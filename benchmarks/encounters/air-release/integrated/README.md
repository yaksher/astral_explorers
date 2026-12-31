# Airbreather release checks

The runtime is `ef21a49a` on Apple silicon with stock model 463,
imported model 464 and catalogue CRC-32 `1788ed30`. [Hinge sampling](../../../spaceplane/ramp-hinge/README.md)
changed after the [first check](../README.md). `f41815c3` preserves the
investigation and `b89e1114` updates the external Dove recording from
that runtime. Neither commit changed game code, native code, assets,
aircraft or test sources.

**All enabled tests passed. The original optional ladder still flags
ten cases.** The [retimed commands](../../../spaceplane/load-ladder/spool/revised.txt)
passed on the same aircraft. The [later wheel retractions](../../../spaceplane/load-ladder/spool/clearance.txt)
passed too. Pilot instructions use speed, pitch and clearance cues.

## What changed on the same inputs

Run `python3 -B benchmarks/encounters/air-release/integrated/verify.py`
to check row counts, case identities and shared endpoints.
[Full flights](ladder.csv), [forks](axes.csv), [prefixes](shared.txt)
and [last shared ticks](shared.csv) follow the [original procedure](../README.md#original-flights)
with the same [aircraft files](../inputs.sha256). Use the gear
executable in its gear checkout and the release executable in its
release checkout. The common tick is the minimum of the two observed
lengths. The main trajectory excludes the separate sweep markers.

| Group | Number | Changed rows since `281eab45` | Changed KMR files |
| --- | ---: | ---: | ---: |
| Original commands | 51 | 12 | 1 |
| Forks of original turns | 40 | 22 | 0 |
| Separate approaches | 10 | 0 | 0 |
| Original Spear cycle, clean climb and Wren impact | 3 | 1 | 1 |
| Revised commands | 10 | 2 | 0 |
| Later retractions | 6 | 0 | 0 |
| Revised and later retraction forks | 32 | 0 | 0 |
| Nearby heavy hops | 4 | 4 | 0 |
| Fixed rotations, brackets and comparison controls | 24 | 4 | 0 |

KMRs store commands and duration. For each flight the ladder separately
compares the replayed events and suspended snapshot. All matched within
their own build. Between builds a matching tape can still yield a
different state. All four weighted skin KMRs matched. Of their four
KSS checkpoints, the mixed Wren changed. Its largest load ratio moved
from 0.0045843 to 0.0045850. Each skin test resumed both copies through
six more ticks and matched the replay snapshot.

The four original mild hops again failed to register a qualifying
return. The stock turn lost part 6 at 1,122. Heavy-turn crashed at 759
instead of 755. All eight heavy-turn forks inherited joint damage from
tick 679. At full negative pitch the sign was still wrong. Fast-neutral,
fine, roll and pull again crashed at 1,109 before the intended control
change. All 40 original forks differed from gear. The 37 pairs evaluated
at the last common tick include all three groups in the original flight
table. The three runs below kept the same commands and deadlines.
Both builds stopped at a crash or part separation.

| Separate paired runs | Last common tick | `281eab45` | `ef21a49a` at that tick | Event on `ef21a49a` |
| --- | ---: | --- | --- | --- |
| Heavy turn, 65% fuel | 755 | Crashed | Flying, 100% impact damage | Crash at 759 |
| Wren W and X at 1,140 | 1,300 | Crashed | Flying, 0.064 m clearance | Crash at 1,301 |
| Ballasted Spear, old 187/252/336, gear left up | 1,278 | Crashed | Flying, 100% impact damage | Crash at 1,305 |

Use [these inputs](pair-inputs.txt) and compare [both results](before-after.csv).
The 5,250.48 kg ballasted craft comes from `ASTRAL_TEST_SKIN_EXPORT`
in [skin_loads](../../../../tests/skin_loads.rs). Copy `spear.craft` as
`examples/weighted.craft` in a separate directory beside the stock
Spear and Wren. Set the absolute catalogue path and run both ladder
executables from that directory. Its printed results matched through
544. At 545 peak yield changed from 0.659262 to 0.671332 at 100% impact
damage. The 6,746.98 kg 65% fuel runs below have no added ballast.
On Wren the nose hit at 23.9162 m/s, the 11-part cabin separated and
the active hull lost its pilot and control. Mass balanced to 10⁻⁵ kg
and replay matched.

## Retimed controls

[Exercise results](exercises.csv) and [axis checks](sweeps.csv)
use one `LADDER_CASES` file per group. Use a fresh `LADDER_OUT`
directory for each run. Inputs are in
[spool](../../../spaceplane/load-ladder/spool/README.md) and the
[rotation list](../../../spaceplane/spear-rotation/cases.txt).
Nine of ten revised flights finished intact. The fast full-pitch case
requires an airborne fracture. After delaying retraction to 399 on
stock and 513 on the 65% version, the turns finished 259.790 and
350.516 m clear. The fast pull lost both wings at 1,219. Both sets
of 16 signed axis forks reproduced the earlier measurements.

For the fixed gear test, press S at tick 250, release at 315 and
retract at 399. Ground clearance was 32.958 m. The full stroke ends at
543. Return at 567 leaves the wheels extending at 660 and down at
711. The separate clean branch cleared 585.535 m on tick 1,350 at
395.805 m/s horizontally. The weighted test reached 120.737 m at tick
600. The neutral branch stayed intact through 720. The mixed branch
lost only part 7 at 645. All six fixed cold rows match the
[pilot study](../../../../tracker/31.md#spear-rotation-after-turbine-startup).
The pilot's [speed-triggered exercise](../../../air/README.md#powered-supersonic-flight)
releases at 11° and waits for more than 30 m before raising the gear.

At 65% fuel a 64-tick delay gave wheel contact at X = 194.005 m,
1.0656 m/s closure and a stop at tick 1,613, one tick later than
before. Delay 65 also passed. Delay 63 peaked at 0.098 m, below the
0.10 m threshold for measuring a return. Delay 66 left two positive
crew-strain endpoints, above the limit of one. All four were undamaged
and stopped well beyond the pavement. The two expected failures are
preserved. These tightly spaced commands are diagnostic inputs.

### Count, peak and damage on the heavy hop

[The observer](strain.csv) sampled inside each tick. The ladder counts
ticks ending with positive crew strain. A short pulse can disappear
before the endpoint. Dose sums the increments in strain, while
`strain_area_s` integrates strain over time. The table separates the
unchanged command stream from the later attempts to return to the strip.

| Heavy mild run | Positive endpoints | Internal peak | Cumulative dose | Internal peak g |
| --- | ---: | ---: | ---: | ---: |
| [Gear](../../gear/strain.csv) | 2 | 0.000161026 | 0.000265125 | 7.6912 |
| [First cold build](../strain.csv) | 0 | 5.38237e-9 | 5.38237e-9 | 5.5227 |
| Current, original controls | 0 | 0 | 0 | 5.4859 |
| Current, delay 64 | 1 | 0.000226324 | 0.000334681 | 7.7279 |
| Current, delay 66 | 2 | 0.000403029 | 0.000514182 | 7.8147 |

All five had zero structural and impact damage. The current original
flight never produced a qualifying hop. The revised delay of 64
ticks passed the endpoint guard despite a higher internal peak and
dose than gear. The neighboring delay of 66 registered strain on
ticks 432 and 433. Neither produced blackout. All ten observed rows
and KMRs agreed with their uninstrumented controls. Eight wheel checks (including mirrored bearings)
and both [strength sweeps](../../air-strength/README.md) also passed. The observer is absent from the release.

## Power, flight controls and indicators

Run the two example harnesses `supersonic` and `wren_trainer` with
`--include-ignored --test-threads=1 --nocapture`. Seven and nine checks
passed respectively. The speed-triggered Spear exercise reached 95 m/s
at 250 and released pitch at 313. Both copies started the gear comparison
at neutral. At 90 s it reached Mach 2.066 stowed and 1.417 extended.
The six [departure tests](../../../spaceplane/acceptance.rs) passed.

* [Caravan](../../../spaceplane/caravan.md) cleared 23.716 m at
  19 s on neutral stick and 23.710 m after 180 idle ticks. The original
  wing reached 24.34 m with instant power and 19.092 m with the cold
  engine. Moving the wing forward 2 cm restored the 22 m requirement.
* [Dove](../../../spaceplane/dove.md#combined-flight) passed both
  neutral and piloted takeoff. The assisted short hop put the wheels
  back on the same strip at X = 228.54 m. The stop was at X = 780.13 m,
  540 m beyond the end. The development hop peaked at 531 and stopped
  at 1,535. The first combined one peaked at 533 and stopped at 1,533.
  The final tape peaked at 533 and stopped at 1,539. Its 4 cm height
  cue preceded wheel contact by 12 ms. The 17% fill check touched
  down only 14 cm before the end.
* [Wren](../../../spaceplane/README.md#wren-short-hop) crossed the
  displayed 37.0 m/s cue at 817. All eight cutoff runs returned to the
  strip, then rolled past its end. Wren Stop crossed 32.0 m/s at 649.
  All ten stops kept the entire aircraft on pavement with at least
  20.41 m longitudinal and 4.13 m lateral margin. Both series include
  immediate starts and 180 idle ticks. Using local air density
  1.22480149 kg/m³, Wren delivered 11.192 kW at 0.000879369 kg/s after
  one tick and 128.487 kW after half a second. At 60 s the density was
  1.19642788 kg/m³, power 136.735 kW and fuel flow 0.010743435 kg/s.
  Remaining fuel was 55.521 kg from 56.173 kg.

Run [fast_aircraft](../../../../examples/fast_aircraft.rs) twice with a
new output directory each time. The [pilot guide](../../../../examples/fast-aircraft.md)
still matches. The cold starts, opposed pitch inputs, checkpoint resumes
and both tapes repeated. With the wrong inlet or early release there was
zero airbreather thrust and consumption. A separate two-second handover
gained 188.7 and 20.0 m/s respectively over the next three seconds.

| Measurement | Shrike | Peregrine |
| --- | ---: | ---: |
| Rocket burnout tick, altitude | 1,388 at 11,675 m | 1,980 at 20,709 m |
| Air throttle | 24.03 s, Mach 3.461 | 33.90 s, Mach 4.873 |
| Minimum excess thrust, seconds 1–4 | 76.02 kN | 2.90 kN |
| Powered climb | 16.90 s | 11.93 s |
| Pressure flameout tick, altitude | 2,456 at 34,608 m | 2,750 at 39,601 m |
| Liquid fuel remaining | 122.90 kg | 104.98 kg |

The signed build showed STAGED then IDLE on Shrike at 1,410 and
1,440. FIRING at 1,445 and 1,500 gave 43.58 and 154.78 kN.
Peregrine showed AIR LIMITED at 2,070 with 82% response and 43.63 kN.
At 2,730 it still showed FIRING at just 0.25 kN. At both flameout
ticks the displayed response was still 100% while thrust and fuel
effects were zero. At 2,760 Peregrine had 4% response left.
The eight comparison PNGs including Shrike at 220 all matched
the earlier hardware captures. Those earlier KFRs differed. Against
`281eab45`, all eight packets also matched.

The two-second Dove view differed from the earlier hardware study.
With the loaded-wheel correction and revised wing it showed 11.8591 m/s
and 50,795.23 N versus 11.8798 m/s and 50,793.85 N. The family 8 plume
kept its normalized strength of 0.74477. Comparing the two *combined*
builds with the same aircraft, differing image pixels fit in a 44 × 46
region of the pilot portrait. All pixels outside the portrait matched.

## Engine and replay checks

The 49 focused library checks covered `response_tests`, `air_checks`,
`spool_`, `release_air`, `drain_air`, `mixed_intake` and axle support.
They included Mach and power cutoff, tilted Shared control at zero,
small and full supplies, ground onset, cold and hot splits, relight,
recentring leaks and restored states. The supported final liquid and
thermal cuts agreed with explicit splits. On one Comet the fixed JT8D
and Reaction Ghost shared the finite flow. The full demand result
was 14,522.81 and 4,528.18 N. Closed supply stayed closed through a
cut that made the released inlet usable. The open control fired.
[Partial disk power](../../../../tracker/22.md#reaction-valve-calibration)
met the force, shaft and fuel checks both at rest and at 75 m/s.
The hot 10% supply test stayed within its allowance. Conservative
full-power pricing can still leave budget unused.

The desktop checks included `part_readings::`, `air_hardware`,
`aviation_audio_`, `wren_`, `turboprop_`, ignition, governor poses
and `turbine_exhaust_follows_runway_throttle`. The two 12-tick starts
delivered 17.40 and 49.67 kN on Dart and 20.87 and 59.71 kN on Arrow
at 35% and full throttle. Starvation cleared each exhaust.

The piloted Dart separated while firing at 23,107.7 N. Live and
restored copies produced family 10 exhaust and 0.14276 gain. Ten ticks
after the cut both gave zero thrust, exhaust and gain despite residual
drive above 0.745. At blackout the pilot command was blocked. A
physical cut still worked and ran dry after five ticks. The independent
engine reading was 0.770877835 drive with no delivered thrust.

[The first hinge sample](../../../spaceplane/ramp-hinge/README.md)
now handles the 1/120 s and 1/480 s ground limits on either side
of the steady-drive threshold. It adds a sweep limit call per eligible
steady or cutoff trial. The isolated study counted two per steady
runway tick with no additional height query there, and one additional
height query at 1 km. Contact, panel or heat events can still shorten
an interval later. The release checks did not measure elapsed-time
performance.

## Build and independent checks

Use the runtime inputs and [final recordings](../../../mission/README.md#cold-engine-starts)
at `b89e1114`. The
[save format](../../../mission/FLIGHT.md#kss-v54) carries the normalized
drive in live and released sites. KSS 54 and LAN ALC 12 reject the old
layout. Stock and imported checks independently rejected models 461 and
462. The ALC test explicitly writes version 11 and recomputes the
checksum. Both cold and powered resumes passed. KMR 18, KFS 44 and
KMW 28 retain their layouts. Start a fresh world.

Use [the shared build directory](../../../../AGENTS.md#share-cargo-build-artifacts)
and hold its `astral-flight-round.lock` through pinning. The full build
used `cargo test --frozen --no-run` with the examples listed in
`dist/23-air-final/full`. Run the pinned tests from this checkout
using an empty profile. The library passed 1,411 and the desktop passed
928 enabled tests. The enabled integration and example runs passed too.
The 61 additional loopback checks, four headless server cases, ten
checkpoint checks and two installed catalogue tests passed. The
original failed controls, the initial export directory errors and the
Dove recording mismatch are retained. The export retry supplied an
existing skin directory and a fresh fast-flight directory.

One- and four-worker runs matched the [14 pair and eight ground
references](../../slow/integration/parity.csv), including the 8 km/s
and slow cases. The crater, adjacent terrain, landing and lunar slow
step checks passed. Both worker counts matched the gear work and
clock markers at every one of 181 ticks for each parked Saturn V
encounter, 500 and 250 m/s, and all 1,200 ticks of the pitch-120 run.
The two Saturn views at tick 480 and planted EVA at 120 reproduced
the gear KFRs and PNGs. The signed Moon mission landed at 0.35 m/s
with 8.5% fuel left. All 14 mission save/load image cases matched.

The release-profile desktop harness passed 48 focused checks including
the two [Examples pickers](../../../../src/editor/designs_tests.rs),
undo, the Lune palette restore and single-step impact timeline.
The two opt-in silent macOS checks passed separately, including
first ignition on both launches and output callbacks. The test callback
wrote silence to the real output device. No device setting changed.

The signed app used its own resources from a neutral working directory.
Strict verification passed. All 207 resources, 20 embedded editable
examples and the shader were checked against source. The native
offscreen path captured both picker screens and the loaded designs,
the three maps, both stages of the Wren impact and the gear stroke.
All 34 direct captures matched their paired packet replays, 12 more
exported packets replayed twice, and ten restores matched the original
KFR and PNG. The release harness drove editor controls. The offscreen
captures used the named craft and examples options.

The retained private worktree is `wt-3284b0a0-2b4`.
`dist/23-air-final` holds the exact ladder, pre-signing release,
archived test pins, verified scripts, raw flights and logs.
`dist/air-ef21a49a/verification` holds both KMR and KFS pairs under
`fast`, their restorable slots in `metal`, native images and the
checksummed packet archive. The original `dist/23-air-check` and
`dist/air-281eab45/verification` remain separate.
