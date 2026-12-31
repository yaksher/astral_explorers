# A rotating rim can close before a uniform sliding contact responds

**20-uniform-cap** · [20](../../../tracker/20.md) · [21](../../../tracker/21.md) ·
[23](../../../tracker/23.md). Offline library tests at `ddd4bc10` (stock model 457). The
contact, spin, flight and collision sources listed in [build.sh](build.sh)
and the part catalogue match `f34db77e` (stock model 459) byte for byte.
The tests use the earlier tree. No Saturn replay or change to the game.

**The live uniform path delayed the first impulse to 5.843 ms.**
It committed 3.637345 mm of overlap with both spin signs and either
tank spinning. A separate 250 µs request left **156.223 µm** in the
published world. These are fresh contacts, initially flush without any
load, support or terrain projection.

## What the solver saw

Use two full `KSP7 0 Ba` T-22 tanks in formation in vacuum, 2,250 kg
each. Disable SAS, place their facing caps coaxially flush along X and
match centre velocities. Give either body ±1 rad/s about world Z, the
other zero. Each request starts from a fresh state. Positive normal
speed means opening.

* [first_contact](../../../src/intercraft.rs) obtains a zero-time hit
  at the cap centre. Its normal speed is zero. The material rim is
  closing at 0.625 m/s. Evaluating [patch](../../../src/encounter.rs)
  on that same hit for observation gives four points at 97% radius.
  One is closing at 0.60625 m/s. These extra queries feed no solver rows.
* The centre qualifies for the slow path (opening ≥ −0.025 m/s).
  `slide_end` accepts the aligned endpoint at normal dot above 0.95.
  The live cast records `uniform+slow+parallel+slide`, returns a
  positive endpoint time and causes no earlier solve or retry.
  `Workspace::first_sweep` expands the chosen hit into solver rows only
  **after** that choice.
* [The observer](observe.py) records each accepted pose before
  `resolve`, the prepared rows with physical impulses before
  `transmit`, the corrected pose and the final `step_to` result. The
  separation pass can reuse and overwrite the impulse fields.
  The checker reconstructs each solver point's normal velocity and
  verifies the summed impulse along three axes against the reduced
  mass times the change in relative centre velocity.

| Request | Committed depth | Solved rows | Opening at loaded row | Normal impulse | Published depth |
|---:|---:|---:|---:|---:|---:|
| 100 µs | 62.496 µm | 4 | −0.606209 m/s | 327.002 N s | 62.496 µm |
| 250 µs | 156.223 µm | 4 | −0.606147 m/s | 327.028 N s | 156.223 µm |
| 5,843 µs | 3,637.345 µm | 1 | −0.206678 m/s | 206.428 N s | 50.000 µm |

The shorter turns still qualify for `cap_patch`. The mean plane gap
puts all four row depths below 1e−15 m, even though one row takes an
impulse. `separate` sees no row above 50 µm. At 250 µs the material
overlap along X at that row's transverse coordinate is 151.537 µm.
At full duration the single original witness carries the full depth
and receives a position correction. Its transverse lever is only
0.206678 m, with 1.222142 mm of axial overlap there. The leading
material point projects 0.620023 m from the stationary axis. Its
normal velocity is −0.620023 m/s before response and −0.366973 m/s
afterwards. The published depth still exceeds 50 µm by 3.88e−15 m in
all four long cases.

## Finite geometry

Use the ideal half-height 0.85 m and radius 0.625 m. For turn magnitude
θ the deepest point moves into the stationary cap by
`R sin θ − H(1 − cos θ)`. The depth increases over this interval. Its
first 50 and 120 µm crossings are 80.004 and 192.025 µs. These are
analytic times, measured from an initially touching pose.
The ideal full-span depth is 3.637344486 mm. The live pose differs
by 4.07e−11 m, including a small change in relative centre position.

At each committed pose use the actual centre separation and the
measured disk axes. The stored half-height is 0.8500000238418579 m.
In coordinates facing from rotating to fixed body the extreme point
has axial coordinate `H cos θ + R sin θ` and transverse magnitude
`R cos θ − H sin θ`. Subtract the near face position to get depth.
The point lies inside the opposite disk by **4.977191 mm** at full
duration. The side and far face are farther away than the near face.
A ball of the reported depth centred on this material point therefore
fits inside the fixed cylinder. A shorter translation cannot free it.
Translation by that depth along X brings the support planes together.
The checker also intersects the two cap planes and verifies a chord
of positive length inside both finite disks. The same checks apply to
the two shorter commits and all corrected poses in the flush spin runs.

## Controls and scope

Standalone constant-spin `first_contact` calls with both argument
orders reproduce the delay. The actual flight keeps canonical IDs and
exchanges which body spins. There is no injected sweep or prior load.
Zero spin and a 1 m/s opening with spin both clear without impulse.
When centre speed is −0.05 m/s, the first witness instead selects
an immediate four-row solve. One row is closing at 0.65625 m/s and
takes 353.952 N s. Its subsequent supported sweep clears.

The projected, already embedded 27/29 trial in `20-span-guard` and
the [accelerating controls](../support-span/README.md) are separate.
A future uniform-contact experiment should check the available
patch's closing velocities and bound rim motion before delaying the
first response. Preserve material depth through patch expansion,
keep the opening and stationary controls clear and test positive
progress. No guard, solver change or timing claim is included here.

## Reproduction

Read [summary.csv](results/summary.csv) for the signed point speeds,
loaded rows and geometry. The three compressed CSVs retain all initial
and available patch points, accepted and published transforms,
branches and impulse vectors. Join by moving ID, signed spin, initial
centre speed, request duration and mode. `seq` orders records within
each mode. `at` is the epoch of a solved row, `toi` is local to the cast.
`NaN` denotes an unused field or a static support outside the query band.

```sh
r=benchmarks/encounters/uniform-cap
python3 -B "$r/check.py"
```

For new captures use a linked Mac checkout with matching content,
both Git revisions available and no existing `dist/20-uniform-cap`.
The overlay archives the specified source, uses the shared target
under the project lock and pins its private library-test executable.

```sh
bash "$r/build.sh"
bash "$r/run.sh"
python3 -B "$r/check.py" --raw dist/20-uniform-cap
```

Six existing geometry and contact tests and the new diagnostic
passed under each worker setting. The three exports matched byte for
byte at one and four requested workers. The two tanks are below
the threshold for parallel debris work.
