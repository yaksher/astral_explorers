# Runway hinge sampling during engine spool

**22-ramp-hinge** · Private study of `281eab455b4d7a83822b51fb85ede5012cae47a7`
(models 463/464). [candidate.patch](candidate.patch) contains the two-file
proposal and one regression. SHA-256
`9a6b65530fd8532c8ecba893ca2d24a6a8e9506c7dbf0350f10143f79ee4caa8`.
This evidence commit leaves the game unchanged.

## What reaches the aircraft

The accepted aerodynamic load jumps when the difference between the mean
drive and its target crosses `1e-10` in `craft/routing.rs`. On the rising
side, `Flight` discards the trial and repeats it at the ground deadline.
On the steady side, `rotation.rs` samples the elevator at the full control
interval and `panels.rs` applies that load through the shorter cast. Both
paths commit only the hinge travel possible during the accepted interval.

Start with Spear at tick 187 after stability hold and full throttle from
rest. Airspeed is 65.255994 m/s. Raise the clone 0.5 m to avoid an earlier
tyre hit, zero the hinges, disable assistance and request full pitch.
Seed only the engine response with `Routing::rotate`. The cases below use
initial drive gaps of 0.99 and 1.02 times 10⁻¹⁰. The probe checks the real
flag. Slot 9 targets +13.90488°. A 1/60 s command is pending and the first
accepted span is 1/120 s.

| First accepted span | Original below | Original above | Patched below | Patched above |
|---|---:|---:|---:|---:|
| Sample / commit, degrees | 6 / 3 | 3 / 3 | 3 / 3 | 3 / 3 |
| Aero Y, N | −3746.68 | −3621.67 | −3621.67 | −3621.67 |
| Aero Z, N | −2464.96 | −346.32 | −346.32 | −346.32 |
| Aero pitch moment, N m | 12897.23 | 5639.25 | 5639.25 | 5639.25 |
| Angular rate X after integration, rad/s | +0.000287135 | −0.000180961 | −0.000180961 | −0.000180961 |
| Full tick final rate X, rad/s | +0.000667002 | +0.000199025 | +0.000199025 | +0.000199025 |
| Full tick final pitch, degrees | 0.883388 | 0.883053 | 0.883053 | 0.883053 |

Each first accepted span has 157136.2522 N thrust, −7024.1014 N m drive
moment, zero wheel torque and 0.03796040273 kg liquid fuel consumed at the
precision shown. The 7257.98 N m jump reverses the first pitch rate. Its
source is the control sampling interval. With an explicit split at 1/120 s,
the original below case differs from the single tick by 0.0034950084 m/s,
0.00046797686 rad/s and 4.44×10⁻¹⁰ kg. With the patch, all three differences
round to zero at 12 decimal places for steady, below, above and cold starts.
Restoring the starting flight reproduces velocity, angular rate and mass
exactly. The cold first accept produces 621.91 N and consumes 0.150239 g.
Discarded previews have zero spend and unchanged hinge and drive state.
The probe checks each debit against rate × elapsed time, the summed debit
against tank loss and the shaft state against exponential evolution.

## Scope and cost

The proposed `Control.hinge_interval` starts at the current actuator interval.
For a non-ramping atmospheric sample with panels and an installed airbreather
in the current group, bound it by the same `Sweep::limit` before panel loads.
This bound uses the presence of torque. Its value can be zero here.
Motor, gimbal, SAS and wheel command intervals keep their original inputs.
Ramping retries already have the shorter interval. Preserving a full tick
for the hinges on retries instead shifted the split discrepancy to cold
starts in the pilot, so that option was discarded.

| Control | Observation |
|---|---|
| Original runway height, seeded near steady | First pitch moment falls from 12897.86 to 5639.53 N m. |
| Mixed steer (0.85, 0.4, 0.3) | Axes stay (0.85, 0.3, −0.4). The selected slot 8 sample changes from −6° to −3°. Moment falls from 12281.62 to 4575.62 N m. |
| Active gear jack seeded at half free speed | The first accepted span is 1/480 s. Both sides commit 0.75°. The below sample changes from 6° to 0.75° and moment from 12897.23 to −967.60 N m. |
| Small target, 12 km altitude control | 0.695244° target is reached unchanged. Separately, at 12 km the full 1/60 s is accepted on both sides with 6° sampled and committed. |
| Hot throttle cut, final fuel | Cutoff gives zero thrust and flow with decaying drive and a 3° sample. A separate 6 ms exhaustion commits 2.16° and spends 0.02733149 kg once, then zero. Restoration repeats it. |
| Rocket, HF120 without panels, unpowered capsule, retained winged hull after jet separation | No added bound calls. Serialized one-tick flight states match byte for byte. |

