# 20-strike-bed • Lunar crater contacts

This study starts with models 451/452 on `745014cfc0dc218d7e23eb528278aedfe56a8138`. The [original high-speed study](../../high-speed/README.md) measured two different excursions. The same two-part empty vehicle hits the Moon at 8 km/s in each case. At normal incidence the torn tank passes into an existing crater wall before its centre-based contact patch sees the wall. In the oblique strike the detached tank creates a rim under the capsule. Changing the collision search alone cannot prevent that second event.

## What the observer measures

`run_bed.py` copies the original test fixture into a private source tree, retaining the original 60 Hz `Run::tick` calls and interruption behaviour. `observe.py` extends the original accepted-motion observer. Discarded trials discard their samples. `path.csv` holds primary-relative inertial coordinates measured from the fixed initial site in `frame.csv`. `frames.csv` adds one row per path row. Match `step,owner,index,stage,end_s` to `step,owner,index,stage,time_s`. Stable sources are capsule 1 and tank 2, with distinct Fore and Aft sections after tearing. The records include the shape, pose, COM coordinates relative to the primary, inertial velocity, world spin, angular momentum, body mass and flex velocities. COM quantities repeat for every solid on an owner. `free-lo`, `free-hi` and `target` are independent diagnostic samples, excluded from ordinary motion. Keep identical times on both sides of each response, remap and edit.

For every frame, `beds/<id>.bin` is an encoded, round-tripped terrain snapshot. Snapshot identity comes from the journal, not revision count. `full` comes from the motion's own world before the next common commitment. `substrate` removes shallow skids only. `selected` uses the trial's original high-energy selector for motion, arrival and response. The world rows instead reconstruct the instantaneous selector. `v1` retains the original observer's terrain, which can differ from selected for a response or world sample. Within each nominal record the four surface IDs agree. The additional groove crosses a real 8 m skid, 1 m half-width and 0.15 m depth, placed before initial gap adjustment. Each internal motion interval still uses its original selector.

The original sampler varies density based on height. `rays.rs` therefore reconstructs 418 fixed sites per posed solid within 20 earlier and two later observer records of every arrival, pair interaction and edit. These include both cap centres, 128 azimuths on each rim, 32 at half-radius on each cap and 32 at each of three intermediate axial fractions. A separate ray tests the actual tangent witness. Each site is queried against the same selected, full and substrate snapshots at its own epoch. At edits, `post_at_prior` and `prior_at_post` evaluate the *same point* on each bed, as the minimum can move around the rim. The independent [1,077-site grid](../audit/witnesses.md) uses different azimuths and inboard rings. Negative radial gaps establish actual submerged sites. Neither a grid minimum nor the depth at one patch is an upper bound on all possible penetration. Radial depth differs from shortest separating translation and from overlap between released parts.

## Ejecta diagnostic

`blanket.patch` is an isolated all-impact counterfactual, unsuitable for application to a save. The lip and bowl stay fixed. Spread the outer smoothstep of the positive profile from 0.5 to 1.5 lip radii. With x the chord radius divided by R, the ring area on the reference sphere is exactly 2πR² x dx. For outer width b, the integral of x times the unit-height rim is

    W(b) = 0.32 (0.68/2 + 0.32 × 0.35) + b (0.5 + 0.15 b).

Using 0.28 W(0.5)/W(1.5) as the new amplitude preserves the per-cut positive integral before any overlapping bowls, terrain limits or material compaction. The integrated bowl is unchanged. `footprint.py` independently quadratures both profiles. Conserving these integrals alone says nothing about ejecta travel energy, net positive surface displacement or the safety of an occupied site. The first normal crater has a depth near 2.924 m. Applying [the two profiles](footprint.csv) at 1.49, 1.50 and 1.51 R adds approximately 214, 213 and 210 mm to the existing surface there. An initially clear rigid footprint 50 mm above that ground would lose clearance at all three rays. This extends the failure to bystanders outside the original raised ring. The greater first moment would also need a transport work budget. This rules out using this profile, even though nominal peak samples improve. The terrain format, rendering, active flashes, cuts and save readers remain unchanged outside this diagnostic.

## Energy and reaction conventions

`balance.py` compares each arrival and its response at the same time for the same owner and unchanged mass M. With primary-relative inertial velocity v, world angular momentum L and world spin ω, the two rigid energies are M|v|²/2 and ω·L/2. The impulse is M Δv, the spin impulse is ΔL and their equal-and-opposite reactions are inferred for a prescribed ground. The reported angular reaction is about the primary at the outgoing centre, −(r_out × M Δv + ΔL). A coordinate correction r_out − r_in would add a separate (r_out − r_in) × M v_in term to the body's change about the origin. Do not bill that shift as contact torque. The ground is on rails. There is no integrated change in the Moon's orbit. A loss in rigid energy includes work redistributed into deformation, vibration and the moving ground. It does not determine the excavation work alone.

