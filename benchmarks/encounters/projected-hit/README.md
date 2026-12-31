# A fresh projected hit on a shortened step

**20-projected-hit** · **The ground correction created the deep pair
overlap before the solver accepted the motion.** The pair row still
said zero penetration when the velocity solver used it. Refreshing the
row there would be too late to prevent the overlap.

This is sequence 20 of request 58 in the [rejected private
guard](../span-guard/README.md) at `cf83fe46`, with guard activation
at 0.9819117016021458 s on the independent parked 500 m/s replay.
The game sources came from `83a422ca`, matching the dry terrain and
EVA build at `c522446d` (model 459). The request-58 history belongs
to that particular shortened trial. The stock 500 m/s run has a
different trajectory. The only stock example below is request 53.
No new solver rule, activation, tolerance, version or time measurement.

## Where the two trajectories diverged

The incoming state at **0.9855505960771068 s** was the exact committed
end of sequence 19. Body 27 had cleared 29 by at least 44.358 mm.
The full 173.611111 µs proposal moved 27 by 1.151806 m during ground
response. The moving-pair curve included this motion in its endpoint
fit. It predicted a new hit 6.785652648 µs after the start.

[Predicted and replayed poses](results/paths.csv) give the following
bounds. The half-time trial and the trial ending at the hit both
started from that same committed world. The free pose is immediately
before the last ground solve on each body. Sequence 20 had one
substep on each body. Positive clearance and depth entries in this
table are conservative bounds on their respective sides of contact.

| Horizon | Pair::at prediction | Shortened free motion | After ground, before swap |
|---|---|---|---|
| Half the hit time | ≥22.179 mm clear | ≥44.404 mm clear | 1.088581–1.092488 m deep |
| Hit time | 0 depth, plane gap about 0.5 nm | ≥44.449 mm clear | 1.088539–1.092448 m deep |
| Entire proposal | 1.086471–1.090484 m deep | ≥46.702 mm clear | 1.086471–1.090484 m deep |

At the hit the predicted and actual relative centres differed by
1.106403 m. The two cylinder axes differed from the predictions in
norm by less than 8.2e−9. The large error came from translation.
`Pair::at` expresses the two poses relative to the first centre. The
record preserves that frame, both deformed solids, and both absolute
replay poses. All independent bounds include the solid offsets.

[Ground records](results/ground.csv) show why shortening the interval
was ineffective. In `Hull::solve_from` a negative tangent gap proposes
a position. A separating point with zero push does not make contact.
Only a touching result applies that position. The one floor point on
27 changed from separating to load bearing. Body 29 did not move in
its ground solve. Exactly twelve extra advances from the sequence-20
start include half time, the hit itself and ten bisections.

| Probe | Elapsed µs | Floor opening speed in m/s | Normal impulse in N s | Applied translation in m |
|---|---:|---:|---:|---:|
| p11 | 1.742799 | +1.139814e−7 | 0 | 0 |
| p12 | 1.746113 | −1.124174e−7 | 0.000889 | 1.151410 |
| p1, half | 3.392826 | −0.000112632 | 0.890431 | 1.151414 |
| p2, hit | 6.785653 | −0.000344464 | 2.723215 | 1.151422 |

The two proposals at p11 and p12 differed by less than 5 nm. The
`vn > 1e-7` separating test and the zero-push check gave different
decisions across 3.3134 ns of requested duration. This brackets the
change in replay outcome. It is not a measured physical pair arrival
at that time. The recorded prior last push was at 0.9502729891884009 s.
Onset and last push both became 0.985557381729755 s in the actual
replay. Body 27 moved by (0.104761, 1.143051, 0.090733) m from free
to applied position. The resultant ground impulse was 2.986238 N s.
Across that solve the pair's rotating-frame kinetic energy changed by
−117.525 J and its effective potential by **+262,328.036 J**. That
position change and the measured impulse must be accounted separately.

### Terrain and other bodies

Both the incoming unfiltered TER7 journal and the chosen high-energy
view were stable across the shift. The full journal contained 389 edits,
the selected view 43 impact bowls. The exported 389 file matches the
original guard activation journal byte for byte. Pending marks existed
through both sequences. The enclosing call committed 389 → 401 at
0.988710377008638 s, after this event. For the stock control, the early
commit at 0.8887103770086376 s took 338 → 348. The 348 journal with
37 selected impact bowls persisted through the hit, then reached 352
and 353 at later interruptions. [Journal fingerprints](results/journals.csv)
cover the retained views and commits.

There was **existing terrain burial**, despite clearance between the
tanks. At the free hit pose a wall sample of 27 lay 3.478 m below the
full surface and 3.460 m below the selected one. After ground it still
lay 2.341 and 2.327 m below the respective surfaces. The sampled
minima cover both rings and seven intermediate circles with 64 azimuths
each. The check independently evaluates the recorded material arms on
the two rotating journals and verifies the exact ordered impact subset.
A buried sample proves intersection. These samples do not establish
the deepest point or the earlier origin of the burial.

[Checks along the applied translation](results/shift.csv) identify
29 as the only other body crossed by 27. The initial separating plane
rules out a crossing in the first 44.449 mm of that straight shift.
The final inscribed overlap proves penetration after at most 62.883 mm.
These distances bound the transition along a position correction,
without assigning it a physical velocity. The other 120 active solids
on 29 bodies all clear that displacement using enclosing spheres or a
separating plane with more margin than the entire shift. The check
holds those neighbours at the replayed endpoint and uses the observed
unchanged ground orientation. It does not certify unobserved free
motion between distinct integrations.

