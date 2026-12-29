# A local terrain bound for gentle Moon contact

`20-lunar-local` · Offline trial on `750d4828` with the [plan](plan.md)
frozen in `224295c3` before measuring. The dry capsule and tank approach
at 0.5 m/s. **Both field crossings fit inside 35 µs in the nominal
cases. Neither establishes the required 1 µs bracket.** At 20 reads
both remain unresolved. The analytical footprint also costs work beyond
the counted field calls. Keep this experiment offline.

Signed clearance is positive outside. Times start after the original four
placement corrections. Prefixes cover all three solids, including the
interiors of their faces and their sides, under the [stated assumptions](bounds.md).
The upper endpoint is a measured negative sample. It need not be the
first point to touch. Intervals below round outwards.

| Approach | Earlier moving patch zero, µs | Independent physical zero, µs | New field bracket, µs | Tank witness at upper end | Field gap there | Patch minimum then |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Landing | 1985.60–2001.61 | 368.93–374.94 | 340.53–375.00 | rim 151.875° | −1.53 µm | +0.8124 mm |
| Slide | 1993.75–2009.76 | 8608.36–8612.57 | 8579.26–8613.29 | rim 274.21875° | −1.50 µm | −3.3438 mm |

The landing witness precedes the accepted response at 1993.603 µs.
On the slide the accepted response at 2001.759 µs has already changed
velocity. **The later slide crossing is counterfactual**, continuing the
untouched start without impulse. The roughly 61 ms crossing of the
already responding slide answers a different question. The original
[free-hi and recovery clocks](../crossing/clocks.csv) remain separate.
No change to placement, step order, terrain, tolerances, contact response,
guided mission, orbital motion, recording, build or package.

The local field brackets distinguish both directions of the [old conflict](../crossing/conflict.csv).
On the landing, 1.0–1.8 ms already has an interior point at most
−0.2845 mm in the field while the patch is at least +0.0948 mm clear.
On the slide, 2.6–3.0 ms has the entire craft at least +2.0000 mm clear
of the field while one point is at most −0.2974 mm on the patch.
Waiting for the field on the slide thus violates the separate 0.18 mm
patch limit. A field detector alone cannot reconcile the two criteria.
The patch is evaluated only in the audit.

## What the budgets buy

Each entry below charges one source pass plus every uncached reader
call. The pass evaluates the height at the centre analytically and bounds
all contributing bands, so reserving a slot also keeps total height
evaluations inside the frozen cap. **A slot is not a cost equivalence.**

| Case | At 20 | At 320 | At 5120, total used | Clear through, µs (down) | Witness by, µs (up) | Width, µs (up) |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| Landing | open | open | 370 | 340.53 | 375.00 | 34.47 |
| Chart +11.25° | open | open | 358 | 340.53 | 375.00 | 34.47 |
| Tilt +0.1 mrad | open | open | 428 | 376.55 | 416.02 | 39.47 |
| Tilt −0.1 mrad | open | open | 354 | 281.85 | 316.41 | 34.55 |
| Slide | open | bracket | 236 | 8579.26 | 8613.29 | 34.02 |
| Chart +11.25° | open | bracket | 246 | 8579.26 | 8613.29 | 34.02 |
| Tilt +0.1 mrad | open | bracket | 236 | 8462.74 | 8496.10 | 33.35 |
| Tilt −0.1 mrad | open | bracket | 236 | 8695.79 | 8730.47 | 34.68 |
| Slide separating at 0.25 m/s | open | clear | 40 | 12000 | — | — |

The [cold runs](results.csv) show the first failure at 20. Both nominal
starts use 18 slots to initialize and both have zero excluded prefix at
exhaustion. The landing at 320 excludes through 275.28 µs with a negative
witness at 375 µs, leaving 99.72 µs open. In the larger run it takes
57 radial and 48 angular splits, 109 peak queued cells, 60 attempted
bisections and 369 reader calls. The slide takes 29 radial and 31 angular
splits, 49 peak cells, 48 attempted bisections and 235 calls. No temporal
subdivision was needed with the signed acceleration bound. The estimate
of the winning sector changes with tilt, including 326.25° on the
positive landing tilt. The two capsule solids pass the whole-disk test
in every lunar run. A single moving patch measurement uses five calls.
Even ignoring source work these nominal searches cost about 74 and 47
such measurements. This is query accounting, with no runtime timings.

