# Aircraft gear and airframe checks on Apple silicon

[23-gear-check](../../../tracker/23.md#aircraft-gear-and-airframe-integration) ·
`c2b07ca5`, models 461/462. This is a simulation and replay comparison.
No wall-clock performance claim. **The optional stock ladder still
fails its heavy-mild assertion.** The other original guards passed.

## Inputs and controls

[Flight results](ladder.csv) include the requested limit and observed
tick. The original [commands](../../spaceplane/load-ladder/cases.txt)
cover 51 flights plus [40 signed control forks](axes.csv).
Run the [ten approaches](../../spaceplane/load-ladder/approaches.txt)
separately via `LADDER_CASES`. The three additional cases use these
same control names and ticks after launch.

```text
spear-cycle sonic-jet 660 0:stability 0:Z 187:S 252:- 336:gear 504:gear
spear-clean sonic-jet 1350 0:stability 0:Z 187:S 252:- 336:gear
nose-1140 wren-trainer 1450 0:Z 1140:W 1140:X
```

| Revision | Contents | Heavy-mild positive endpoints | Clean Spear altitude at tick 1,350 |
|---|---|---:|---:|
| stock | [e786fb05 results](../../spaceplane/load-ladder/results.csv) | 1 | 589.615 m |
| 9a57f557 | Published dry floor and EVA, runtime c522446d | 1 | 589.615 m |
| fbdda0ae | Dry plus heavy gear, fold and new Spear | 1 | 577.767 m |
| 66b2772b | Same gear plus mirrored wall mounts | 2 | 588.580 m |
| c2b07ca5 | Also overload, picked seats, bay and format changes | 2 | 588.580 m |

These are within-revision replays. Each run used the matching project
root, catalogue and [craft](inputs.sha256). The ladder reads
`examples/*.craft` from its working directory. The Spear wheel test
and desktop application embed that input. The dry Spear SHA-256 starts
`f43e517a`, the new one `5d836410`. Both the release pin and signed
executable contained the full new file, and the old copy was absent
from the release pin. The original ladder source hash starts `8afcd375`
in all four fresh comparisons. It was supplied as a test only where
the revision predated the ladder. All runs verified replayed events
and suspended snapshots before evaluating the final guard.

### Wheels and stowage

Run `heavy_wheels aircraft_gear_supports_the_axle perseverance_draws
t07_terrain_rolling_wheels --nocapture --test-threads=1` on the library
harness. Repeat with the test-only `pairs-only.patch` from
`wt-5661d5fc-be9/dist/13-heavy-wheels`, SHA-256
`d4b25a5efcba4460b7ba5bd41454a58ab24fa0222cdd8c59ec7d78d9f6635e54`.
All eight checks passed on both four individual mounts and two
reflected pairs. Each of the five normal aircraft and four powered
runs loaded all four supports, exceeded 5% of weight in peak load at
each fitting, showed brake grip without motor torque and stopped below
0.000001 m/s without wear, set, lost parts or attachment damage.

| Rig and fill | Wet kg | Roll or drive m/s | Peak yield | Overload result or consumption |
|---|---:|---:|---:|---|
| Condor 50% | 67,978.6 | 9.649 | 0.708 | Clean stop |
| Mammoth 50% | 68,938.6 | 9.678 | 0.653 | Clean stop |
| Dash 8 50% | 65,418.6 | 9.637 | 2.071 | One shed |
| Kestrel 100% | 118,183.9 | 9.626 | 2.397 | One shed |
| Condor 100% | 121,683.9 | 9.668 | 1.778 | 0.152079 wear, none shed |
| Mammoth 100% | 122,643.9 | 9.697 | 1.521 | 0.009411 wear, none shed |
| Trail 0 / 8 / 25% | 10,373 / 18,966 / 37,226 | 6.000 / 3.157 / 0.540 | 0.142 / 0.266 / 0.520 | 742 / 873 / 873 kJ |
| Quarry 50% | 65,578.6 | 4.000 | 0.711 | 2,326.5 kJ |

The only difference at printed precision was 1 N on two overloaded
Condor fittings. Peak loads were 772545, 770509, 396261 and 269196 N
on individual mounts and 772545, 770508, 396261 and 269195 N on pairs.
The wheels coasted at 9.141 m/s after two seconds with brakes released.

The old Spear fits its old linkage. Under the new linkage the old main
gear contacts the fuselage in the folded position. Rotating the mains
180° makes them fold forward while the nose folds aft. The signed
hangar series isolates this change. The in-flight cycle independently
checked both half strokes, stow by 480 and return by 660, with no hit
or loss. The combined flight ended at 218.177 m, compared with 218.809 m
dry and 215.483 m gear-only. The clean branch stays stowed through 1,350.
Condor's twin treads, individual and paired supports, jam, independent
reversal, detached fork and tyre restore all passed. The separate
wheel-fit obstruction was visible at 0.66 s.

### Cabin strain and handling

The original 65% fuel command includes the fine pitch correction at
348–354. At 6,746.98 kg it touched pavement at 1.0721 m/s on tick 359
and stopped at 1,550. The guard allows one positive tick endpoint.
[The observer](strain.csv) reproduces two, 0.0000006292 at tick 360 and
0.0000108399 at 361. Strain was zero at 362 and at every later tick
endpoint through 1,800. Later short pulses within a tick still count
towards the integral. No loss of command, blackout, wear, fracture or
damage was observed. The mirrored build already gives the same failure.
The separately recorded input without the correction stopped at 1,581
and is not a substitute for the guarded input.

| 65% control | Peak strain | Integral of positive strain in seconds | Cumulative positive dose | Above 5.5 g in ms |
|---|---:|---:|---:|---:|
| [Stock](../air-strength/controls/crew.csv) | 0.000176216 | 0.000002262 | 0.000274973 | 15.915 |
| Prior mirror and prior overload, each | 0.000160917 | 0.000001945 | 0.000260840 | 16.131 |
| Combined | 0.000161026 | 0.000001969 | 0.000265125 | 16.147 |
| Combined without fine correction | 0.000205691 | 0.000002730 | 0.000378362 | 16.142 |

The [accepted-substep integration](../air-strength/README.md#work-impulse-and-crew)
counts positive strain until recovery reaches zero. The observed and
ordinary tapes matched for both commands. The tiny extra positive sample
would have been missed by checking only peak strain or final state.

All five standard climbs turned and stayed intact, peaking at 0.785
of yield or less. The 40 control forks had no cuts or damage. All five
mild hops landed intact. The hard Wren strike closed at 15.4565 m/s and
disabled hardware. Hard Dove and heavy Spear reached damage fractions
0.00692 and 0.21134. All five hard runs landed without separation.
Full mixed commands cut wing 7 on Spear at 634 and the heavier aircraft
at 788. At high speed neutral, fine pitch and roll remained intact.
Pull, push, mixed and yaw first cut at 1,218, 1,220, 1,219 and 1,258.
Three ticks of pull caused no damage, four caused damage, ten retained
the wing and eleven or twelve lost it at 1,218.

| Spear fuel | Dry endpoint | Gear only | Mirrored and combined |
|---|---|---|---|
| 65–75% | Intact | Intact | Intact to 1,200 |
| 80% | Cut 1,108 | Damaged, no cut | Damaged, 13.353 m clear at 1,200 |
| 85% | Cut 1,083 | Cut 1,125 | Damaged, 5.434 m clear at 1,200 |
| 90% | Crash 667 | Crash 678 | Crash 716 |
| 95% | Cut 684 | Cut 676 | Cut 675 |
| 100% | Cut 696 | Cut 681 | Crash 685, six failure events |

These limits refer to the fixed rotation schedule. Extending rotation
by 20 ticks at 80% gave 135.441 m clearance at 1,200 without damage.
All 51 main rows and 40 axis rows match the mirror stage. Every cut
and crash above ends that run, even when the retained root still says
Flying. No extrapolation to a successful landing is implied.

The field Wren reached 53.535 m, touched grass at 0.7498 m/s and
stopped intact at 2,736. Caravan 2250 landed damaged at 3,200. Caravan
2270 crashed at 2,896, one tick earlier than dry or gear-only. At 2310
the dry and gear-only runs cut one wing at 2,901. Mirroring brought
that cut to 2,889. Excess compression then cut both wings at 2,889.
All three early observations deliberately stop at 2,884. The 2,896
comparison ends early at 2,889 for 2310, so it has seven fewer ticks.
Only 2250 reached its full 4,200-tick approach.

### Separate ailerons, picked mounts and impacts

The 14-part Wren passed the snap, deflection, signed input, mid-throw
restore and replay checks. At 1,200 it was 10.65 m clear at 40.71 m/s.
The keyboard replay is 628 bytes and its KSS is 45,714 bytes. The
[picked-seat test](../../../tests/skin_loads.rs) and private ladder
reproduced identical KSS at the first pause on each of the four
modified flights. The dedicated test continues for six ticks after
restore. Its longer KMR is intentionally different.

| Aircraft and branch | Mount moments in N·m | Outcome |
|---|---:|---|
| Wren, 842.14 kg, centred | 416 / 419 | Intact through 1,320 |
| Wren, full mixed at 1,200 | 729 / 724 | Intact through 1,320 |
| Spear, 5,250.48 kg, centred | 735 / 735 | Intact through 720 |
| Spear, full mixed at 600 | 953 / 1,072 | Intact at 612, damage at 614, wing 7 lost at 636 |

All four seat errors rounded to 0.000000000 m. The weighted Spear
had two 100 kg blocks and reached 151.99 m at 244.52 m/s at tick 600.
The ordinary Spear's corresponding cut at 634 uses its lighter original
layout.

The [Wren strike survey](../air-strength/README.md) reproduced the
previous overload cut and control outcomes. All 24 Wren drops at
30, 35 or 40 m/s down shed parts. Five had crashed by 0.5 s. The
40 at 1–15 m/s had no cuts, then four of eight at 20 and seven of
eight at 25 cut. Of 132 matrix rows, ten Spear rows changed values
after the gear change. Loss, body counts, control and status stayed
the same. All 90 sampled follow-up rows matched. Eleven command
flights replayed. Two tick-960 crew readings shifted slightly.

The 1,140-tick pitch and cutoff hit at 39.326 m/s total, 24.542 m/s
normal. The motor detached from one connected eleven-part cabin and
wing assembly at 1,305. The motor is the original root, so its status
was Crashed and it reported eleven lost. In dry, gear-only and mirrored
controls the motor failed but stayed attached through 1,450. The new
terminal state cannot establish later cabin exposure.

Closed service and cargo bays kept battery and tile drag and heating
at zero. Opening restored 204 / 525 N and 144 / 370 kW approximately.
Manual and staged shell release, nested shielding, door travel, plate
positions, reload, protruding parts and assembly clearance passed.

## Collision checks

[Saturn observations](saturn.csv) use zero-based request indices.
`natural` is one 1/60 s request from the last accepted instant.
`common` retries any short call to a common target before advancing
the target. One and four workers agreed byte for byte for each clock
through 181 parked requests and 1,200 flying requests. The long
ordinary 250 repeat agreed at both counts through all 7,200 requests.
The longer 500 and flying controls used four workers.

An isolated reader counted the root, its companion and every debris
body once, summing all three physical stores in every slot. Its rows
matched the original pins, including terrain and ship digests, start
events, partial steps and work counters. Dry, gear-only and mirror
controls gave the same states and mass ledgers for all six runs.
The parked controls use a pair of stock Saturn Vs released one metre
apart. No call hit the work limit or reached the 16,384 edit cap.

### Parked, 500 m/s

Ordinary request 181 ended at 3.022044 s with 31 debris bodies, 739
starts and 2,662 terrain edits. The full 7,200 rows matched dry. The
last start was at index 1,459 and all 33 bodies stayed parked from
1,524 with 799 starts and 12,742 edits. The mass reader covered
1,550 requests through that stop. Fuel reached zero at 10.788710 s.
The 181 equal targets took 182 calls and produced 30 bodies, 771
starts and 928 edits on both builds. This short equal-time comparison
does not resolve the earlier long equal-time pair issue.

### Parked, 250 m/s

| Ordinary clock | Dry, gear and mirror | Combined |
|---|---:|---:|
| Debris / starts / edits after 181 | 27 / 241 / 339 | 27 / 241 / 320 |
| Last start index | 701 | 857 |
| First index continuously parked | 2,007 | 1,688 |
| Parked at simulation time | 33.444523 s | 28.151571 s |
| Debris / starts / edits after 7,200 | 29 / 452 / 5,760 | 30 / 624 / 6,272 |
| Final time | 119.977856 s | 120.001571 s |

The first changed ordinary request was 161. A 231 kg S-IC fin
separated at 2.693690 s instead of 2.695703 s. Both had released six
fins by request 181 at 3.026571 s. The combined vehicle shed a seventh
at 4.159539 s. Body pair 23/25, an S-II assembly and collar, accounted
for 337 repeated starts on 156 ticks from 311 through 683, compared to
156 starts on 82 ticks from 311 through 701. Combined closure on that
pair ranged from 0.251 to 8.223 m/s. Its last start was at 0.327 m/s.
The later start at 857 was pair 1/31. The extra starts and edits are
real despite earlier parking.

The 181 equal targets took 182 calls, first differing on target index
163. At 3.033333 s both had 28 bodies. The dry counts were 228 starts
and 391 edits, compared with 226 and 364 combined.

Both parked speeds began with 373,873.818754 kg dry. Each released
two fairing shells of 1,533.467510 kg apiece, each drawn as four
short-lived pieces outside the persistent debris list. The [shell
profile](../../../src/craft/fairing.rs) integrated independently gives
the same mass. Both speeds retained 370,806.883734 kg dry. At 250 both
retained 223,639.344 kg of propellant on request 181 and none at the
end. First zero occurred at 16.844523 s dry and 16.851571 s combined.
Absolute dry residuals and any numerical increase in stored fuel stayed
below 0.000000003 kg across the observed calls.

### Flying Saturn, pitch at tick 120

Here 120 is a command tick. The first difference was index 759 in
both clocks, after the root had crashed. The root and all its fragments together retained
186,936.909377 kg dry throughout. Four 231 kg S-IC fins started on
the released first-stage assembly. Its first two fins separated at
12.660390 and 12.660673 s combined versus 12.660911 and 12.661024 s
dry. The two remaining fins separated at 12.667266 and 12.668099 s
combined and stayed on the dry assembly. The earlier [isolated
excess-compression study](../air-strength/README.md#collision-controls-and-mass-ledger)
found the same first releases. The mirror control here still matches
dry. Saturn uses no picked skin mounts, opening bay or landing gear.

| Ordinary motion, index 759 | Dry first / second fin | Combined first / second fin |
|---|---:|---:|
| Surface-relative speed in m/s | 1,946.22 / 568.04 | 37.34 / 28.29 |
| Angular speed in rad/s | 2,041.40 / 411.98 | 5.18 / 0.73 |

The motion samples were taken at the end of the call after separation. The
first dry fin also reached 1,867.08 m/s on the equal-target clock
compared with 37.33 combined. At index 1,199 the combined first two
fins were stationary on both clocks. The remaining two moved at
0.49 / 4.56 m/s ordinary and 0.28 / 6.84 m/s equal-target.

| Clock and revision | Fragments | Parked | Starts | Edits | Remaining fuel kg |
|---|---:|---:|---:|---:|---:|
| Ordinary 19.994959 s dry | 12 | 3 | 315 | 468 | 102,588.647 |
| Ordinary 19.994959 s combined | 15 | 6 | 328 | 654 | 0 |
| Equal 20 s dry | 14 | 10 | 255 | 385 | 107,087.802 |
| Equal 20 s combined | 15 | 7 | 288 | 335 | 0 |
| Ordinary 29.994959 s dry | 12 | 6 | 315 | 707 | 82,474.209 |
| Ordinary 29.994959 s combined | 15 | 11 | 331 | 717 | 0 |

The ordinary control retained 2,363,820.480 kg fuel at index 758.
The first large rupture moved from 759 to 760. Both had 554,696.582 kg
at 760. The next loss of about 447,287 kg moved from 774 to 771.
The combined remainder was lost at 779, 12.994959 s. Fuel escaping
the stores accounts for the wet-mass difference. Neither flying run
was fully parked by 30 s. The last observed combined start was at
index 1,491. Historical stock on the earlier terrain ended at 1,200
ordinary requests with 12 fragments, 316 starts and 468 edits.
Its earlier overload trial had 15, 325 and 604. The parked trials
already differ from that terrain at index zero.

### Ground and small craft

All 14 small-pair groups (620 calls) and eight ground groups (147
calls), including the 8 km/s collisions, matched the retained dry
results at both worker counts. These compare accepted steps and
published outputs. They do not bound unobserved intermediate overlap.
The dry floor's independent contact-depth and resting-pair questions
remain open.

## Reproduce

Use [the shared target and isolated environment](../../../AGENTS.md#share-cargo-build-artifacts).
Pin tests and examples under the build lock. The [ladder procedure](../../spaceplane/load-ladder/README.md#reproduce)
produces all primary recordings and the ten approaches. Set
`ASTRAL_STOCK_PARTS` to the matching checkout's `content/parts.toml`
and stay in that root. Run both invocations even if the first returns
101. For the extra inputs put the three lines above in a separate
`LADDER_CASES` file and give each invocation a fresh `LADDER_OUT`.
The modified craft come from `ASTRAL_TEST_SKIN_EXPORT` on the pinned
`skin_loads` integration test. No observer patch belongs in the game.

In the retained integration checkout `wt-604b364f-e0b`, compare
the original data with the stored tables using a fresh output directory
outside the retained evidence. The local checks use Python 3.14.
The contact check also reads the previous dry clocks in
`wt-5b82a920-550/dist/floor-f13d78f9/verification`.

```sh
set -eu
d=dist/23-gear-check
g=benchmarks/encounters/gear
out=dist/23-gear-repeat
mkdir "$out"
shasum -a 256 -c "$g/inputs.sha256"
python3.14 -B "$d/check-air.py" "$out"
python3.14 -B "$d/check-contact.py" "$out/saturn.csv"
for file in ladder strain saturn
do
    cmp "$out/$file.csv" "$g/$file.csv"
done
cmp "$d/cases/axes.csv" "$g/axes.csv"
python3.14 -B "$d/compare-tapes.py" repeat
```

The local evidence contains the test-only strain observer and wheel
patch, flight commands, KSS and KMR files, full test logs, camera inputs,
pin hashes and the offscreen app checks. The long runs used the pinned
clock-free driver in `driver/`. The separate mass reader in
`ledger/report.rs` was added only to private source exports by
`ledger/setup.py`. The dry, gear and combined readers used release
examples. The mirror reader used a test-profile library and development
example and reproduced the dry records exactly. The paired comparisons
do not use elapsed-time fields.
