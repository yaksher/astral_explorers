# Aircraft loads in headless flight

`31-load-ladder` exercises [four editable aircraft at five weights](cases.txt) and the
stock Saturn V through the [recorded pilot session](../../../tests/load_ladder.rs).
Every flight starts at rest on the runway or pad. No velocity, attitude,
damage or height is assigned by the test.

## Reproduce

On the project Mac, from the checkout root, use a new output path for
each version. Pin the executable under the [shared build lock](../../../AGENTS.md)
and release the lock before the flights. No desktop features, saves, GPU or network
are needed.

```sh
set -eu
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR LADDER_CASES
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export run="$PWD/dist/31-load-ladder/reproduction"
mkdir -p "$(dirname "$run")"
mkdir "$run" || exit 1
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export HOME="$run/home" TMPDIR="$run/scratch" XDG_DATA_HOME="$run/data"
export XDG_CACHE_HOME="$run/data" XDG_CONFIG_HOME="$run/data"
mkdir "$HOME" "$TMPDIR" "$XDG_DATA_HOME"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" sh -ec '
  touch -c build.rs src/lib.rs src/main.rs tests/load_ladder.rs
  RUSTC_WRAPPER= cargo test --frozen --no-run --profile play --no-default-features \
    --test load_ladder --message-format=json > "$run/build.json"
  bin=$(python3 -B -c "import json, sys
print(next(r[\"executable\"] for r in map(json.loads, sys.stdin)
           if r.get(\"executable\") and r[\"target\"][\"name\"] == \"load_ladder\"))" < "$run/build.json")
  case "$bin" in "$CARGO_TARGET_DIR"/play/*) cp "$bin" "$run/ladder" ;; *) exit 1 ;; esac
' || exit 1
failed=0
LADDER_OUT="$run/flights" "$run/ladder" --ignored --nocapture --test-threads=1 || failed=1
LADDER_CASES="$PWD/benchmarks/spaceplane/load-ladder/approaches.txt" \
  LADDER_OUT="$run/approaches" "$run/ladder" --ignored --nocapture --test-threads=1 || failed=1
test "$failed" = 0
```

`LADDER_OUT` collects one KMR per case and control fork plus
`cases.txt`, `results.csv` and `axes.csv`.
Omit it for a check without exports. The archived baseline is from game
`e786fb05`, stock model 457. To compare a new physics model, run the
same text commands on that version. Each build records and replays its
own inputs. Compare the tables by case and key. The 51 main runs, 40
control forks and 10 supplemental runs produced identical files in a
second pass. Six supplemental runs stop at specified ticks for comparison.

## Controls and measurements

Each line in [cases.txt](cases.txt) gives the case name, design, final
tick and control changes. Tick 0 means before the first step. Tick 187
means after 187 completed steps at 60 Hz. Commands on one boundary run
left to right.

- `Z` gives full throttle, `X` cuts power and a percentage sets the throttle
  directly. `stage` ignites the guided rocket.
- `S/W` pitch up/down, `D/A` yaw right/left, `E/Q` roll right/left. A new
  combination replaces all held stick directions. `-` releases them.
  The `f` suffix uses the game's one-eighth steering for pitch and yaw.
- `stability` toggles between Stability and Inertial. `gear`
  toggles the Spear's three retractable wheels. Other planes have fixed
  wheels. This build has no separate flap command.
- `sonic-N` changes the Spear's wing-station tank, editor index 3, from
  26% to N% fuel. Each design must survive encode and decode before launch.
- `sweep` forks the live session at that boundary for a neutral reference,
  both signs of all three axes and the combined S+D+E command. Each fork
  lasts 12 ticks. [Rates](axes.csv) are differences from the neutral
  fork at its endpoint, in rad/s. The body components are y, −z and x
  for roll, yaw and pitch.

[Flight results](results.csv) sample the active craft after each game
tick. The first crash or part loss ends the case. Peak yield utilization is
`stress.utilization` relative to first yield. Peak damage is the largest
reported `stress.damage` on retained joints. Both can miss internal
maxima between published states. Impact damage is the worst percentage
on an active part. Missing part IDs are original physical pad ordinals.
Fractures and failures count distinct feedback event IDs. Each replay
checks the ordered events observed across ticks and the entire final
suspended snapshot, byte for byte.

The touchdown column records the first published ground impact after
clearance exceeds 0.10 m. Closing speed is the contact's normal speed.
For the five mild hops the first part to touch must be stock
`CaravanGear` or `SwiftGear`.
The paved flag uses its position and event time. The two X coordinates
are Earth-fixed, positive east, with the runway end at +240 m. Stop tick
is the first `Landed` status. A zero tick means no such observation. A
plane can skid and break up before a qualifying touchdown is observed,
as in `fill-100`. Banked ticks
count absolute bank from 5° through 35° above 1 m and faster than 10 m/s
horizontally. Track is measured from local east using ground-relative
velocity. It has no useful meaning at rest.

