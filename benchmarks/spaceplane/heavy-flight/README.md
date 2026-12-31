# Kite fuel ferry on Condor gear

A 14.53 t aircraft lifted off on the standard Earth runway, cycled all three
legs, turned and stopped on rising ground east of the strip. **Only the late
flare stopped without damage.** Advancing exactly the same flare by ten
ticks put the engine into the ground one tick after the wheels touched.
The hard approach overloaded all three mounts. All three runs ended
`Landed` with the pilot aboard and all 16 parts attached.

This is an editable [benchmark aircraft](kite.craft) for the stock parts
at `c2b07ca5ff56e6502b202f0fdf6a04b2e1240689`, model 461. It adds no
menu entry. These were headless pilot sessions with ordinary inputs.
There was no return to the paved strip, forced flight state or solver edit.

## Aircraft and balance

Kite uses a Swift single-seat cockpit, two Comet intakes, a Spear engine
and a widening then narrowing fuselage. The 3.9 m diameter wing station
holds 3,005.77 kg of fuel at 9% fill. Both tapered sections are empty.
This represents a fuel load, with no passengers or separate cargo.
The 18.8 m span includes two 7.45 m semispans with 5.8 m root and 3 m tip
chords, 8° sweep, 6° incidence, outboard ailerons and a mirrored pair of
braces. The main wing area is 65.56 m². The main gear shares a single
mirrored placement at the 1.25 m aft station on the center section.
The centerline nose leg is also a twin Condor. Each leg weighs 1,120 kg.

[Preflight](checks.txt) checks a design round trip, an 8% fuel edit and
reversion, all movable panel throws, full gear travel and an idle stop.
The three leg shoulders start about 2 mm off the runway. The neutral
airframe boxes clear the local tangent by at least 1.55 m. The gear
check assumes space inside each host for the folded assembly. It checks
neighbours and other moving legs. It does not model fuel displacement
by internal bays.

- Wet center of mass is 17.749 m aft of the tip, centered laterally and
  0.556 m below the axis. At touchdown it is 17.750–17.751 m aft.
- At the starting pitch of 1.65°, the lowest nose tyre station is 8.599 m
  ahead of the mass center. Main contacts lie 0.859 m behind it and
  3.071 m either side of center. Level static moment balance puts 9.08%
  of the weight on the nose and 45.46% on each main. The twin nose
  tyres are level. The reported lateral shoulder is one of the tied points.
- After 60 idle ticks the magnitudes of the fitting forces were 1.15,
  53.05 and 50.98 kN in nose, right, left order. A fitting carries the
  load transferred between its host and leg. The runway also supports
  the leg's own weight. These readings are distinct from tyre reactions.

Kite landed at 14,448–14,464 kg. The earlier Swift-equipped Spear and
65% Spear short hops in `benchmarks/spaceplane/load-ladder/results.csv`
at this checkpoint **started** at 5,050 and 6,747 kg. Even the lighter
Kite landing exceeded twice the heavier Spear's initial mass. Those
earlier wheel touches were paved, with peak clearance below 0.13 m.
The difference in gear performance cannot be attributed to mass alone.

## Flight

[Control edges](cases.txt) apply after the indicated number of 60 Hz
steps. Start on the runway at rest. Toggle Stability, select full power
(`Z`), hold pitch up (`S`) from 460 to 490 and reduce to 22% at 570.
A dash releases the stick. Clearance first exceeded 0.10 m at tick 509,
83.41 m/s horizontal speed and runway X = 145.88 m. The east end is
X = 240 m. Retract at 650. The wheels reached stowed at 794.

Hold right roll (`E`) from 880 to 910, then left roll (`Q`) from 1140
to 1174. Bank reached 15.50° right. Ground track went from +0.76° to
−5.62° relative to east. Deploy at 1200 and pitch down (`W`) from 1300
to 1368. All legs were down at 1344. Clearance peaked at 47.13 m.
The common saved approach at tick 1750 had 34.49 m clearance and
81.73 m/s horizontal speed. Each route reached this point independently
with byte-identical suspended state.

- **Gentle** held 22% until full power at 2070, returned to 22% at 2160,
  cut power (`X`) at 2360 and held S from 2470 to 2484.
