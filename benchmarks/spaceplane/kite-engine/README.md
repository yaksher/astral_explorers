# Loaded Kite with the new Spear response

**All three old schedules crash nose first on tick 1502.** A separate
flight with two earlier control changes lands the same 14,526.9 kg aircraft
without damage. It stops on rising ground east of the runway.

This check uses air propulsion checkpoint
`281eab455b4d7a83822b51fb85ede5012cae47a7`, ordinary model 463, and the
[Kite](../heavy-flight/kite.craft) and [original inputs](../heavy-flight/cases.txt)
from `1916d0fa`. The matched catalog has CRC `1788ed30`. The 3,005.77 kg
fuel load, 16 parts, three Condor legs and single pilot were unchanged.
The trial started from rest on the standard Earth runway. All commands
apply after the indicated number of 60 Hz steps. No state was forced.

## Where the old inputs fail

The [model 461 samples](prefix461.csv) come from the earlier
[Condor check](../heavy-flight/README.md) on `c2b07ca5`. The
[model 463 samples](selected463.csv) show the shared original trace as
`gentle`. All three original traces match at every tick through the crash.
The response column is the normalized spool state for the Spear in slot 5.
It can remain positive after a fuel cutoff. It does not measure thrust.

| Completed tick | Command in effect | Spool 463 | Airspeed 461 → 463 m/s | Pitch 461 → 463 |
|---:|---|---:|---:|---:|
| 1 | 100% | 0.01575 | 0.242 → 0.163 | 1.65° → 1.65° |
| 60 | 100% | 0.61418 | 10.78 → 3.71 | 1.66° → 1.66° |
| 460 | 100%, before pitch up | 0.99933 | 76.87 → 67.30 | 1.66° → 1.66° |
| 570 | 100% | 0.99988 | 89.40 → 82.32 | 12.72° → 7.12° |
| 571 | 22% | 0.99126 | 89.35 → 82.44 | 12.65° → 7.08° |
| 628 | 22% | 0.62940 | 87.50 → 87.52 | 8.14° → 3.68° |
| 1300 | 22%, before pitch down | 0.22023 | 85.11 → 90.82 | 7.30° → 6.42° |
| 1368 | 22%, last tick of pitch down | 0.22011 | 83.88 → 89.42 | 2.65° → −3.66° |
| 1501 | 22%, neutral stick | 0.22003 | 82.66 → 90.22 | 4.32° → −23.15° |

The first differing response is already visible at tick 1 under the same
full throttle command. Horizontal speed was 0.00145 m/s on 463 versus
0.18342 m/s on 461. Pitch up from 460 to 490 now cleared 0.10 m at
tick 540 instead of 509, still on the strip at X = 106.40 m. After the
22% command at 570, the new airspeed first overtook the old at 628.
Gear stowed at 794. The bank reached 15.22° at 918. By 1200 ground
track had turned from approximately east to −6.06° relative to east.
The legs finished deploying at 1344.

At the start of the old pitch-down command at 1300 the aircraft was
5.72 m/s faster through the air with 6.23 m less clearance. Pitch crossed
below zero at 1357. By 1501 the center of mass was descending at 29.33 m/s
with just 0.055 m clearance. Slot 1 remained occupied with no blackout or
prior damage. These fixed inputs encountered a different flight path.
This comparison does not isolate the individual engine changes.

The [first impact](touches.csv) was the Needle nose (768) at 25.01844 s,
X = 1562.38 m on unpaved terrain, closing at 30.905 m/s. The same tick
recorded 100% nose impact damage, failure and fracture. Only ID 0
remained on the active craft. IDs 1–15, including the pilot's slot, were
missing. The trace cannot establish the detached pilot's fate.
The [ladder's peak airspeed](original-ladder.csv) of 122.47 m/s is for
the 138.45 kg remnant after separation. There was no reported wheel
or engine contact, stopped state or tick-1750 fork. Consequently the
three failures are one shared approach loss. They provide no new
gentle-versus-hard landing comparison.

## One viable control sequence

Only after recording all three failures, the [revised schedule](revised.txt)
changed two edges of the old `early` route. Release pitch down at **1346**
instead of 1368. Keep full power at 2070 and return to 22% at **2130**
instead of 2160. Keep cutoff at 2360 and pitch up from 2460 to 2474.
The first changed sample was 1347. By 1501 the revised aircraft had
39.52 m clearance and +2.80° pitch. It reached tick 1750 at 85.47 m/s
horizontal speed with 32.15 m clearance.

At 2514 the aircraft weighed 14,448.90 kg. Horizontal and vertical
speeds were 82.63 and +2.82 m/s, pitch 11.91°, bank +0.65°. The ground
rises faster than the wheels. The right main touched at 2515
(41.90888 s, X = 3006.83 m) at 1.404 m/s normal closure. First published
left and nose impacts followed at 2525 and 2668. All used Condor code
807. No reported engine or other airframe strike, part loss, joint,
impact or heat damage, gear jam or blackout occurred. The pilot stayed
in slot 1. Peak load was 4.44 g, peak crew strain 0.00480 and peak
joint utilization 92.84% of first yield during rollout.

At the [old cutoff](revised-ladder.csv) of 3455 it was still `Flying`
at 0.01267 m/s horizontal. Continuing with neutral controls produced
the [first Landed state](full-ladder.csv) at **3464** (57.73 s),
X = 3669.29 m. The [rollout](comparison.csv) measured 661.73 m along
the Earth-fixed X/Z mass-center trace from first wheel contact through
stop, including bounces. This is a single off-strip recovery. Neither
a paved return nor a general landing envelope was established.

## Verification

The integration owner's `full-load_ladder-test` and a separate
[observer](observe.rs) based on the original [trial](../heavy-flight/trial.rs)
produced identical KMR bytes for every original, the revised cutoff
and the extended stop. Only the last run extends the ladder horizon.
The observer continues beyond a historical cutoff when needed, bounded
by another 3600 steps. The [checks](checks.txt) include exact replay
of every published event and the final suspended state, plus matching
final snapshots after restore from tick 1200 for all four flights and
1750 for the revised flight. A second export with the same pins matched
all [trace and recording hashes](sha256.txt). No recording or simulator
code was changed.

The [reducer](reduce.py) uses published ticks and event times. Blank
fields in the comparison mean no event observed or no historical
counterpart. The ladder uses zero for absent stop and joint damage
ticks. It tracks part impact separately. Shared wheel IDs are classified
by the projected contact offset as in the earlier check. Substep peaks
and contacts below the feedback thresholds can go unreported.

From the checkout root on the project Mac with cached dependencies,
run the following to rebuild both headless programs under the common
Cargo lock and repeat the checks in a fresh directory.

```sh
bash benchmarks/spaceplane/kite-engine/reproduce.sh
```

For the tested no-build path, set `LADDER_PIN` and `KITE_PIN` to
absolute paths for the original harness and diagnostic. The script checks
both executable hashes. It assembles the matched private launch tree,
omitting unused renderer textures. It leaves recordings and full traces in
the printed directory under `dist/31-kite-engine`. The old reproducer
remains independent. To verify the 461 extract after running that earlier
reproducer, supply its `flight/ticks.csv` as the optional third argument
to `python3 -B benchmarks/spaceplane/kite-engine/reduce.py RUN NEW_TABLES`
and compare `NEW_TABLES/prefix461.csv` with the file here.