## Wall experiments

The first endpoint probe (`wall.patch`) tests the leading posed ring sample and two neighbours ±0.04 rad. It reduces the fore peak but can miss the trough between sampled angles. On the aft half the 0.338 mm correction left about 0.623 mm below the dry surface on the independent grid before excavation. A second diagnostic (`refit.patch`) minimizes along the discovered rim with ten halving turns. It still estimates the previous gap using a velocity chord evaluated on the ending terrain. Neither diagnostic should drive production.

The prior-point variant (`prior.patch`) captures the beginning attitude, position, flex pose and centre for one torn shell. The end candidate is mapped back into material space, then through the actual initial flex and rigid poses. It requires positive prior clearance greater than the ordinary 0.18 mm skin at the moving surface's starting time, matching selected journal, same shape, a nontrivial edit at the point and a closing velocity component greater than 100 m/s and 15% of the local relative speed. Clock, trajectory, time of impact search and ordinary clearance remain untouched. The one new material arm uses the existing cold contact manifold, soil work, impulse, torque, wear and common event handling. Keeping the stock patch gap above the skin prevents the fold from being seated against the wrong patch. No second impulse is added. A bounded radial correction accompanies a real impulse only. This endpoint check cannot prove continuity over unvisited material directions or a crossing that enters and exits between visits.

### Review source

`114f2fb7` isolates that prior-point response. Only an estimated tangent gap between 0.18 and 300 mm can admit this check, with no active support stamp, engine thrust, gear or building involved. The pilot additionally requires a high-energy approach, and both owners require edited lunar terrain, one torn source, matching shape and terrain snapshots, end speed times duration and actual material displacement each bounded to 50 mm and a final spin rate times the interval below 0.02 rad. A radial depth under the ordinary response threshold cannot trigger it. A 10 mm centred finite difference at the point supplies the local slope. The correction must place that ray on its own floor to within 1 µm. The original centre tangent still controls the earlier sweep and any support reseating.

The checkpoint comparison uses the whole `Run` to save and restore after the first interrupted game tick. A single serialized `Flight` omits the shared terrain. A private experimental round trip of that object alone gave a different continuation, so it is excluded as a restoration method. A separate disabled response control still computes the witness before routing the call through the stock solver. Neither the diagnostic gate nor any logging is present in the release candidate.

## Results on the natural clock

**Vertical approach.** First free-contact upper bracket 0.992842133 ms at 7,999.650 m/s closing. The actual solver made its first response at 0.992842117 ms. All arms keep the first interruption at 4.531606142 ms. At that point the ruptured 250 kg tank has split into two 125 kg shells. The cabin plus Fore weigh 925 kg, the detached Aft weighs 125 kg. The two owners still total 1,050 kg at every publication through 54.531606142 ms.

The [detailed tables and terrain snapshots](details.zip) show two distinct failures. On the original normal approach, revision 3 was already present. At step 995, 6.250000 ms, the selected minimum is +7.224 mm. At 996, 6.260320 ms, the centre patch still reports +188.717 mm. Its own support site on the true surface reads −19.850 mm and the rim grid reads −20.425 mm. At that latter site the first cut contributes 57.053 mm of excavation and 711.880 mm of uplift. The second cuts the bed down another 649.118 mm. The third contributes zero. Full bed and high-energy substrate agree. There was no new deposition across the crossing. The stock first response on that section waits until 1009 at 6.334051 ms. Its patch reads −0.041 mm, actual support −210.377 mm, grid −210.796 mm. The independent 257-point rim reaches −210.996 mm. Measuring from the natural terrain alone would miss the mechanism.

The revised Aft response affects the upcoming Fore pose. Compare like sections by time and role within each history. [Measured crossings](proofs.csv) use the actual material point on both ends of the step. Times below are ms, gaps mm and impulses N·s.

| Section | Arrival → response | Time | Prior | At arrival | Patch | Relative closure (m/s) | Normal impulse |
|---|---|---:|---:|---:|---:|---:|---:|
| Aft | 911 → 912 | 5.804240 | 9.710 | −0.977 | 7.246 | 639.91 | 63,411 |
| Fore | 996 → 997 | 6.260320 | 7.202 | −20.453 | 188.699 | 2,073.34 | 634,510 |
| Aft return | 3312 → 3313 | 35.831459 | 6.216 | −2.117 | 5.018 | 346.08 | 34,252 |

