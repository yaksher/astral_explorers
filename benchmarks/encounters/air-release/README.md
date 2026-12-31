# Cold engine integration on Apple silicon

[23-air-check](../../../tracker/23.md#airbreather-recordings-and-checkpoints)
started from the published [gear build](../gear/README.md). The first
25 changes and the new formats produced `281eab45`, models 463/464.
**Two required tests and ten optional flight cases failed on the original
inputs.** The rows in this directory preserve that run, including its
early stops. They are the controls for subsequent decisions.

See [the integrated release](integrated/README.md) for the retimed
Spear tests, hinge correction and original controls run again.

## Original flights

Check the [file hashes](inputs.sha256) in a checkout of `281eab45`. Use
the shared [Cargo target](../../../AGENTS.md#share-cargo-build-artifacts)
and lock. Capture the path Cargo prints for the test executable and copy
it to the test directory while the lock is held. The ladder reads craft
from its working directory. Set `ASTRAL_STOCK_PARTS` to the absolute path
of that checkout's `content/parts.toml`. Use the matching working directory
and catalogue for the comparison executable at `c2b07ca5` too.

```sh
shasum -a 256 -c "$REPORT/inputs.sha256"
unset LADDER_CASES
LADDER_OUT="$OUT/cases" "$LADDER" --ignored --nocapture --test-threads=1
LADDER_CASES="$PWD/benchmarks/spaceplane/load-ladder/approaches.txt" \
  LADDER_OUT="$OUT/approaches" "$LADDER" --ignored --nocapture --test-threads=1
LADDER_CASES="$REPORT/extra.txt" LADDER_OUT="$OUT/extra" "$LADDER" --ignored --nocapture --test-threads=1
LADDER_CASES="$REPORT/shared.txt" LADDER_OUT="$OUT/shared" "$LADDER" --ignored --nocapture --test-threads=1
python3 -B "$REPORT/compare.py"
```

Run each command separately. `REPORT` is this directory, `LADDER` the
pinned test executable and `OUT` a fresh absolute directory for each
revision. The first and last runs exit 101 on both builds. Each
recording reproduced the event stream and suspended state before the
flight assertions ran. The [offline check](compare.py) reads the checked-in
tables. The local original run in `wt-3284b0a0-2b4/dist/23-air-check`
includes the scripts `ladder` and `shared.py`, both executables' hashes in
`logs/shared.out`, the original cases, sensor rows, recordings and failures.

[Results](ladder.csv) cover all 51 flights, ten separate approach
commands and [three controls](extra.txt). For each flight stopped early
by either version we reran both to the earlier tick, ignoring commands
after the last shared interval. [All 37 pairs](shared.csv) used
[these prefixes](shared.txt). We omitted only the independent sweep
markers from the main trajectories. Guards requiring later events are
expected to fail on truncated runs. [Forks](axes.csv) are from the full
test and retain their original inputs. Compare against the
[gear rows](../gear/ladder.csv) and [gear forks](../gear/axes.csv).

| Original cases flagged at the end | Observed with the cold engines |
| --- | --- |
| wren-mild, dove-mild, spear-mild, heavy-mild | No qualified returning wheel event. Wren peaked at 0.089 m clearance and the other three at 0.001 m. All four came to rest undamaged. Dove here is the aileron example. |
| spear-turn | Peaked at 14.99 m, struck terrain at tick 1,120 at 21.61 m/s and lost part 6 at 1,122. Gear was still flying clean at 506 m at that tick. |
| heavy-turn | First damage at 679, crash at 755. The gear reference was airborne at 195 m at the same tick. |
| fast-neutral, fast-fine, fast-roll, fast-pull | All crashed on tick 1,109 before the 1,200 input. All other fast and pull runs shared that stop. The planned high-speed loads were never reached. |

The heavier forks at 750 inherited damage from 679 and the W pulse
produced the wrong pitch sign. All 40 fork results changed relative to
gear. The short and long mixed Spear runs also changed. The standard
airframe lost part 7 at 636 instead of 634. At 634, gear had already
lost the wing. At 788, gear's heavier example had also lost a wing.
The new heavier example kept all parts to 870 but accumulated 13.7%
damage. Only the 65% fill attempt reached tick 1,200, at just 1.59 m
clearance with damage. Both extensions of the pull at 80% crashed.
The approach rows record observations even when the run crashes. The
Caravan cutoff at 2,270 reached rest with damage instead of crashing at
2,896. The 2,310 cutoff crashed at 2,981 after the old loss at 2,889.
The two sets of results agree for the 5,400-tick Saturn launch.

### Heavy mild load

The rule counts tick endpoints with positive cabin strain. A separate
observer collected [internal measurements](strain.csv) without changing
either tape. Compare the [gear observations](../gear/strain.csv).

| Run | Positive endpoints | Internal peak | Cumulative dose | Max g inside a tick | Structural damage | Impact damage |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Gear | 2 | 0.000161026 | 0.000265125 | 7.6912 | 0 | 0 |
| Cold engines | 0 | 5.38237e-9 | 5.38237e-9 | 5.5227 | 0 | 0 |

On gear the one-endpoint limit failed. Here a short excursion ended
before the tick boundary. With no returning wheel contact this is a
different load case. The lower count gives no evidence of a safer
landing. The maximum over **tick endpoints** in the flight table for
the new run was 2.4801 g. The observer also captured a short strain
excursion in the uncorrected comparison.

### Fixed and speed-triggered Spear departures

The original stock test held S from 187 to 252. At 336 there was
insufficient clearance for its 20 m assertion. Continuing the original
gear commands at 336 and 504 left just 4.233 m altitude at 660. With
the wheels left up it crashed at 1,109. The weighted skin fixture
`1ffc817b` was still on the ground at tick 600 and 200.67 m/s. Its
required assertion failed before the mixed input. The full desktop
harness passed 928 tests. The library passed 1,409 and failed the stock
gear test. The weighted fixture is an additional integration test.

The separate speed and pitch exercise waited for 95 m/s horizontal and
released at 11° nose up, ticks 250 and 313. Both branches started
neutral before the first gear command, which requires over 30 m
clearance. At 90 s the stowed and deployed runs reached Mach 2.066 and
1.417. All seven example tests including the ignored runs passed.
The [later fixed controls](../../../tracker/31.md#spear-rotation-after-turbine-startup)
hold the stick two ticks longer and command retraction on tick 399.
