# Loaded Kite after the steady-power and cutoff hinge change

The [previous controls](../revised.txt) still land the unchanged 14,526.9 kg
Kite on the final air propulsion checkpoint. **The landing now incurs
0.02043% joint damage during rollout.** Advancing only the flare by two
ticks avoided damage on the same ground. All landings were beyond the
paved strip.

## Two builds with the same recording format

The earlier [check](../README.md) used `281eab455b4d7a83822b51fb85ede5012cae47a7`.
The final runtime is `ef21a49a8f51f9d3f4b03acd3db73134aa58fbb4`. Both used
model 463 with stock catalog CRC `1788ed30`. All three original recordings
and the revised recordings truncated at 3455 and 3464 match byte for byte
between builds. They encode inputs and horizons. A matching recording
alone cannot establish agreement about flight state.

- **Original routes.** The three [schedules](../../heavy-flight/cases.txt)
  produce the same [ladder rows](../original-ladder.csv) on both builds.
  All hit the Needle nose at tick 1502, closing at 30.905 m/s. The
  active craft loses IDs 1–15 including the pilot slot. Slot 1 had been
  occupied with no blackout through 1501. No wheel or engine contact,
  stop or tick-1750 branch is reached. The detached pilot's fate is unknown.
- **Revised route.** [Session snapshots](snapshots.csv) agree at 1200,
  1750, cutoff 2360 and the 2460 pitch-up command. They differ at 2461,
  the first step on that command. The original crash also matches at
  1502. The snapshots use the same replay boundary after commands, with
  the display state excluded. At [the first changed tick](first.csv)
  the throttle is zero and pitch changes from 2.91865° to 2.91756°.
  [Hinge angle](hinges.txt) in slot 6 is 2.01721° instead of 2.01816°.
- **Touch and rollout.** The first right main impact stayed on tick
  2515. Closure rose from 1.4038 to 1.4101 m/s. Peak joint utilization
  changed from 0.92845 at 2794 to 1.14464 at 2960. The first joint damage
  appeared at the left main fitting (3–13) at 2960, after a
  [left wheel impact](contacts.csv) at 2959 with 2.117 m/s closure.
  Peak crew strain increased from 0.00480 to 0.00654.
  At both [earlier cutoffs](horizons.csv) status was still `Flying`.
  Continuing on neutral sticks reached `Landed` at 3466, two ticks later
  than before.

## Limited flare margin

[Six additional runs](nearby.csv) moved both ends of the 14-tick S
command by one, two or three ticks each way. They retained the old
pitch-down and power schedule and ran to 3600. Both one-tick changes
and every delay caused some joint damage. Starting two or three ticks
earlier avoided damage. The closest [clean variant](flare.txt) uses
2458–2472, a 33 ms advance at 60 Hz. First wheel closure was 1.3584 m/s
at 2516. It stopped at 3466 with peak utilization 0.96663. The seven
outcomes do not define a general sink-rate or timing limit.

Both clean schedules were independently replayed through their actual
stops, including [the three-tick advance](flare3.txt). On all three
[detailed landings](landings.csv) the pilot stayed conscious in slot 1.
Only wheel contacts were reported. No jam, part impact damage, heat
damage or part loss was observed. Rollout uses the Earth-fixed X/Z
mass-center path from first wheel impact through the first stopped tick.

| Flare ticks | First wheel tick | Closure m/s | Joint damage | Stop tick | Rollout m | Published events |
|---|---:|---:|---:|---:|---:|---:|
| 2460–2474 unchanged | 2515 | 1.4101 | 0.02043% | 3466 | 664.19 | 255 |
| 2458–2472 | 2516 | 1.3584 | 0 | 3466 | 658.03 | 275 |
| 2457–2471 | 2516 | 1.3359 | 0 | 3462 | 655.66 | 280 |

## Checks

[verify.py](verify.py) compares each original trace and the revised
route with the retained export from `2cf658da`. [snapshots.rs](snapshots.rs)
adds read-only replay sampling to the previous observer. It validates
round trips of both suspended states. The two release programs also played
the same KMRs into isolated offscreen saves. The comparison checks the
KMS checksum and compares the embedded KSS bytes. The tick comparison
uses the displayed precision of the trace, with exact state comparisons
only at the sampled snapshots. As before, the event stream can omit
low-energy contacts or combine nearby cues.

All six [event replays and restores](checks.txt) matched the final live
suspended state byte for byte. The three crashes restored from tick 1200.
All three landings restored independently from 1200 and 1750. The original
three crash traces and contact streams also match the preceding build
at every sampled tick. Its revised landing had 254 events and stopped
after 661.73 m. Both the extra event and the change in stop are preserved.

### Repeat with the retained pins

On the project Mac, start at the worktree root. Supply absolute paths
to the earlier [export](../README.md#verification) and the four programs
in the order given below. The release programs are the unsigned executable
pins. [SHA-256 values](pins.txt) list these four in order followed by
the stock catalog. The script runs no compiler. It needs Metal to render
the offscreen saves and writes into a fresh directory under
`dist/31-kite-final`.

```sh
air="$PWD/../wt-3284b0a0-2b4/dist"
export OLD="$PWD/dist/31-kite-engine"
export LADDER="$air/23-air-final/pin/full-load_ladder-test"
export OBSERVER="$PWD/dist/31-kite-final/kite-final"
export PREVIOUS_APP="$air/23-air-check/pin/release-astral-explorers"
export FINAL_APP="$air/23-air-final/pin/release-astral-explorers"
bash benchmarks/spaceplane/kite-engine/final/repeat.sh
```

The single observer used the verified final release library
`7b56ab0f1f7c940cc84abc1ce99abcc4d2f4b01cb5202c61ce39afc86d9633cd`.
Its source, SHA-256
`88a7a0cdad7fc0449f49fddd7333666187a1581ec65f9e557e0437081bfacb4f`,
concatenates [trial.rs](../../heavy-flight/trial.rs) up to but excluding
`fn main()`, [observe.rs](../observe.rs) with that entry point renamed
`observe`, then [snapshots.rs](snapshots.rs). The release link used
Rust 2024, optimization, ThinLTO and one codegen unit. A fresh run of
the script reproduced the [trace hashes](traces.txt), every exported
table, the full recordings and all 14 offscreen save files. The initial
sandboxed 1502 capture wrote the save but lacked Metal. Repeating it
with Metal produced the same save bytes and a complete image.