### What was refreshed

[Constraint and position passes](results/rows.csv) start with a
projected hit at zero penetration. The independent copy ending at the
hit, the actual shortened trial before the swap, and the accepted
world have the same digest `f59aa4cea5ed0030`. The pair is already
deeply overlapped at each one.

1. `Constraint::reached` keeps the row because the shapes overlap by
   1.092447517 m on the original normal. It is a retention check.
2. `Constraint::prepare` moves the two lever arms to a common point.
   The normal and zero depth survive. The prepared row is opening at
   12.520 m/s. A separate static query on the accepted shapes gives
   1.092447373 m depth and an opening speed of 14.898 m/s at its own
   arms. The diagnostic query was never supplied to the solver.
3. Pair impulse and loss are zero. With zero stored depth, the
   position solve returns early. The cut still has the accepted
   digest. No stale impulse created this overlap.
4. The **next** uniform hit, sequence 21, renews the depth at
   1.092071391 m, 27.142611 µs later. This is a new row. Again the
   velocity impulse is zero. Position correction moves 27 by 95.791 mm
   and 29 by 4.209 mm. About 992.071 mm remains. The translation-only
   solver's row multiplier is not a physical impulse.

### Controls and intervention boundary

* **Disappearing hit, sequence 19.** A separate 173.611111 µs
  proposal predicted zero depth at 6.771770 µs. On replay the
  floor point opened at 0.000119200 m/s. The 1.151406 m proposed
  ground correction was discarded. `reached` dropped the row at
  44.358 mm clearance. The cut digest `5662eb2ae949795d` matches
  the next start.
* **Shallow stock correction, request 53 sequence 2.** This is
  advance 4078 in `a3dbd209`. At the 1.768253 ms hit the free
  solids were at least 21.253 mm apart. Ground moved 27 by 26.985 mm
  with 288.825 N s normal impulse. The measured depth was 2.021 mm,
  closing speed 90.484 m/s on the recentered row. The pair applied
  899,191.625 N s and lost 44.254 MJ. The simultaneous floor row
  in the pair solve paid zero. This genuine arrival also had a
  zero-depth cast. Discarding every projected hit would lose it.

The smallest supported **check** is at the shortened trial before
`Workspace::forward` swaps it into the world. Validate the actual
ground displacement against neighbours, including clearance along
that displacement and the remaining overlap. A vanished hit must
still be discarded and a shallow closing hit retained. Replacing
the stored depth only after the swap cannot protect accepted motion.
A further halving can land on the same discontinuity. This study
does not establish a way to spend the remaining ground correction
while guaranteeing progress. No retry or response change is proposed
for deployment.

## Verification and replay

Run the archived checks without compiling the game. They use the
existing `73b15770` geometry and terrain code with pinned hashes and
the `a3dbd209` stock reference from the local Git history. The 96-sided
inscribed hull gives positive lower bounds, with 192 sides for the
shallow control. The upper bounds use exact circular support in a
tested direction. Negative upper bounds certify projected clearance.
Rows labelled `p2` are independent copies of the actual shortened
hit. The verifier requires identical substeps, poses, neighbours and
digests there.

```sh
tool=benchmarks/encounters/projected-hit
python3 -B "$tool/verify.py"
python3 -B "$tool/test_trace.py"
```

[Portable records](results/records.json.gz) contain the trace and all
eight journals. The field definitions are in `verify.py`. Ground
history follows each cloned hull through parallel evaluation.
`proposal`, `short`, `accepted`, `wear`, `separate` and `cut` are distinct
stages. `p1` through `p12` are unpublished probes. Negative infinity
means no recorded push or onset. Signed openings are positive when
separating. Energies use the Earth rotating frame with gravitational
potential referenced to the surface and the centrifugal term included.
The independent potential check allows 0.02 J for radial rounding on
the heavy tank. This is an arithmetic comparison only.

To regenerate on the project Mac, use an unused folder name in place
of `repeat`. The private builder hooks the existing span-guard archive
before its locked build and pin. Run only the stock prefix through 53
and the rejected trial through 58. The full original prefix comparison
uses this worktree's retained `dist/20-span-guard/audit`.

```sh
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
tool=benchmarks/encounters/projected-hit
python3 -B "$tool/trace.py" build repeat
python3 -B "$tool/trace.py" run repeat
python3 -B "$tool/export.py" repeat
python3 -B "$tool/verify.py" repeat
for f in records.json.gz journals.csv ground.csv paths.csv rows.csv shift.csv; do
    cmp "$tool/results/$f" "dist/20-projected-hit/repeat/$f" || exit 1
done
```

All eight launches matched the original available CSV and journal
prefixes. One and four workers gave identical new records, including
after restoring suspended snapshots before requests 53 or 58. The
stock trace is also the exact prefix of the rejected trial trace.
Raw exports, compiler records, sources' hashes and private test pin
`47300e11` remain under `dist/20-projected-hit/raw`. The build emitted
a visibility warning on the private observer's predictor and an
existing deprecation warning in the game. No game sources were edited.
