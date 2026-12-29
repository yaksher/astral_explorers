# Can gentle Moon contact be located within one microsecond?

`20-lunar-precision` · Offline on `c246d020`, with the [design frozen](plan.md)
in `d8bc4297`. **Yes for the mathematical incoming trajectory in these eight
cases. The executable result remains unresolved.** The landing bracket
shrinks from 34.461 µs to 945 ns and the slide from 34.014 µs to 947 ns.
The new queries use integer interval arithmetic throughout. They are
more work than ordinary field samples. No speed or deployment claim.

The [stored launch numbers](../support/launch.csv) after all four
corrections define the inputs. Zero time is placement. The unforced
coast includes gravity and Moon rotation. The nominal landing is still
incoming when it crosses. The slide already responds at 2001.759 µs
in the game, so its 8610 µs field crossing requires continuing the
original incoming motion without impulse. The [original free-hi and
tick clocks](../crossing/clocks.csv) stay separate. No new response,
seating, solver, mission, model, saved state, build or orbital change.

## Independent checks

The two middle time columns are the ends of a clear prefix and a
witnessed negative sample, in integer ns. Positive radial gap means
clear. Every row passes the 1000 ns time gate. The last column bounds
the minimum signed field gap throughout the bracket, in **nm**,
rounded outwards. Each independently passes the 1 mm spatial gate.

| Case | Slots | Prefix | Witness | Width | All-solid floor at prefix ≥ nm | Witness gap ≤ nm | Spatial enclosure, nm |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Landing | 457 | 371043 | 371988 | 945 | 87.25 | −22.20 | [−858, 451] |
| Chart +11.25° | 397 | 371043 | 371988 | 945 | 87.25 | −22.20 | [−858, 451] |
| Tilt +0.1 mrad | 464 | 410237 | 411212 | 975 | 12.39 | −20.95 | [−963, 468] |
| Tilt −0.1 mrad | 426 | 309612 | 310551 | 939 | 22.61 | −9.36 | [−917, 461] |
| Slide | 252 | 8609755 | 8610702 | 947 | 81.49 | −14.99 | [−866, 532] |
| Chart +11.25° | 299 | 8609755 | 8610702 | 947 | 81.49 | −14.99 | [−866, 532] |
| Tilt +0.1 mrad | 253 | 8493282 | 8494264 | 982 | 116.44 | −17.15 | [−866, 550] |
| Tilt −0.1 mrad | 270 | 8726230 | 8727142 | 912 | 38.79 | −13.11 | [−874, 514] |