## Baseline observations

Five departures used full power at rest, then reduced throttle before
or during the turn. Both Spear variants retracted the wheels, banked under manual
control, used fine pitch corrections and deployed the wheels again.
The Caravan uses movable tail panels without wing ailerons. All five
responded in the expected direction to each isolated pitch, yaw and
roll input. Combining the inputs can change the sign of a rate. For
example, the stock Spear initially rolled opposite to its isolated
E response when S, D and E were held together.

| Design | Wet kg | Peak bank | Final track change | Peak load as % of yield | Mild wheel closure | Stop past strip |
|---|---:|---:|---:|---:|---:|---:|
| Wren Trainer | 826 | 19.5° | −41.8° | 5.4% | 0.68 m/s | 93 m |
| Caravan Pusher | 2,465 | 8.7° | −26.7° | 27.3% | 0.81 m/s | 200 m |
| Dove Jet Roll | 4,985 | 12.3° | −11.1° | 56.2% | 0.71 m/s | 587 m |
| Spear Mach 2 | 5,050 | 28.6° | −8.0° | 73.8% | 1.21 m/s | 779 m |
| Spear, 65% | 6,747 | 25.4° | −8.0° | 78.5% | 1.07 m/s | 1,035 m |

Bank, track and yield come from the turn flights. The last two columns
come from separate short hops with first contact on the pavement. Each
hop reached just 0.11–0.39 m clearance. All five stopped beyond the
east end at runway X=240 m with zero joint, impact and heat damage.
The two Spear hops registered one tick each of crew strain, 0.000049
and 0.000131. Both returned to zero on the next tick. The HUD load and
the crew's local acceleration measure different motion.

The first loaded Spear hop (`heavy-uncorrected`) failed the zero-damage
check. It registered 3.2998053700 × 10⁻⁷ joint damage at tick 361.
Printing six decimal places concealed it. The corrected `heavy-mild`
run adds six ticks of fine pitch-up starting at 348. Closure fell from
1.1096 to 1.0711 m/s. Peak HUD load rose from 3.16 to 3.71 g.

The harder returns use later power cuts or longer rotation inputs.
The Wren reached 46 m, hit a wheel at 15.46 m/s normal speed, peaked at
70.2 g and lost no whole part. Its `Landed` status hides a failed part,
100% peak impact damage and 7.8% peak joint damage. At the other end
of the ladder the 65% Spear reached 3.37 m and returned at 4.25 m/s
normal speed with 21.2% joint damage. The cases vary trajectory,
geometry and inertia together. They cannot isolate a mass effect.

Holding all three axes at full deflection for up to two seconds during
the climb left both propeller aircraft intact. The Dove first registered
slight damage 112 ticks into the command. The normal and loaded Spears
each lost a wing, 34 and 38 ticks into the command. All five aircraft
had completed the shorter 12-tick combination without damage.

### Separating ground strikes from airborne overload

**Same controls, increasing fuel.** With the gear down and S held from
tick 275 to 365, the 65%, 70% and 75% Spear loads remained intact
through tick 1200. At 80% (7,399 kg) the aircraft rose only a few metres,
touched down beyond the strip at tick 434 and shed a wheel at tick 1108
(pad ordinal 13). Damage first registered on a retained joint at tick 845.
An extra ten ticks of pitch kept the parts attached. The wheels still
touched down at tick 616 at 3.49 m/s and joint damage reached 3.45%.
With twenty extra ticks,
`rotate-20` cleared the ground and climbed to 135 m without damage.
This is a limit of one departure procedure. A different rotation cue
is enough to move the result.

**Same airframe, increasing pitch duration.** At tick 1200 the stock
Spear was 581 m clear, at 393.58 m/s, Mach 1.168 and 87.23 kPa dynamic
pressure. The pilot held full S for 1–12 ticks, returning to neutral
after each pulse on a fresh flight. Three ticks or fewer produced no
damage. Four ticks produced 1.04% peak joint damage. Ten ticks reached
97.69% and retained the wing. Eleven ticks caused a wing to detach
at tick 1218 (pad ordinal 6), seven ticks after release. No ground strike intervened.
The sustained full pitch, opposite pitch, mixed command and yaw cases
also lost parts. Neutral, fine pitch and roll remained intact. This
brackets the onset for one altitude, speed, balance and control mode.

