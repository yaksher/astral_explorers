# Flight ladder after engine startup changed

**All ten flags remain reproducible with the [original commands](../cases.txt).**
On stock `281eab45` (model 463), four short hops never cleared the
measurement threshold. Two turns and four fast runs hit the ground. All
four fast recordings are byte-identical. The pilot never got to make
the intended input at tick 1200.

The separate [revised commands](revised.txt) passed all ten original
[checks](../../../../tests/load_ladder.rs) twice. Nine ordinary flights
finished intact. Full pitch at high speed deliberately tests for an
airborne fracture. A [second comparison](clearance.txt) also waits for
over 20 m before folding the Spear wheels. Use this latter departure
for the larger ground margin. No aircraft, hardware, test condition,
recording fixture or game code changed.

## First differences

The [previous release](../../../encounters/gear/ladder.csv) used the same
aircraft and weights. Short [prefixes](prefixes.txt) stop on each
command boundary before applying the next edge. The [samples](samples.csv)
show that the two models already differ at the first 60 Hz step.
The first speed includes settling onto the wheels. By one second the
loss of acceleration is clear.

| Aircraft and wet mass | Peak speed through tick 1, old → new (m/s) | Through tick 60 | At first S, tick and speed | At mild power cut, tick and speed |
|---|---:|---:|---:|---:|
| Wren Trainer, 826.14 kg | 0.177 → 0.163 | 4.320 → 3.643 | No pitch | 810 · 37.026 → 36.811 |
| Dove Jet Roll, 4,984.93 kg | 0.287 → 0.163 | 13.856 → 3.481 | 365 · 75.711 → 58.668 | 375 · 77.407 → 60.536 |
| Spear, 5,050.48 kg | 0.550 → 0.163 | 31.239 → 10.961 | 187 · 95.175 → 65.256 | 224 · 112.767 → 82.888 |
| Spear 65%, 6,746.98 kg | 0.425 → 0.163 | 23.356 → 8.139 | 275 · 103.991 → 81.031 | 330 · 123.135 → 100.773 |

These are running maxima through each accelerating interval. The Dove
here is `aileron-jet`. The heavy Spear changes only tank 3 from 26% to
65% fill. Both launch from rest. The [drive rise constants](../../../../src/craft/catalog/intake.rs)
are 12, 93 and 63 ticks for the Wren 140, JT8D and both Spear engines.
Using those delays nearly restores the rotation speeds. The comparison
includes every change between the builds and cannot isolate the
effect of the [rotor](../../../../src/craft/routing/response.rs) alone.

## Four mild hops

Each starts at full power and cuts to zero. None uses intermediate
throttle. All four original runs stopped intact, with zero impact,
joint and heat damage, zero crew strain and no jam. Their first ground
events can differ from the ladder's first touchdown. The ladder first
requires over 0.10 m of clearance. A zero touchdown tick leaves the
pavement and closure fields unmeasured.

| Case | Original crest and tick | Original first reported impact | Peak g / fraction of yield | Delay | Revised crest, wheel closure, X | Revised peak g / yield |
|---|---|---|---:|---:|---|---:|
| wren-mild | 0.08853 m at 877 | Wheel 912, 0.374 m/s | 1.697 / 0.048 | +12 | 0.297 m, 0.763 m/s, 160.7 m | 2.342 / 0.048 |
| dove-mild | 0.64 mm at 1 | None | 1.582 / 0.243 | +93 | 0.117 m, 0.540 m/s, 194.1 m | 2.108 / 0.419 |
| spear-mild | 0.64 mm at 1 | Wheel 241, 0.447 m/s | 3.159 / 0.163 | +63 | 0.133 m, 1.250 m/s, 84.0 m | 5.121 / 0.450 |
| heavy-mild | 0.64 mm at 1 | Wheel 839, 0.309 m/s | 2.480 / 0.243 | +64 | 0.115 m, 1.057 m/s, 194.0 m | 4.452 / 0.484 |

Wren made a smaller hop. The three jets never exceeded their first
settling sample. The revision delays every nonzero edge together,
including the six-tick fine correction on the heavy aircraft. All
four returned on the proper wheels on pavement below 2.5 m/s, stopped
below 0.05 m/s by tick 1800 and stayed undamaged. **All stopped beyond
the strip end at X = 240 m** (337, 830, 1039 and 1289 m). The two
revised Spears each showed one positive crew sample, at 332 and 426.
The Wren and Dove showed none. All ended at zero.

### Heavy hop sensitivity

On `c2b07ca5`, the same original heavy-mild cleared 0.107 m, touched
pavement at 359 at 1.0721 m/s, peaked at 3.5688 g and 0.429 of yield
and stopped at 1550 with zero damage. It **already failed** the one-tick
crew limit. [Strain](../../../encounters/gear/strain.csv) was positive
at 360 and 361 (0.0000006292 and 0.0000108399) and clear at 362. On
`281eab45` the original timing instead misses the hop. The following
[neighboring inputs](neighbors.txt) keep the fine correction and the
same guard.

