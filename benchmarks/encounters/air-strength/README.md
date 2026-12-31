# Hard aircraft strikes on the runway

`14-air-strength` compares stock game sources `e786fb05`, the corrected
mirrored anchors `d63db1ac`, and those anchors plus the local fracture
and impulse transfer in this change. All controls used the original
aircraft, wheel geometry, catalogue and simulation model 457 in isolation.
No recording fixtures, orbital propagation or in-flight overload law changed.

## Command flights

Start the stock Wren on the runway, press Z and leave the sticks neutral
for 1,140 simulation ticks (19 s). Press W and X together and hold W.
On the next ground strike the motor tears away from the rest of the
airframe at **39.326 m/s**. The cabin and wings stay together. The
craft's original root is the motor, so the game reports eleven lost
parts, one released body, no remaining pilot and `Crashed`. In stock
the motor had 100% impact wear and no output. All twelve parts remained
attached with a working command path.

| Wren input after Z | Normal | Tangential | Total | Outcome with local failure |
|---|---:|---:|---:|---|
| X at 36.95 m/s airspeed, no stick | 0.580 | 34.050 | 34.055 | Touchdown without wear |
| W + X at tick 960 | 11.321 | 35.639 | 37.393 | Propeller disabled, no cut |
| W + X at 1,200, release W after 120 | 16.880 | 36.022 | 39.781 | Propeller and nose wheel disabled, all attached |
| W + X at 1,140 | 24.542 | 30.728 | 39.326 | Motor separates |
| W at 1,200, leave full power | 31.605 | 34.131 | 46.517 | Motor separates |
| W at 1,320, leave full power | 38.936 | 29.636 | 48.932 | Motor separates |

[Flown observations](flown.csv) use m/s at the actual impact point,
before response, for the first reported hull-to-ground impact after
liftoff. The observer matches event time, hardware type and normal
closing speed at the solver's feedback sample. Tangential speed includes
rolling motion. Pitch, up and across are sampled at the preceding
published state. The short-hop row uses `start_tick=0` as a sentinel
and never pitches down. Other rows use up to 300 ticks of W. A run
ends at the first terminal stop or 60 more ticks after contact. Crew
strain there belongs to the retained craft at that endpoint. A record
ending when the motor loses the pilot gives no subsequent cabin exposure.
All eleven candidate recordings resumed to byte-identical snapshots.
The 1,140-tick case was added after the ten-row mirror survey. A separate
mirror control at that input reached tick 1,450 with zero cuts, one
failed part and 24.542 m/s first closure.

## Controlled initial conditions

[Injection matrix](matrix.csv) sets the real parts 2 mm above the
level runway at prescribed attitude, matching surface spin and adding
the requested velocity to the rotating surface. These are initially
imposed sinks, distinct from the command flights. Each of the 132 cases
per build covers 30 game ticks, retrying early returns to the requested
time. No call hit the encounter limit.

| Wren strikes | Stock with a cut | Mirror with a cut | Candidate with a cut |
|---|---:|---:|---:|
| 1, 3, 5, 10 or 15 m/s down, eight attitudes per speed | 0 / 40 | 0 / 40 | 0 / 40 |
| 20 m/s down | 0 / 8 | 0 / 8 | 4 / 8 |
| 25 m/s down | 0 / 8 | 0 / 8 | 7 / 8 |
| 30, 35 or 40 m/s down | 5 / 24 | 5 / 24 | 24 / 24 |

Only five of those last 24 candidate aircraft reached `Crashed` by
0.5 s. Losing a wheel or wing can leave electrical command available.
At 35 m/s straight down the two main wheels separated. With an additional
35 m/s forward all three separated. A 90° bank lost a braced wing, and
a vertical nose-first strike separated the motor. At 35 down and 35
forward the heavier Caravan, Dove, Spear and Survey examples lost
9, 6, 8 and 2 parts from their original roots. Stock lost 3, 3, 4 and 2.
The number includes connected branches, so one cut can remove several
parts. At 1 m/s down and 35 forward the Wren showed no material damage
or crew strain.

The first three work fields in the matrix are the retained body's
published values at tick one. `peak_*` samples the retained body at tick
ends and can miss an internal spike or a failed joint removed by a cut.
`damage` lists impact wear by original pad ordinal, in percent. The
integrated crew peak in the matrix is distinct from the flown endpoint.

## Work, impulse and crew

A level 35 m/s drop of the 826.14 kg Wren starts with 506.0 kJ of normal
energy. Stock saturated both 100 kJ main wheels yet retained them, with
peak sampled attachment damage 2.31%. The solver already applied the
rigid impulse to the whole aircraft. The remaining contact pressure
decays over 25 ms, and only a small fraction of its work excited the
structure before damping. A wheel could reach 100% wear and keep
supporting ground reaction indefinitely.