The guided Saturn V reached 18.8 km clearance after 90 s, with peak
dynamic pressure 31.43 kPa and 38.0% of yield. This checks powered
ascent through the pressure peak. Staging and the rest of the lunar
mission remain separate regressions.

### Higher approaches and crew strain

The [supplemental commands](approaches.txt) bring the Wren down from
53.54 m. At tick 1200 reduce power to 42%, then cut it at 2010. The
first wheel contact came at 0.75 m/s on unpaved ground at X=916 m.
The Wren stopped at X=1,079 m without damage or crew strain.

Three Caravan flights reached 97.98 m. Each reduced power to 46% at tick
1200. The only change was when the pilot cut the engine. The [approach
results](approaches.csv) include two equal-duration comparisons. All
three touched down on unpaved ground at tick 2287 near X=1,130 m, then
became airborne again. Through tick 2884 all three had just three ticks
of positive crew strain. Tick 2896 was their last common full tick.

| Cut tick | Wheel closure | Next peak height | Peak strain through 2884 | Peak through 2896 | Next major impact |
|---:|---:|---:|---:|---:|---|
| 2250 | 1.659 m/s | 32.24 m | 0.001524 | 0.746910 | Cabin at 17.06 m/s on tick 2885 |
| 2270 | 1.605 m/s | 33.95 m | 0.001301 | 0.001301 | Cabin at 17.66 m/s on tick 2897 |
| 2310 | 1.612 m/s | 42.77 m | 0.001845 | 0.001845 | Wing at 22.04 m/s on tick 2900 |

- At cutoff 2250 the cabin reached 95% impact damage. Subsequent wheel
  strikes at ticks 2895 and 2902 and an engine strike at 2905 preceded
  peak strain of 0.964210 at 2908. The engine failed at 2916. The
  airframe stayed together and reached `Landed` with 513 ticks of
  positive strain over the run.
- At cutoff 2270 the plane was still 3.20 m clear at tick 2885. Its
  only [crew command cabin](../../../examples/caravan-pusher.craft) failed
  at the next strike. `Crashed` ended sampling at 48.26896 s, about
  2.3 ms into tick 2897. No part separated. The record is **censored
  at cabin failure**. Its small peak strain comes from the initial wheel
  touch. There is no post-crash observation of the load on the pilot.
- At cutoff 2310 the engine still had power at first contact. The next
  strike broke off a wing, pad ordinal 4. The retained aircraft still
  held the cabin and reported `Flying`. Sampling is **censored at the
  first fracture**. Zero active impact damage at that instant excludes
  the failed wing. Neither comparison shows a pilot moving to another
  branch or establishes that a more severe strike is safer.

[Impact samples](impact-samples.csv) preserve the first wheel contact,
peak HUD load, peak positive strain, failures and selected comparison
ticks from the per-tick traces. The 18 corresponding recordings matched
the test exports byte for byte. At each published tick the observer read
`Flight::time`, `altitude()`, `vertical_speed()`, `load_g`, `crew_strain()`,
the maximum active `impact_damage()`, `parts_lost` and `status`. It read
part kinds and normal closing speeds from the impact events. Vertical
speed after contact can already be positive. HUD load is a vehicle
measurement. Crew strain integrates the cabin response, and the table
does not sample the internal cabin acceleration directly.

## Checking another build

Keep the original edges for the first comparison. After wheel, thrust
or airframe changes, check all five short-hop cutoffs, both Spear
rotation and gear cues, the loaded 75–80% transition and the 3/4 and
10/11 tick pitch pairs again. Recheck both throttle settings on the
higher approaches and locate the last common full tick before comparing
crew strain. In particular, the Caravan's first mild contact is within
a metre of the end and the heavy Spear hop clears
the 0.10 m observation threshold by less than a centimetre. A change
of contact location or a missed hop should stay visible in the first
comparison.

On a mild hop, the stock check allows one tick of positive strain,
with zero strain at the end. A change from one tick to two trips the
check even if the peak falls. Compare both `max_crew` and `exposed_ticks`
before interpreting such a change. The exposure count measures how
long the meter remains above zero, including recovery.

Set `LADDER_CASES` to a separate copy of the text schedule to try revised
inputs or a subset without rebuilding. Preserve the case names for
matching checks and use a fresh output directory. The harness saves the
exact command list beside the recordings. Cases ending in `-turn` and
`-mild`, each signed sweep, the guided launch and the high-speed neutral,
fine-pitch, roll and full-pull controls have outcome checks. Other
extreme cases and the supplemental approaches preserve observations for
comparison and always require a matching replay. The full-pull control
must fracture above the ground.
The test makes no claim about a safe aircraft rating, a full runway
traffic pattern, or physical calibration against measured aircraft.