| Delay | Crest (m) | First wheel tick / closure (m/s) | Peak g / yield | Positive ticks / peak strain | Result |
|---|---:|---:|---:|---|---|
| +63 | 0.09786 | 421 / 1.0601 | 4.517 / 0.480 | 423 / 0.000092763 | Below clearance gate |
| +64 | 0.11470 | 424 / 1.0566 | 4.452 / 0.484 | 426 / 0.000192050 | Pass |
| +65 | 0.12420 | 426 / 1.0718 | 4.545 / 0.492 | 428 / 0.000149314 | Pass |
| +66 | 0.15496 | 431 / 1.1563 | 3.599 / 0.467 | 432–433 / 0.000204924 | Two positive ticks |

The +63 closure comes directly from the wheel event and does not
qualify as a paved touchdown observation. All four stopped with zero
damage, no losses or failures and zero final strain. The +66 case
exceeded the count despite its lower peak vehicle load. Neither the
count nor the HUD load measures the pilot's instantaneous acceleration.
These few samples do not establish a safe timing interval.

## The six Spear departures

**Stock rotation was early.** At release on 252 the pitch was 4.12°,
clearance effectively zero and upward aerodynamic lift 9.2 kN. The
wheels started folding at 336 with only 1.934 m clearance (previously
33.062 m) and stowed at 480. The first climb peaked at 8.174 m at 534.
The [original turn](events.csv) was only 7.444 m clear at the 35%
command on 720, previously 262.288 m. Drive was still 0.684 a second
later when the pilot rolled right. Both responses happened after the
takeoff deficit.

- **spear-turn** banked up to 30.566° and reached track −4.950° by
  the stop. An unpaved wing strike at 1120 caused 100% impact damage
  and first joint damage. Peak utilization reached 2.913 at 1121,
  retained joint damage 81.59%. At 1122 it lost wing 6 with two
  failures, 17.932 g and 0.906720 peak strain. `Flying` is the status
  at the fracture cutoff. The gear-down command at 1470 never ran.
- **fast-neutral, fast-fine, fast-roll and fast-pull** all crashed
  at 1109 on the cockpit with 100% impact damage, one failure, no
  detached part or joint damage, 3.186 g peak and 0.255 of yield.
  Pressure had reached 87.068 kPa. No positive strain appeared by
  the crash cutoff. There is no post-crash measurement. No pitch
  or roll response at 1200 can be inferred from these tapes.

**heavy-turn** released at 365 with just 2.90° pitch. At 450 the
aircraft still had essentially zero clearance (previously 26.216 m).
The gear drive paused under load at 472, 475 and 477 and then resumed.
A first wheel event appeared at 552. Clearance crossed 0.10 m at
657, peaked at 0.177 m at 664 and the wheel hit at 678 at 1.9694 m/s
off pavement, with 8.74% deployment remaining. Utilization reached
1.156 and joint damage started at 679. A fuselage hit at 683 left
93% impact damage, later 100%. The gear reached stowed at 709.
The tick-750 sweep thus began on damaged hardware, with zero thrust.
Its W response had the wrong sign (+0.0384 rad/s). At 755 the
aircraft crashed with four failures, no separation, 5.909 g,
0.0214% joint damage and five positive strain ticks peaking at
0.001040. Neither the 45% command at 780 nor the roll at 840 ran.

### Why the climbing aircraft hit

[Clearance](../../../../src/ground.rs) follows the lowest hull or wheel
against local terrain. Vertical speed measures radial motion. Both low
stock departures ran into rising terrain with the wheels already stowed.

| Flight, crest to last full tick | Distance | Radial gain | Estimated terrain rise / grade | Clearance | Pitch | First impact |
|---|---:|---:|---:|---|---|---|
| Fast, 1031–1108 | 478.77 m | 28.77 m | 47.44 m / 9.91% | 19.343 → 0.152 m | 3.874 → 3.891° | 1109, cockpit, 21.744 m/s |
| Turn, 970–1119 | 757.12 m | 36.84 m | 51.71 m / 6.83% | 14.994 → 0.090 m | 3.342 → 1.868° | 1120, wing, 21.606 m/s |

During the last complete tick the fast plane rose 0.383 m radially
and lost 0.414 m clearance. The turn rose 0.186 m and lost 0.344 m.
Clearance closed at 24.85 and 20.62 m/s. Pitch changed by +0.00029°
and −0.00570° and bank had peaked at 0.006° and 30.566°. A banked
wing can be the low point. The measured rise of the ground is large
enough to explain the approach in both runs. Clearance differences at
60 Hz and instantaneous event normal speeds at a specific part need
not agree exactly.

[Six intervals](climbs.csv) integrate the reader's horizontal and
vertical speeds by trapezoids at 60 Hz, stopping before the impact
tick. The [independent calculation](terrain.py) evaluates the
[island field](../../../../src/terrain/vale.rs) using measured X and
approximate Z from [track samples](slopes.txt), starting at Z = 65 m
and integrating −tan(track) over eastward distance. X is used directly
as a near-equator approximation on the reference sphere. Moving both
endpoints 10 m to either side still puts terrain rise above radial
gain in all six intervals. This check does not resolve exact contact
normals, roll history or the moving hull support point.