The [earlier search](../refine/results.csv) left the landing open at
81,920 reads and bracketed the slide at 25,710. Its 2033.203 µs landing
sample was only an upper witness. The [fixed layouts](layouts.csv)
repeat the older 25- and 49-site bisections and prefix checks, 700 and
1372 reads each. The shifted 16/8/1 layout misses at least 151.71 µs of
the slide, with an estimated 155.91 µs delay. The shifted doubled
layout on landing has no established miss. A measured miss differs
from the width of a bracket. The detector returns no single event time.

[Endpoint checks](comparison.csv) use the [held full-solid brackets](../crossing/brackets.csv)
and repeat the independent tilted or separating covers. All eight
crossing intervals overlap their references. Two tilted slides have a
negative witness inside the reference interval. On the nominal landing
and slide, the new prefixes end 28.39 and 29.10 µs before the reference
lower endpoints. The upper witnesses follow the reference upper endpoints
by 0.069 and 0.716 µs. Those differences alone cannot verify first contact
to 1 µs. All eight pass the spatial part of [T02](../../../../design/validation.md#t02--intercept-and-fast-motion)
conditionally. Across their entire brackets the minimum gap lies between
−25.83 and +19.18 µm. The lower bound charges the certified frontier
0.53 times the local slope times the span plus 1 µm. The upper bound
follows one material witness between endpoints with the older 114 m/s²
absolute chord allowance plus 1 µm. A separate nine-band cover also
passes −1 mm. The dense rim values in the CSV are finite witnesses.

[Flat controls](flat.csv) use the same three stacked profiles. Exact
level metadata gives a clear separating case and a clear 20 µm grazing
miss in six calls each. A straight approach brackets 2 ms in 18 calls.
Known rest and exact tangency stop at the numerical floor, as does the
shallow dip despite a negative witness at 3 ms. Unmarked rest and the
unmarked 10 µm near-level miss are unsupported. Supplying the latter's
known affine slope separately resolves it in 34 reads. Neither unsupported
case counts as clear. The tests switch the first-arriving solid, then
tie two pads, reverse both orders and exhaust every smaller budget.

## Reproduce

From the repository root, Python 3.15.2 here, standard library only.
The unit checks use the committed evidence and terrain files.

```sh
P=benchmarks/encounters/lunar/local
python3 -B "$P/test_local.py" -v
```

The full check needs the earlier retained readers and raw evidence.
Use fresh private output directories. No compilation or timed run.

```sh
A=/private/tmp/astral-11-strike-audit-745014cf-155/target/strike-audit
B=/private/tmp/astral-23-strike-integration-745014cf-7a4/target/strike-integration/bed
L=/private/tmp/astral-20-lunar-support-04ffed92-155/target/lunar
T=target/local
python3 -B "$P/run.py" "$A" "$B" "$L" "$T/check"
REVERSE_SOLIDS=1 python3 -B "$P/run.py" "$A" "$B" "$L" "$T/reverse-check"
for f in "$T/check"/*.csv; do cmp "$f" "$T/reverse-check/${f##*/}" || exit 1; done
for f in "$P"/*.csv; do cmp "$f" "$T/check/${f##*/}" || exit 1; done
```

[run.py](run.py) checks the [source and data hashes](inputs.sha256),
then [authenticates](../crossing/identity.csv) the launch pins, original
four placement iterations, retained binaries, natural observer replay,
both clocks, paths and 124 serialized states. It compares the original
[placements](../crossing/placement.csv) and [arrival checks](../crossing/compare.csv)
byte for byte. Only the launch rows feed the unforced trajectory.
All eleven CSVs matched across the two solid orders in
`target/local/{verified,reverified}` under
`/private/tmp/astral-20-lunar-local-750d4828-08b`. The raw directories
also retain full covers, observer exports and logs. Seven unit checks
passed. Python memory figures depend on the interpreter.