Count calls without timing. The eligible steady runway tick adds two
`Sweep::limit` calls to the existing two, with no extra terrain height reads.
The above case stays at four calls including retries. At +1 km the bound
adds one `elevation_gap` query to the existing one. At +12 km it adds one
limit call and no height query. No extra propagation or actuator solve
is introduced.

This limits the preview to a **known ground deadline**. Later thermal,
panel-step, structural or tyre cuts can still accept less on a frozen
trajectory. At rest the first tyre cast accepted only 0.469 ns with
0.000000169° of hinge travel despite the 3° preview. Pitch moment there was
zero and the idle tick ended identically. No new isolated thermal or panel
cut was measured here. The existing spool interruption checks were rerun.

## Real Spear departures

Use stability hold and full throttle from tick 0. During the actual pitch
edges at ticks 187 and 250 the engine is still ramping, with drive 0.948607
and 0.981094. The first previews are discarded. Both versions sample and
commit +2.92653° and +2.88675°, respectively, starting at −0.07347° and
−0.11325°. Applied pitch moments are 5450.63 and 11434.02 N m. Two seconds
after pitch onset, the 187–252 and 250–313 controls reach the same
pitch/altitude in both versions (4.2392°/1.281 m and 22.4333°/13.515 m).

The longer checks use the stock `sonic-jet.craft` and the weighted variant
defined in [probe.rs](probe.rs). Clean retracts once. Cycle extends again.
Compare pose, velocity, rate, mass, charge, drive, gear, status and part loss
at every tick, then compare the complete serialized flight at the end.

| Pitch on/off, gear ticks | End tick | Stock | Weighted |
|---|---:|---|---|
| 187/252, 336 and 504 | 660 | Identical, 4.233 m | Identical, 0.035 m |
| 187/252, 336 | Up to 1350 | Identical crash at 1109 | First difference at 545. Crash at 1278 originally and 1305 patched. |
| 250/315, 399 and 567 | 711 | Identical, 210.252 m | Identical, 172.090 m |
| 250/315, 399 | 711 | Identical, 212.137 m | Identical, 173.790 m |

The differing weighted clean flight is nearly on the ground at tick 600
(0.208 vs 0.379 mm). Both have zero liquid fuel, 4119.479036 kg total
mass and 0.537164 drive at that tick. The patch does not rescue that
departure. No airframe, gear or control schedule was tuned.

## Reproduce on the project Mac

Start at the worktree root with a fresh job directory. The preparation
script extracts only the required headless files from the named commit
and verifies the part catalogue and load-ladder test hashes. The build
script serializes the forced rebuild and pins the exact test executable
under the shared target lock. Keep output names unique.

```sh
set -eu
p=benchmarks/spaceplane/ramp-hinge
d="$PWD/dist/22-ramp-hinge"
sh "$p/prepare.sh"
TMPDIR="$d/scratch" python3 -B "$p/instrument.py"
sh "$p/build.sh" repro-hinge
(
  cd "$d/work"
  export HOME="$d/home" XDG_DATA_HOME="$d/xdg" TMPDIR="$d/scratch"
  export ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
  "$d/repro-hinge" --nocapture --test-threads=1 ramp_hinge_
)
```

Mode 0 uses the release algorithm and mode 2 enables the candidate.
`ROW` records accepted and discarded trials in the order printed by
`trace`. `BOUNDS` counts ordinary limit calls and height queries, then the
additional hinge limit calls and height queries. `SPLIT` reports velocity,
rate and mass differences. `FLIGHT` includes the first changed tick and
serialized equality.

For an independent uninstrumented run use a fresh preparation. Replace
the instrumentation command with
`git apply --directory=dist/22-ramp-hinge/work "$p/candidate.patch"`,
build as `repro-candidate` and run that pin in the same private environment
with filter `spool_runway_hinges` or without a filter for the whole library.

All four diagnostic tests passed. The uninstrumented candidate passed the
new regression and 54 focused checks. The full headless library had 1410
passes, 112 ignored and one failure. The existing Spear wheel-fold check
at `src/wheel_fold.rs:283` expects altitude above 20 m. It failed at the
same assertion with the candidate disabled. Release verification remains
with the air integration owner.
