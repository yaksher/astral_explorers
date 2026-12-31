# A single closing point on flush T-22 caps

**20-rim-extreme · Offline only.** One ordinary solve at the fastest
closing material point passed all 140 selected histories on
`f34db77ec63fcea617abd1d968f1c1e148b600e1`. All 180 subsequent casts
cleared. The largest bound in either direction was **30.372 µm** over
an accepted arc and **30.342 µm** at publication. For the actual finite
cylinders the tighter bounds were **0.030271 µm** over an arc and **zero**
at every exported pose. The preserved controls still fail in two places.
This result applies only to the fresh, isolated pair below. The game,
models, recordings, contact tolerances and event rules are unchanged.

## What changed in the experiment

[Prepare](prepare.sh) reuses the [four-point experiment](../cap-patch/README.md)
from `5df28bab`. Its [observer](../cap-patch/observe.py) archives the exact
game inputs and inserts a gate in the private copy of `Workspace::propagate`.
The [test-only change](probe.patch) adds a third arm alongside stock and
the rejected patch. All 288 earlier reference histories reproduce, with
additional tensor columns.

Two full 2,250 kg T-22s (`KSP7 0 Ba`) start 1.7000000476837158 m apart
along X in Earth orbit, in formation with SAS off. Only this undamaged,
unpowered, free, rigid pair at time zero in `Phase::Free` is eligible.
It has no ground, warp, other bodies, prior load, support, deformation
or reservation. Charge a static cast and require an actual zero-time hit,
zero penetration, a coaxial disk with zero gap and tilt, coincident seed
and cap centres, and centre opening ≥ −0.025 m/s. No positive gap is bridged.

For opening positive, unit normal **n** from A to B and radius R = 0.625 m,
the normal speed at transverse displacement **r** is
`vcentre + g·r`, where `g = n × (ωB − ωA)`. The minimum is
`vcentre − R |g|` at `r = −R g / |g|`. Require the minimum and an
independent `View::surface` evaluation there to be below −10⁻¹² m/s
regardless of step length. This includes the 0.02 rad/s case.

The point must lie on both material disks. A 10⁻¹⁴ m radius check covers
roundoff in normalization. The fixture checks both argument orders.
The live pair keeps canonical IDs. Preserve both slots and features,
normal and local arms through the unchanged `resolve(world, 0., false)`.
Enter `Phase::Supported` once and cast the full positive remainder. No
loaded point is rotated or replaced. No new retry or fallback is added.

## Matched results

Each arm has 140 target histories. Either body spins in either sense
about Z, (Y+Z)/√2, (3Y+4Z)/5 or (3X+4Z)/5 at 1 rad/s, or about Z at
0.02 rad/s. The fourth direction includes axial spin. Each gets four
fresh requests, splits at 250 µs before both longer endpoints and a
pilot `Run::tick` at 1/60 s. Count a failed history if any call fails.
Strict misses include all excursions above 50 µm in the exported doubles.
The last column flags sensitivity to rounding without changing that test.

| Arm | Before correction >120 µm | Published >50 µm | Of those, within 10 pm |
|---|---:|---:|---:|
| Stock | 104 | 112 | 48 |
| Four arms | 52 | 36 | 32 |
| One rim point | 0 | 0 | 0 |