The [audit](audit.csv) starts over at each reported frontier with a
different angular grid, subdivision rule, derivative stencil and
coarser derivative limits. It uses the same interval height and motion
primitives. It verifies the full swept prefix by monotonicity, then
reevaluates the upper site. The [earlier intervals](../local/comparison.csv)
overlap all eight. Their nominal reference widths of 6000 and 4200 ns
alone could not establish the tighter result. The [proof and conditions](proof.md)
apply only to these stored states, profiles, smooth terrain and 12 ms
motion. This addresses the two gates from [T02](../../../../design/validation.md#t02--intercept-and-fast-motion)
on those inputs. It does not verify a game event or all of T02.

**First executable obstruction.** Keep the old ±1 µm numerical allowance
for the retained reader and game. On the nominal upper sites the reader
gives −22.39 and −14.99 nm, both indeterminate under that allowance.
At 0.5 m/s just one 1 µm margin takes 2 µs. Two independent endpoint
margins need more than 2 µm of observed gap change. Even the conservative
1 m/s closing bound permits only 1 µm of mathematical travel in 1 µs.
The current independent allowances cannot guarantee opposite signs
over this span. That does not demonstrate an actual event-time error.
No bound on accumulated game frame conversions, library rounding and
step error at arbitrary new contact times was obtained. The retained
[accepted-arrival comparisons](../crossing/compare.csv) at two epochs
cannot replace one.

**The old 0.18 mm patch conflict persists.** At the two upper epochs the
reconstructed moving patch minima are about +0.81392 and −3.34248 mm.
The independent [conflict windows](../crossing/conflict.csv) already
show field penetration beyond 0.18 mm with the entire patch clear on
landing, and the opposite on the slide. The candidate never combines
or queries the patch. Temporal precision cannot resolve this disagreement.

## Work and first failures

* [Cold tiers](results.csv) are 20, 320 and 5120. At 20 every lunar run
  remains open. The 12 ms negatives give upper witnesses only. At 320
  the four slide crossings and the separating slide resolve. All four
  landings remain open, with spans of 43,398–166,056 ns. Their spatial
  enclosures pass 1 mm at that tier. At 5120 all eight crossings resolve.
  The separating case excludes the full 12 ms in 34 slots using a
  positive launch cover and increasing gap. Zero prefix in that case's
  audit denotes the pose checked, not the detector's excluded time.
* Each cold run charges one [local source](../local/bands.csv) pass,
  six directed probe reads and one per unique directed material query.
  The source pass reads 52 header bytes, 16 DEM posts, and 76 or 171
  hashed sites/posts respectively. Initializing the exact stencil reads
  16 posts again. The landing then uses 450 material calls, the slide
  245. Including probes they evaluate 32,832 and 18,096 point hashes.
  These include cell unions. The prior [local control](../local/) used
  370 and 236 slots with ordinary reader calls and a 40 µs stopping
  rule. The detector here retains 259/145 material positions, 83/49
  chart angles and 70/54 epoch transforms, with 174/92 peak cells in
  the nominal searches. Each interval has two arbitrary-precision
  integer endpoints. Each query propagates all stages, without replacing
  any read by a cheaper binary64 witness.
* The separate nominal audit costs 802/270 slots including its own
  setup, 13 probes and 788/256 material reads. A further derivative
  recheck hashes 76/171 sites and posts. Each crossing row also makes
  632 retained-reader calls for comparison, including two five-read
  patch constructions. No audit input is available to the search.
* [Synthetic controls](planes.csv) use the three stacked profiles and
  exact affine metadata when supplied. The known 2 ms approach
  brackets in 504 ns with 36 evaluations. The known near-level 10 µm
  miss and separating case clear in 17 and 15. Known rest remains open
  at the spatial floor. Unmarked flat and near-flat surfaces are
  rejected. The 20 µm grazing miss, exact tangency and shallow 10 µm
  dip are outside the monotone domain, so all three remain unresolved,
  including the real crossing at 6−√10 ms. No coverage credit for them.
  Two disjoint pads test a later change of winner, an exact tie, both
  orders and every smaller budget. The search keeps tied cells until
  excluded and reports a witness, without asserting its uniqueness.

The initial slide pilot stopped at a procedural seam after 18 slots.
Explicit interval union across every possible adjacent cell resolved it.
The first exact-plane run retained a sector's old temporal lower bound
even after witness bisection had exhausted spatial refinement. A sector
at the spatial floor now refreshes only for a strictly earlier target.
The lunar search and audit CSVs stayed byte-identical through this change.

## Reproduce

Python 3.15.2, standard library, from the repository root. Tests use
committed inputs only. The full [replay](replay.py) needs the retained
observer, field reader and source manifests. Use fresh output names.

```sh
P=benchmarks/encounters/lunar/precision
python3 -B "$P/test_precision.py" -v
A=/private/tmp/astral-11-strike-audit-745014cf-155/target/strike-audit
B=/private/tmp/astral-23-strike-integration-745014cf-7a4/target/strike-integration/bed
L=/private/tmp/astral-20-lunar-support-04ffed92-155/target/lunar
T=target/precision
python3 -B "$P/replay.py" "$A" "$B" "$L" "$T/check"
REVERSE_SOLIDS=1 python3 -B "$P/replay.py" "$A" "$B" "$L" "$T/reverse-check"
for f in "$T/check"/*.csv; do cmp "$f" "$T/reverse-check/${f##*/}" || exit 1; done
for f in "$P"/*.csv; do cmp "$f" "$T/check/${f##*/}" || exit 1; done
```

Seven tests passed. All six CSVs and the detector log matched for both
solid orders. The [input hashes](inputs.sha256), [prior pins](../local/inputs.sha256)
and [original launch checks](../crossing/identity.csv) are checked before
comparisons, including all four corrections and byte replay of 124 states.
The private `/private/tmp/astral-20-lunar-precision-c246d020-08b/target/precision`
retains `verified`, `reverified`, the earlier seam pilot and `edge`
source, `union`, `checked`, `bounds`, `final`, `reverse`, pre-refresh
source, placement checks, logs and original exports. About 21 MiB total.