For rigid aircraft wheels, runners, lifting surfaces and air engines,
sum damaging normal work after soft-contact, soil and energy limits
across the contact patch. Deduct the member's remaining hardware
rating once. Rolling, brake work and scraping alone cannot drive this
fracture. Members with their own shell or casing response keep it.
Estimate the outstanding fracture work of each attached joint with
its existing yield force, remaining damage fraction and fracture plus
folding travel. Continuous shells get the full doubled compressive
stroke even for oblique hits. A stock fixed wheel has 480 kN times
20 mm, or 9.6 kJ. Welds and struts resist in parallel. Both ends
may offer work to the same joint, which is paid once pro rata and
debited from the contact energy available for later vibration.

An initial trial kept the whole pressure tail on each failed wheel.
After the 35 m/s stop it predicted only 0.0134 peak strain on the
remaining crew versus 1.0 on stock. That trial was rejected. When a
struck member loses all load paths, the candidate uses the original
assembly's free rigid acceleration to split just the **new** impact
pulse. The equilibrium sweep transfers the residual force and free
couple across each failed tree edge at one common socket. Connected
members keep their own applied loads. The only work shared across the
cut is unused excess compression, allocated by wet mass. Existing
tails follow their members. The update adds no velocity or angular
momentum to the physical bodies.

[Recovery samples](history.csv) retain actual simulation times. The
35 m/s vertical case showed 102.86 g at the cabin on the first
publication and 91.53 g on the HUD. Strain reached 1, fell to 0.888
at 1 s, 0.522 at 4 s with the craft landed, and 0 at 10 s. With
35 m/s also along the runway the pilot likewise blacked out and
recovered by 10 s. Electrical command availability and blackout are
separate. The regression exercises clone and discarded trial, partial
and simultaneous release, loading both ends of one joint, a braced
wing, displaced load points with free couples, reversed source order
and repeated charging. This is a bounded local work estimate. It does
not resolve actual fracture stroke history, local stress waves or
plastic deformation of a torn tyre. A partly connected source keeps
the existing pulse path. Picked skin socket geometry remains separate.

## Ordinary and extreme loads

The unchanged `31-load-ladder` inputs at `e79b2ba7` were replayed
against [mirror](controls/mirror-cases.csv) and [candidate](controls/candidate-cases.csv).
All five climbing turns, [40 signed and neutral branches](controls/axes.csv)
and the Saturn ascent passed. All five mild hops reached Landed with
zero material damage. **One assertion failed** on both builds. The
revised 6,747 kg Spear hop recorded two nonzero strain samples against
a stock limit of one, peaking at 0.000010 and fully recovering. The
original uncorrected hop registered a single sample at 0.000182.
The limit and both inputs were retained. All recording checks ran
before that aggregate assertion. Holding full nose-up
for eleven ticks at high speed cost the stock-fuel Spear a part. A
ten-tick pulse left all attached with 97.68% peak joint damage.

The [mirror approaches](controls/mirror-approaches.csv) and
[candidate approaches](controls/candidate-approaches.csv) include a
53.54 m Wren descent to a 0.750 m/s touchdown and stop without wear.
The stock Caravan's 2,250 versus 2,270 cutoff difference already
occurred on a later strike after a bounce. At tick 2,884 both had
very little strain. The later cutoff destroyed the sole cabin on the
next hard impact, terminating its exposure record. The earlier cutoff
survived with damage and continued recording. The first loss also
censors the 2,310 cutoff trial. On the candidate it lost both wings
at tick 2,889. The mirror-only trial lost one at that tick.

### Mild touchdown exposure

The [crew ledger](controls/crew.csv) includes both 65%-fuel Spear
inputs on all three builds. The revised `heavy-mild` uses six ticks of
fine pitch-up starting at 348. At the ends of ticks 360, 361 and 362
the candidate measured 0.000000667, 0.000009715 and zero. Stock
measured zero, 0.000130987 and zero. The mirror correction alone
reproduced the candidate. All six recordings matched their corresponding
uninstrumented flight records byte for byte.

| Through tick 1,800, revised hop | Stock | Mirror and candidate |
|---|---:|---:|
| Highest strain at an accepted substep | 0.000176216 | 0.000160917 |
| Integral of strain over time, s | 0.000002262 | 0.000001945 |
| Cumulative positive dose before recovery | 0.000274973 | 0.000260840 |
| Time above 5.5 g, ms | 15.915 | 16.131 |
| Peak cabin acceleration, g | 7.641 | 7.649 |
| Final strain | 0 | 0 |