- **Hard** cut at 1750 and left the stick neutral. This changes speed,
  attitude, contact site and the order of wheel contacts together.
- **Early** used the gentle throttle schedule and held S from 2460 to
  2474. This tests flare timing with the same power and pitch duration.

[Last completed tick before first wheel contact](states.csv) and
[first published impacts](touches.csv) are in separate time frames.
Velocity is ground-relative. Positive vertical speed means climbing.
The ground rises under the aircraft, so a climbing center of mass can
still have a closing wheel. Closure is the game event's normal speed
at the contact.

| Approach | Landing kg | Horizontal / vertical m/s | Pitch / bank | First leg and tick | Closure m/s | First airframe impact |
|---|---:|---:|---:|---|---:|---|
| Gentle | 14,448.40 | 79.81 / +2.44 | 15.73° / +0.81° | Right main 2548 | 0.876 | None reported |
| Hard | 14,463.94 | 69.69 / −5.30 | 2.78° / +1.91° | Nose 2125 | 8.419 | None reported |
| Early | 14,448.40 | 78.29 / +2.35 | 18.21° / +0.62° | Right main 2557 | 0.990 | Spear 2558 at 1.971 m/s |

[Results](results.csv) include the entire rollout. Distance sums horizontal
mass-center movement in Earth-fixed X/Z from the first impact tick to
the first stopped tick, including subsequent bounces. All three first
contacts occurred more than 2 km beyond the paved end.

| Approach | Stop tick | Rollout m | Peak g | Peak crew strain | Peak joint damage | Peak part impact |
|---|---:|---:|---:|---:|---:|---:|
| Gentle | 3455 | 606.14 | 4.31 | 0.00252 | 0 | 0 |
| Hard | 2965 | 473.30 | 15.16 | 0.32021 | 14.61% | 16% |
| Early | 3455 | 587.45 | 4.04 | 0.00216 | 0 | 36% |

The gentle run peaked at 97.78% of first yield on tick 2989 during
rollout. The hard run damaged the nose leg and its fitting at 2125.
The left main hit at 2127 and the right at 2128, with peak load
2.66 times first yield. [Affected connections](checks.txt) include
the wing and tail structure. The early flare damaged only the engine,
slot 5, on tick 2558. It is a tail strike and cannot serve as a clean
gear landing. Crew strain returned to zero on every route. No pilot
blacked out. There was no jam, failure, fracture, part loss or heat
damage. These trajectories show a narrow operating margin for this
airframe. They establish neither a rated sink limit nor a contact defect.

## Measurement and reproduction

[trial.rs](trial.rs) samples every published tick. [check.py](check.py)
checks the outcomes and selects the compact tables. Joint and impact
peaks can miss substep maxima. Ground events use the public feedback
stream, which coalesces nearby events and has reporting thresholds
(impact closure above 0.25 m/s and impulse above 0.5 N·s, slide speed
above 0.12 m/s). An unreported brush cannot be excluded. Wheel code
807 is shared. Identify the leg by projecting the Earth-carried event
mark onto the axes at tick end. A position about 8 m forward indicates
the nose, about 3 m right indicates the right main. These offsets
include motion within the tick. Engine code is 767. X and Z use the
Earth-fixed runway frame. The stopped track has no directional meaning.

Run in a clean shell from the checkout root on the project Mac with
cached dependencies. The script assembles only the engine inputs and
the offline example in a private directory. The executable is pinned
under the shared Cargo lock. Allow room for a 239 MiB source copy plus
the executable, shared compiler output and traces.

```sh
bash benchmarks/spaceplane/heavy-flight/reproduce.sh
```

The three KMR replays matched every published event and the final
suspended state. Each restored tick-1750 session also reached the live
final snapshot byte for byte. A separate run using the integration
owner's pinned `full-load_ladder-test` at the same checkpoint, with
`LADDER_CASES` set to this [file](cases.txt) and the example copied to
`examples/kite.craft` in the private source tree, generated identical KMR
bytes for all three cases. Two complete trial exports matched byte for
byte on Apple silicon. The exact text commands and aircraft are the
portable inputs. No recording model or stock example changed.