### Restoring the maneuver and the wheel margin

Moving only S press and release by +63 ticks restored the six
outcomes with the original retraction ticks, though clearance there
was just 1.702 and 2.585 m. The separate [wheel test](../../../../src/wheel_fold.rs)
requires over 20 m. For the [larger margin](clearance.txt) also
delay retraction by 63 ticks. No change to any later pilot input,
duration or observation limit was needed.

| Aircraft | S press–release | Speed at press | Release pitch / lift | Fold tick / clearance | Stowed / deployed | Banked ticks / track | Peak g / yield |
|---|---|---:|---:|---|---|---|---:|
| Stock | 250–315 | 95.40 m/s | 12.05° / 97.3 kN | 399 / 32.96 m | 543 / 1614 | 603 / −7.804° | 4.861 / 0.786 |
| 65% | 338–428 | 103.78 m/s | 15.51° / 143.7 kN | 513 / 25.73 m | 657 / 1744 | 603 / −7.665° | 3.865 / 0.782 |

Both turns used fuel, ended over 250 m clear and exceeded 300 ticks
at 5–35° bank and 5° absolute track. They kept E then Q, the original
fine corrections, 35% and 45% power commands and final gear deployment.
The [12-tick forks](axes.csv) on intact aircraft at 600 and 750
passed both roll, both yaw and both pitch signs relative to neutral,
plus the combined-input check. W now gave −0.5060 and −0.5145 rad/s.
Neither turn incurred strain, damage or a ground strike.

With the same later fold, **fast-neutral**, **fast-fine** (Sf) and
**fast-roll** (Q) finished at 585.54, 636.29 and 572.33 m at 1350,
peaking at 90.85, 89.66 and 91.08 kPa. All exceeded 70 kPa and
remained intact with zero strain, 4.861 g peak and 0.723 of yield.
**fast-pull** held full S from 1200 at 557.52 m and 83.98 kPa.
Joint damage began at 1207, peaked at 94.93% with 15.624 g and
3.000 of yield at 1218, and both wings (6 and 7) separated at 1219,
564.32 m clear. The 14 positive strain ticks peaked at 0.096322.
This is a real airborne overload. The older release lost just wing 7
at 1218. Both satisfy the destructive check.

### Stall and equipment limits

[Published flags](observations.csv) distinguish a local panel stall,
a stopped gear drive and permanent damage. None of the mild flights
reported panel stall above 0.10 m. The original stock low climbs
reported it above that height only at 272–287. No stall flag was
active at either climbing impact. The original heavy turn last
reported it at 375 before clearing the ground. Both revised departures
still report panel stall during rotation (stock 318–407, heavy 431–467)
and then recover. The flag combines fixed and movable panels and cannot
identify a particular wing or prove loss of control. No fin stall,
blocked gear or gear jam was observed. The fixed-wheel aircraft have
zero retractable gear fraction. Impact and joint peaks cover the active
craft at published ticks. Loss or crash ends the run.

## Reproduce

The [results](flights.csv) retain the original ten rows from
`23-air-check`, their limits, both revised sets and all four neighbors.
[Boundary samples](events.csv) include physical state, panel and gear
flags, engine readings and new ground events after each indicated tick.
Control commands at that boundary are already visible in the reader.
The one-based [part handles](../../../../src/craft/catalog.rs) 23, 85, 96,
97 and 98 are wing, Caravan gear, Spar fuselage, Swift cockpit and
Swift gear. They differ from the physical pad ordinals of lost parts.

From this worktree root use the retained pins and a new output directory.
The [script](reproduce.sh) checks the binaries, catalogue and aircraft,
runs only supplementary schedules and uses the original 51-case export.
No build or game saves are needed.

```sh
export AIR="$PWD/../wt-3284b0a0-2b4/dist/23-air-check"
export GEAR="$PWD/../wt-604b364f-e0b/dist/23-gear-check"
export SPEAR="$PWD/../wt-372541a7-709/dist/31-spear-rotation"
p=benchmarks/spaceplane/load-ladder/spool
sh "$p/reproduce.sh" "$PWD/dist/31-spool-ladder-independent"
```

The neighbor test must exit with just `delay63-mild` and
`delay66-mild` flagged. Revised and clearance runs must both pass
and repeat byte for byte, including all KMRs. The [checker](check.py)
replays the tapes with the shared Spear reader, checks sample counts,
peaks, gear and impact events against the harness, and compares six
tables. It also accepts the retained per-tick CSVs without a binary
via `python3 -B "$p/check.py" "$AIR/cases" dist/31-spool-ladder`
in `wt-fb8c1bc3-a6d`. Reader and source in `$SPEAR` start with
SHA-256 `ad5c4825` and `a4d1a52e`. Each revision uses its own catalogue
and KMR format checks. These are sampled gameplay results, without
a performance or aircraft certification claim.