For Fore the velocity chord approximation gives a prior gap of only 6.710 mm. At 997 the independent sampled minimum rises from −20.450 to +78.759 mm on revision 3, before cut 4. The COM moved 20.453 mm. The audit held the old shape and translated it first, leaving +0.003 mm. Refitting the centre at the old radius gave +36.534 mm. Existing wear reduced both radii from 625 to 590.859 mm for the rest. Axis unchanged. The fold was unseated and its projection was zero. The separate Aft hits have COM shifts of 0.977 and 2.117 mm with unchanged section dimensions. The latter occurs **after** the two-tick deadline. It precedes the fifth edit, which adds clearance.

All 16 [accepted responses](response.csv) on the frozen cases have positive normal impulses, lower total rigid kinetic energy and no measured fold projection. The largest angular residual |ΔL − arm × MΔv| is below 0.19 N·m·s and below 0.01% of |ΔL|. The calculation includes vehicle spin and any same-epoch refit, so this is a finite residual check. For the Fore hit, |MΔv| is 695,794 N·s and |ΔL| 599,156 N·m·s. The rigid loss is 695.77 MJ versus the later stock 706.29 MJ. First-response work and the first two edits remain on their original histories. No separate work, force, or crater is injected.

A separate [shadow check](shadow.py) exercised the 16 accepted sites on copies only. In turn it perturbed the prior time by 1 µs, replaced the starting bed, and set the prior material pose to the incoming one to give existing overlap. All failed eligibility. Keeping the incoming geometry, a separating point, a 1,000 m/s skim closing at 110 m/s and normal closure at 99 m/s all failed. A 210 m/s normal approach passed. These inputs test the guard without advancing an artificial world. The resulting clocks, states, frames, pair rows and beds were identical to the original candidate.

[Recorded solver budgets](budget.csv) match each event to one point, one positive normal push and one appended 42-byte impact record. At the nominal Fore crossing the solver dissipated 698.691 MJ of contact work and passed 664.929 MJ of compression to the hardware-strike rule. This differs from the inertial rigid diagnostic above. The work calculation uses the moving ground, contact velocity and structural motion. Under the [hardware and firmness rules](../../../../design/simulation.md) lunar soil has no separate pulse discount. The edit visualizes existing dissipated work. The compression implied 309.360 kg of participating mass at the solved speed and produced one 5.781 m radius crater. All earlier cut bytes stayed intact. The Aft, Fore and returning Aft computations occurred 6, 3 and 2 times respectively in trials, with just one final edit each on steps 916, 1002 and 3317. The charge to the final bed never includes the discarded trials.

**Oblique approach.** First free-contact upper bracket 1.050144562 ms at 4,751.521 m/s closing. At 2.244383267 ms, steps 824 and 825, the capsule has the same pose before and after the second cut. Its previous minimum changes from +150.417 to −117.117 mm at the same site. The new minimum site changes from +151.630 to −118.521 mm. It lies 1.10043 crater radii from the second cut's centre. The bowl contributes nothing there, the rim raises the surface by 270.150 mm. The next elapsed interval is 3.213 µs. At 826 the patch reads −130.473 mm and a radial witness reads −129.382 mm. This new bed appeared underneath the intact capsule. The torn-wall rule deliberately leaves the trajectory unchanged. Deferring the rim, dropping positive material or extending the ring into other bodies would require a separately validated ejecta and occupancy model.

### Nearby starts and controls

The [18-case table](cases.csv) records peak signed patch and original sampled radial gaps separately. Negative entries are below the surface. `wall` and `refit` in **geometry tables** mean the earlier diagnostic probes, while `prior` reproduces the source submitted for review. `blanket` is the rejected deposition study. The [source check](source.csv) compares path, frame, event, pair, terrain and publication files. All 18 cases agree between the final source and prior experiment. [Additional checks](controls.csv) cover stock parity, disabled response and restored simulations.

| 8 km/s start | Original radial peak (mm) | Revised (mm) |
|---|---:|---:|
| Vertical 7.8 m | 211.031 | 24.955 |
| Vertical 8.0 m | 210.796 | 20.448 |
| Vertical 8.2 m | 210.959 | 10.883 |
| Vertical 8.9 m | 212.382 | 10.719 |
| Vertical with trough | 210.734 | 20.403 |
| 6,400 down, 4,800 lateral | 47.328 | 7.892 |
| 4,800 down, 6,400 lateral, 4.6 / 4.8 / 5.0 / 5.7 m | 119.326 / 129.382 / 133.081 / 160.461 | unchanged |