The observer accumulates the existing positive dose
`dt × ((g − 5.5) / 10)²` above 5.5 g and integrates the linear
strain segments, ending each recovery at zero. Later pulses can occur
entirely between tick samples. The one-sample assertion is descriptive
of stock. The game has no such limit.

## Collision controls and mass ledger

All 181 calls of each parked Saturn V collision at 500 and 250 m/s
matched stock for work, state and markers with one and four workers.
The 22 other ground, tank and small craft checks matched across 767
calls per worker count. These runs measured simulation results only.

The flying Saturn V check at 120 m/s first differed on zero-based
tick 759. The main vehicle had already crashed. At 12.66039 s a
231 kg S-IC fin on a released 14-member assembly took 998.27 MJ
of excess compression. Its fitting cost 26,880 J. The next fin hit
at 12.66067 s. Both versions released two fins by the end of the tick.
The candidate released the other two on tick 760. Disabling the
overload alone reproduced all 1,200 stock state digests. Enabling it
reproduced all 1,200 candidate digests. Both ended at 19.99496 s.
The candidate finished with 15 debris bodies, 604 terrain edits and
325 contact starts, compared with 12, 468 and 316 on stock.

| Tick | Stock wet kg | Stock fuel kg | Candidate wet kg | Candidate fuel kg |
|---|---:|---:|---:|---:|
| 758 | 2,550,757.389 | 2,363,820.480 | 2,550,757.389 | 2,363,820.480 |
| 759 | 741,633.504 | 554,696.594 | 2,550,540.078 | 2,363,603.168 |
| 760 | 741,633.492 | 554,696.582 | 741,633.492 | 554,696.582 |
| 1,199 | 289,525.556 | 102,588.647 | 186,936.909 | 0 |

The [mass ledger](controls/fuel.csv.gz) sums the root and every
debris body, counting each slot's three propellant stores once.
The first large tank loss occurred one tick later in the candidate.
The next 447,287 kg loss occurred at tick 771 versus 774. The candidate
then lost its remaining 107,409 kg at tick 779. Final fuel differs.
Across ticks 752–1,199 on both runs, dry mass stayed at
186,936.909377 kg within 2 × 10⁻⁹ kg of its initial value before
rounding. Fuel never increased. Wet mass never increased beyond
floating-point summation error.

The [eight transfer checks](controls/split.csv) include repeated
solver trials. For the new pulse alone, each compares vector impulse,
moment about the same origin (12.3, −4.4, 6.5) in the instantaneous
body frame, and work remaining after the fracture debit. The moment
includes each member's free couple and its load-center moment arm.
Maximum residuals were zero N·s, 4.85 × 10⁻⁷ N·m·s and 4.77 × 10⁻⁷ J.
The physical bodies received no second velocity change during this
transfer. Fuel lost to rupture leaves the simulated stores.

## Reproduction

Use the shared Cargo target and the project's locked build procedure
from the checkout being tested. The baseline and mirror checkouts need
this benchmark folder copied in first. In a disposable source checkout
apply [observe.patch](observe.patch) to register [survey.rs](survey.rs)
and capture the solver sample under `cfg(test)`. No observer is in the
game. Run these filters on the pinned `cargo test --profile play --frozen
--no-default-features --lib --no-run` executable, using a fresh directory
for each build.

```sh
export ASTRAL_PHYSICS_THREADS=4
mkdir -p "$out/tapes"
AIR_OUTPUT="$out/tapes" "$tests" --ignored --test-threads=1 --nocapture air_strength_ > "$out/air.log"
"$tests" --ignored --test-threads=1 --nocapture pulse_trace > "$out/trace.log"
python3 -B benchmarks/encounters/air-strength/summarize.py \
  --stock "$stock/air.log" --mirror "$mirror/air.log" \
  --candidate "$candidate/air.log" --history "$candidate/trace.log" --out "$fresh"
```

The original stock scan had a separate flight log and additional
exploratory inputs. Use `--stock-flights` for that log. The reducer
keeps the eleven specified commands, including the extra case on a
fresh mirror export. Wren and ladder test sources ran as private test
modules with only crate imports and fixture paths adapted. The
combined check should repeat the original integration tests and
refresh recording versions separately.

In the retained worker checkout, [ledgers.py](ledgers.py) cross-checks
the separate diagnostic pin `ee188d10` against the clock-free release
driver, both parked collision records and the six original Spear tapes.
Use a fresh output directory for the reduction.

```sh
python3 -B benchmarks/encounters/air-strength/ledgers.py \
  dist/14-air-strength ../wt-f0dd0bab-3fc/dist/23-crash-records/baseline \
  ../wt-0e7d05c0-db7/dist/31-load-ladder/final "$fresh"
```
