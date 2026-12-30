# Local work on a single tank

`21-local-work` follows the [successful elastic estimate against a
singleton](../pulse-reference/README.md#opposed-lower-ends). A single
part has no internal frame modes. Its skin can still spend energy on
permanent shortening. Check the `14-local-yield` trial in isolation on
the original solver. There is no branching solver patch in this test.

## Reproduction

Run on the project Mac from the checkout containing this test. Use the
stock game at `eee8cc7a` or `517a4c4c` for `BASE`. Set `PATCH` to
`benchmarks/encounters/local-yield/candidate.patch` from the companion
experiment, SHA-256
`6c256740d4561934e1cafa1c33aa3e34af50f53d66c69d8fd7fc1ddd89db9c3c`.
Use a fresh output directory and keep assertions enabled.

```sh
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
test_dir=benchmarks/encounters/local-work
out="dist/21-local-work/repeat"
mkdir -p "$out"
python3 -B "$test_dir/run.py" "$BASE" "$out/baseline" >"$out/baseline.log" 2>&1
python3 -B "$test_dir/run.py" "$BASE" "$out/trial" --patch "$PATCH" >"$out/trial.log" 2>&1
python3 -B "$test_dir/verify.py" "$out/baseline.log" "$out/trial.log" >"$out/budgets.csv"
```

[The runner](run.py) creates and removes a private copy under
`dist/21-local-work`. It uses the dry stack, lower end and momentum
helpers from [the earlier fixture](../pulse-reference/contact.rs).
Only this copy includes the two stroke readers and one test observer
on the transfer of the impulse. Both builds use the shared Cargo lock
with a fresh library timestamp under the lock. The test checks the
compiled source directory and run label, pins its own executable as
`tests` and records the binary hash with the source hashes in the log.
These are untimed diagnostic builds with an isolated test home.

## What the check measures

[The test](check.rs) samples every contact arm, normal and sliding impulse.
It measures momentum and kinetic energy on both sides immediately before
and after delivery. The origin for angular momentum is fixed 13, 5 and
−7 m from the pilot's original mass centre. This isolates one transfer
from gravity and the later position correction. On each body check the
impulses and their moments against the changes of bulk momenta.

For post-impact angular momentum H, compute the velocity of every contact
point using the original inertia. The negative sum of each impulse dotted
with the mean of its pre-impact and reconstructed post-impact velocity
is the gross loss. The spin cost of shortening is ½ H·(ωnew − ωoriginal)
at that same H. The gross loss minus both spin costs must equal both the
recorded event loss and the measured reduction in kinetic energy.

A stock dry tank has a 300 kJ rating and a nominal stroke of 0.46 m.
Integrate the intact pressure plateau of 900 kJ per nominal stroke, then
the ruptured plateau at a third that force, up to 2.5 strokes. This gives
a maximum of 1.35 MJ per tank. Sum this integral over **paid** lengths.
Some length is still forming. The visible length must round down from the
length reached so far, within one 128th of the nominal stroke. Paid work
plus the two remaining frame pulse budgets must equal the gross loss.
The wear rating is a separate damage index.

[The independent reduction](verify.py) tests the proposed allocation.
For a closing speed c above 2 m/s, weight the dissipative normal work by
1 − 4/c² and cap it by that row's loss. Below this threshold the row
provides no axial work. Apply a unit normal impulse to each original
inertia and measure the resulting normal point speed. In the trial the
singleton can draw its fraction of that speed sum from the damaging
normal work. This is a model choice. The test checks that it stays
within the available work. The axial exposure factor is the squared
direction cosine. The folded end must face inward. For each loaded
column reserve the fraction transmitted through the skin. Bound it by
the least of a quarter, skin mass divided by total mass, or the squared
ratio of the intact pressure impulse over 1/960 s to the measured axial
impulse. Check the travel cap, the surviving pulse and the spin payment
separately. Sliding work cannot pay for axial shortening.

## Contacts and results

In vacuum, oppose a dry 250 kg T-22 against two dry tanks with two GR1
attachments on the first tank, 500.6 kg total. Reverse the ship IDs in
every setup. A 40 mm gap between the lower lips at 50 m/s closes in
0.8 ms with four witnesses. This occurs when centred, at ±0.5 m offset,
and at +1 m. A 3 m offset misses. A separating pair at 0.5 m misses too.
The original single witness halfway between the two axes is an injected
control at zero gap. Its loss differs from the physically swept patch.

| Setup, stack first | Gross loss (J) | Trial stack fold (J) | Trial single fold (J) | Stack pulse (J) | Added spin energy (J) |
|---|---:|---:|---:|---:|---:|
| Injected midpoint, 50 m/s | 197,938.57 | 57,267.62 | 128,286.38 | 12,384.57 | 102.69 |
| Sweep, +0.5 m, 50 m/s | 203,104.79 | 59,874.41 | 131,144.61 | 12,085.77 | 18.28 |
| 15 m/s normal, 32 m/s slip | 51,860.07 | 4,497.44 | 10,995.30 | 36,367.34 | 1.64 |
| Centred, 260 m/s | 5,635,251.40 | 1,370,718.10 | 1,350,000.00 | 2,914,533.30 | 0.00 |

The singleton's remaining pulse was below 1 µJ in these rows. Its fold
was zero throughout the original two-against-one cases. In the +0.5 m
sweep the original stack spent 191,019.02 J and retained 12,085.77 J.
Spin took 22.27 J, leaving 203,082.52 J of measured mechanical loss.
The trial offered 139,218.90 J to the single tank. Its paid stroke was
67.03 mm, of which 25.16 mm was immediately visible. The stack showed
14.38 mm. The net mechanical loss was 203,086.51 J. The difference
comes from the two changed inertias.

The reversed sweep paid the singleton 130,596.95 J. The solver chose
different row impulses in the opposite order. The injected point gave
the same payments in both orders. Releasing the other craft as a whole
assembly preserved the point and sweep outcomes in each order. A 12-tank
stack that failed the elastic estimate kept its original equal split.
The singleton then paid 139,541.60 J with the stack first.

The centred 260 m/s case offered 4,261,209.83 J. The single tank stopped
at 1.35 MJ for 1.15 m of committed travel. The excess returned to the
stack pulse. The +1 m, 300 m/s strike also saturated in both orders.
In reverse the two spin payments totalled 6,598.39 J. The check verifies
the pressure limit and first visible travel separately, including the
26 m/s front speed limit and 1/960 s interval.

A rigid adapter in place of the single tank cannot absorb axial work.
Striking the upper caps leaves both lower ends unloaded. Sliding at
20 m/s with only 1.5 m/s approach lost 2,308.10 J with zero axial work.
At 1.5 m/s with no slip, the game stopped at first touch with no impulse
yet. This checks the contact announcement only. The recorded push and
sliding impulse magnitudes agreed across builds. These dry tests stop at
the first event. Later fracture, wet tanks, wall dents, fins and whole
vehicle replays require separate checks.

## Verification record

The baseline and trial each completed 36 placements. Each had 30 impulse
transfers, two gentle contact announcements and four misses. The largest
absolute difference between signed impulse work and gross loss was
1.87 × 10⁻⁹ J or less. Fold work plus pending work balanced within
2.33 × 10⁻¹⁰ J. Across both arms linear and angular momentum errors stayed
below 7.4 × 10⁻¹² kg m/s and 2.7 × 10⁻¹⁰ kg m²/s. The independent
reader rejected changes to signed speed, spin, fold payments, pulse
reserves, visible travel and angular balance in separate negative checks.

The retained diagnostic executables are `baseline/tests` (71,495,456 bytes,
SHA-256 `ce28afed25e76dda4f233d3d120b3e964a50428850ce1a9653b2e3cdc54fd904`)
and `trial/tests` (71,512,672 bytes,
SHA-256 `d8c41f1cc16b8509fbd70c788f2857ef590caeda6a6e0cc19612026d2c3eb5a6`).
Raw logs and `budgets.csv` accompany them in `wt-b424b8ca-705/dist/21-local-work/`.
Only the superseded 30-case pilot executable was retired, 71,495,280 bytes,
SHA-256 `08583f8a55cc08bd638351a2a66dd0d81c97f522beeca6273e22a56c9bb5d38d`.
Its log and exact test source remain under `stock.log` and `stock/check.rs`.