The trough case contains 8,737 stock and 8,066 candidate solid observations with distinct selected and full snapshot IDs. The retained substrate still contains craters. The clear and closer clear cases, ridge, shallow strike, slow, supported landing, atmospheric and intact atmospheric trajectories stay byte-identical. The 595 m closer clear case has a conservative swept clearance lower bound of 4.391 m over three game calls. Its actual observed gap is much larger. Sixteen threshold-qualified responses are positive observations, not proof of complete coverage. The method is deliberately silent on separating and grazing material, prior penetration, large turns, ambiguous matches or deep crossings.

The [extra mirrored controls](mirror.csv) are separate from the frozen set. Reflected −4,800 and −6,400 m/s approaches match stock. With −20 and +20 m/s lateral speed at constant 8 km/s, the respective radial excursions fall from 213.094 and 208.718 mm to 15.816 and 16.088 mm. No new observed pair penetration. The small pair checks are independent of the optional bottom-of-crater response.

[Recovery](recovery.csv) brackets one and two 1/60 s periods after the first free reference with actual, unshortened whole-world samples. Across the 12 lunar impact inputs the smallest revised radial gaps at those brackets are 1.022 m and 0.290 m. In the nominal normal case the second deadline at 34.326175 ms lies between 34.268045 and 34.375000 ms with radial margins of 361.788 and 359.775 mm. These samples do not by themselves establish a continuous bound. See the [independent audit](../audit/witnesses.md) for the distinct spatial convention. No sampled high-speed depth exceeds 300 mm. The oblique occupancy cases remain above the preferred 100 mm.

The [independent source comparison](../audit/trials.md) rechecked 408 input files and 186 ordinary states on `114f2fb7`. Its 1,077 independent sites per posed solid put the nominal Fore peaks at 210.996 and 20.450 mm. Only six of the 18 fixed cases had a changed path. All retained their first response, request, interruption and end times, mass and debris count at publication.

## Reproduce

Use a fresh output directory from this evidence checkout and Python 3.10 or newer. The private test export takes one Cargo job at a time. [Four offline diagnostic patches](variants.zip) apply separately to the same baseline. The patch named `wall` is the crude first trial. The release build label `wall` below always means the reviewed prior-pose source. All Cargo inputs are locked and offline.

```sh
P=benchmarks/encounters/strike/bed
T="$PWD/target/bed-check"
mkdir -p "$T"
bash "$P/reproduce.sh" "$T/geometry"
CARGO_TARGET_DIR="$T/mission" CARGO_BUILD_JOBS=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_OPT_LEVEL=1 CARGO_PROFILE_TEST_DEBUG=0 RUSTC_WRAPPER= cargo test --offline --frozen -j1 --no-default-features --lib -- --test-threads=1 guided_landing torn_shell_hits_the_edited_wall_after_restore fast_ground t07_water t07_splash
bash "$P/build.sh" "$T/release" stock
bash "$P/build.sh" "$T/release" wall 114f2fb7e55cec6a4513878ef84916c0f3174f6f
python3 -B "$P/pilot.py" trace "$T/release" "$T/pilot"
python3 -B "$P/verify.py" "$T/release" "$T/pilot"
```

The optimization-level-1 run passed all eight tests including guided landing, the 120-call landing control, four water or splash fixtures, displacement and the restored impact. The plain private harness also passed 35 tests filtered by `flight::contact::`, `torn_shell_hits_the_edited_wall_after_restore`, `t07_water`, `t07_splash` and `steering_reactions_suspension_and_water`. `rustfmt --edition 2024 --check --config skip_children=true` passed on all seven changed Rust files. `cargo clippy -j1 --offline --frozen --no-default-features --lib` completed with 12 warnings in untouched files, including the existing `fetch_update` deprecation in `src/craft/graph.rs`.

Only during an exclusive window with a clear preflight, run the following.

```sh
sh "$P/preflight.sh" >"$T/pilot/before.log"
python3 -B "$P/pilot.py" time "$T/release" "$T/pilot"
sh "$P/preflight.sh" >"$T/pilot/after.log"
python3 -B "$P/pilot.py" report "$T/pilot" "$T/tables"
```

## Pilot cost of the wall check

**Decision for review.** The prior-pose candidate improves the formed-wall contact. Its physics change requires coordinated integration checks and recording review. There is no general performance claim. The oblique deposition issue and the two-vehicle 500 m/s stall remain open.