[The reducer](check.py) uses the [finite rim witness and chord bounds](../cap-patch/README.md#independent-depth-check)
in both directions. A ball at a real rim point gives a lower bound at
each commit. Either face plane gives a separating translation, so the
smaller of the two upper bounds encloses the finite depth. Every accepted
arc starts with exactly symmetric tensors. Precess each axis about its
exported angular momentum at `|L| / Itransverse` and check the actual end
axis and unchanged momentum. Use subintervals ≤100 µs with the same
`16 h²/8 + 10⁻⁵ dt²/8 + 10⁻⁸` metre remainder for curvature, tides and
numerics in this orbit. The two finite estimates agree within 3.34 × 10⁻¹⁶ m
at the recorded poses. Separately test **each** directed plane on the
selected arm. One plane alone can overstate penetration outside a finite
disk. For instance 12 mixed four-arm histories exceed 120 µm on one
plane while finite depth stays below it.

Direct requests below use µm. The first three columns after time give
material lower bounds rounded down. The last two are upper bounds rounded
up over all five selected turns.

| Span | Stock 1 rad/s transverse | Four arms aligned | Four arms diagonal | Single point, either plane | Single point, finite |
|---|---:|---:|---:|---:|---:|
| 100 µs | 62.495 | 0.897 | 12.721 | 0.032 | 0.031 |
| 250 µs | 156.223 | 2.240 | 31.798 | 0.031 | 0.024 |
| 5.843 ms | 3,637.344 | 49.026 | 737.279 | 3.746 | 0.030 |
| 1/60 s | 10,298.131 | 121.328 | 2,070.334 | 30.372 | 0.031 |

### Impulse and loss

The body tensor is diagonal (761.6015928983693, 439.453125,
761.6015928983693) kg·m² at the strike. For this equal pair the
transverse friction terms cancel from relative normal speed. With no
rebound the expected normal impulse is
`−vmin / (2 / mass + 2 R² / Itransverse)`. The measured values agree
within 6.40 × 10⁻¹⁰ N·s. Friction opposes slip before and after the
solve and saturates the 0.45 cone.

| Spin | Opening before → minimum after (m/s) | Normal / tangential (N·s) | Row loss (J) | Starts per history |
|---|---:|---:|---:|---:|
| Transverse, all three directions | −0.625 → +1.864 × 10⁻¹² | 326.423993 / 146.890797 | 196.805821 | 1 |
| Mixed | −0.5 → +9.714 × 10⁻¹⁵ | 261.139194 / 117.512637 | 134.949022 | 1 |
| Slow | −0.0125 → −1.324 × 10⁻¹² | 6.528480 / 2.937816 | 0.078722 | 0 |

All 28 slow histories retain the small negative minimum shown above.
All clear the required −10⁻⁸ m/s check. The recomputed extremum moves
at most 7.86 × 10⁻¹⁷ m. The 112 starts above 0.25 m/s each include the
one impulse and loss. Slow pushes have real dissipation without a
collision report. Four-arm minima after the first solve are −0.008989,
−0.127238, −0.125959 and −0.007191 m/s for aligned, diagonal, oblique
and mixed cases respectively. Both earlier arms defer slow rotation,
publishing 73.032 µm at 5.843 ms and reaching 208.286 µm over a tick.

The four streams cover 804 arcs and 1,544 rows across 620 solves.
For each selected history there is exactly one row, one push at zero,
and no projection or subsequent loss. Net momentum residual is zero.
Each body receives the signed impulse within 7.19 × 10⁻¹⁰ N·s.
Pair angular momentum agrees within 1.14 × 10⁻¹³ kg·m²/s. Kinetic
loss agrees with row loss within 4.09 × 10⁻¹⁰ J. The reducer also checks
each angular impulse and work against mean material velocity.
The first call charges two casts, three candidate batches and one
positive trial. The second split call adds one cast, two batches and
one trial. There are no refinements, coupled steps or limited advances.

### Scope and preserved misses

All 72 control triples retain the serialized stock flight after accounting
for the extra static cast. Stationary, axial, +1 m/s opening and a 25 nm
opening gap never push. A 100 µm closing gap stays clear at 100 µs.
At 250 µs all four such controls push at the endpoint and still publish
**56.223436 µm**. A centre closing at 0.05 m/s keeps the ordinary
353.952378 N·s zero-time impulse. Its four full ticks reach finite
112.342–112.373 µm with the looser directed bound at 161.798 µm.
The final projection changes angular momentum by up to 0.009898 kg·m²/s.
Both finite estimates exceed 50 µm by approximately 1.0–1.4 × 10⁻¹⁵ m,
which is too small for a physical conclusion. These eight strict
publication failures stay visible. Neither situation is eligible.

All 40 selected splits reproduce the initial impulse and final relative
position and velocity exactly. Final spin differs by at most
2.29 × 10⁻¹⁶ rad/s. Reflecting signs and exchanging owners matches
axes and spins exactly, relative separation within 10⁻¹² m and velocity
within 10⁻¹¹ m/s. Every pilot tick repeats the direct trace. For each
history the harness compares uninterrupted, paused and KSS-restored
contact traces, and compares serialized ends with equal pause commands.
Snapshots occur at 250 µs for splits and at the start otherwise.
One and four requested workers reproduce every stream byte for byte.
This pair is too small to demonstrate parallel scaling.

The first diagnostic stopped on a bit-exact inertia symmetry assertion
after an advance. The final observer records the full tensor. Of 4,308
pose records, 49 show an off-diagonal norm at most 3.88 × 10⁻³³ kg·m²
on one body. None starts a free arc. Both versions use the same selector
and solver. The test says nothing about a second spinning body,
persistent loads, noncoaxial faces or other craft. No timing or gameplay
change follows from this result.

## Reproduce

From the repository root with Python 3.10 or later, check the archived
streams and [summary](results/summary.csv). Join the first eight columns
of the raw streams and order by `seq`. The summary shows owner 0 with
nonnegative rate. `ab_m` and `ba_m` are the two arc bounds. `over_pose_m`
retains strict misses smaller than the displayed depth precision.

```sh
r=benchmarks/encounters/rim-extreme
python3 -B "$r/test_check.py"
python3 -B "$r/check.py"
```

For fresh Mac exports, use matching content and a checkout with no prior
`dist/20-rim-extreme`. The private overlay uses the shared Cargo target
and lock, pins one test binary, runs six related tests and exports both
worker counts.

```sh
bash "$r/prepare.sh"
d=dist/20-rim-extreme
bash "$d/overlay/build.sh"
bash "$d/overlay/run.sh"
python3 -B "$r/check.py" --raw "$d"
```

Original evidence in `wt-f47985d1-a15/dist/20-rim-extreme` (73 MiB)
includes both raw exports, the observer overlay, source manifest, logs,
the first diagnostic source and partial traces, and the final observer
SHA-256 `0fadffefe1123f18796b9c830392d8949d367d65e4783f6a13b2095aa0b49444`.