Four fresh [optimized executables](identity.csv) were built with no default features and distinct targets. Cargo artifact reports show opt-level 3, no enabled features and no cached example. A one-worker and four-worker [nonclock comparison](nonclock.csv) and independent trace pass matched all 1,562 Saturn ticks per arm and worker. Both parked speeds used 181 ticks and fly used 1,200. The reference hashes and work rows are [the project's primary controls](../../high-speed/work/ticks.csv). Across the 67 supplemental steps the only changed outputs between arms were steps 1–3 of the normal ground case, preserving actual time, debris count and status. The fifth edit moved from the last publication to the preceding one. All timed work rows matched each arm's own reference.

On 2026-12-29 UTC the local Mac15,11 arm64 host had 14 physical and logical cores. CPU idle was 91.95% at 06:20:49 and 92.14% at 06:21:46. No competing project jobs appeared on either check. Load averages at entry were 4.61/5.66/5.16 and at exit 3.37/5.14/5.01. Desktop processes still ran. Swap-in and swap-out counters were unchanged across the two samples. This checks contention at the boundaries only.

One warm-up pair and 12 measured process pairs per case ran 06:21:00–06:21:42. In each of the four launch groups, six blocks ran each arm first, with seeded order and shuffled cases. Saturn used four workers at 60 Hz. The supplemental executable used one worker and two repetitions in each process. Medians of the two repeats form one supplemental process sample. P95 and p99 are nearest ranks within each run. Both select the maximum on a 3–5 step supplemental run. Overruns count all measured steps including both repeats. All figures are elapsed milliseconds and fixed indices are zero-based. The maxima are the worst individual measurements across the 12 blocks.

| Scenario | Arm | Total median | p95 | p99 | Peak median | Max (tick) | >16.67 / >33.33 |
|---|---|---:|---:|---:|---:|---:|---:|
| Parked 500 | Stock | 445.659 | 6.748 | 15.173 | 22.755 | 23.584 (32) | 12 / 0 |
| Parked 500 | Wall | 442.731 | 6.732 | 15.071 | 22.620 | 24.126 (32) | 12 / 0 |
| Parked 250 | Stock | 239.143 | 3.412 | 6.908 | 7.682 | 7.841 (0) | 0 / 0 |
| Parked 250 | Wall | 237.554 | 3.392 | 6.870 | 7.645 | 7.858 (0) | 0 / 0 |
| Fly 120 | Stock | 425.126 | 1.301 | 2.195 | 9.663 | 9.930 (760) | 0 / 0 |
| Fly 120 | Wall | 422.680 | 1.283 | 2.151 | 9.655 | 10.032 (760) | 0 / 0 |
| Normal | Stock | 12.801 | 4.991 | 4.991 | 4.991 | 5.293 (1) | 0 / 0 |
| Normal | Wall | 12.091 | 4.959 | 4.959 | 4.959 | 5.134 (1) | 0 / 0 |
| Oblique | Stock | 151.915 | 59.183 | 59.183 | 59.183 | 60.028 (3) | 72 / 72 |
| Oblique | Wall | 149.776 | 58.223 | 58.223 | 58.223 | 59.300 (3) | 72 / 72 |
| Ridge | Stock | 44.649 | 19.292 | 19.292 | 19.292 | 20.158 (3) | 48 / 0 |
| Ridge | Wall | 44.710 | 19.281 | 19.281 | 19.281 | 20.097 (3) | 48 / 0 |

The 500 m/s fixed 32/33 medians were 22.755/15.173 → 22.620/15.071. At 250 m/s, 45/101/102 were 6.908/3.884/3.570 → 6.870/3.833/3.547. Fly tick 760 was 9.663 → 9.655. Every 500 m/s run still exceeds 16.67 ms on tick 32. The median paired p95 savings were −0.008 ms [−0.048, 0.187] at 500 and 0.014 ms [−0.074, 0.052] at 250. Intervals are marginal 95% bootstrap percentiles from 10,000 draws of whole process pairs. Twelve blocks do not qualify an adoption or tail claim. Normal ground saves 0.689 ms [0.599, 0.798] in 12/12, with different physics and fewer late steps. Oblique and ridge preserve path and work. Their small time shifts can include code layout and host effects.

See [every scenario separately](pilot/summary.csv), [matched blocks including warm-ups](pilot/blocks.csv) and [paired estimates](pilot/effects.csv). The small orbital, slow, clear and atmospheric controls are separate rows. To regenerate all three tables from the [archived releases' output](pilot/raw.zip), extract into a fresh folder and pass it as the first argument after `report` in `pilot.py`. Regeneration matched all three files byte for byte. Original profiles, captures, pilot and host logs are retained locally under `/private/tmp/astral-20-strike-bed-745014cf-08b/target/bed`.
