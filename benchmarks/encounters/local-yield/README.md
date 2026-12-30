# Local work when one frame has no internal motion

**Offline experiment, `14-local-yield`.** The stock solver can give all
the work to a branched frame while the tank on the other side receives
no energy to crush. The trial restored a paid stroke on the single
tank. It also changed the 250 m/s Saturn V breakup sequence after
tick 99. The [follow-up trace](#the-first-paid-dent-at-250-ms) identifies the
contact. Keep the game unchanged pending validation of the material
response, including frames with small but nonzero elastic work.

## Reachable failure

The [contact probe](probe.rs) uses the dry 2/1 example from
`21-pulse-reference` at `eee8cc7a`. Two tanks with two GR1 attachments
on the upper tank face one dry tank, bottom to bottom in vacuum. The
normal sweep starts with 40 mm clearance, 0.5 m transverse offset and
opposing speeds of 25 m/s. Four witnesses contact after 0.8 ms. An
additional single-point test injects the midpoint between the bottom
lip centres at zero gap. The two geometries give different losses.

The ordinary solve succeeds. An isolated part has no internal frame
modes, so its predicted vibration work is zero. The other side has
positive work. Applying this ratio to both the elastic pulse and the
local stroke leaves the single tank unshortened, even with clear
travel available. Wear is a separate damage score.

## Trial

[The patch](candidate.patch) starts from stock and leaves the
iterative solve and its fallback alone. For an ordinary impact where
one side receives zero elastic allowance, check that the loaded
surface can still shorten, dent or bend. The eligibility check uses
the existing lip, wall direction and fin projection. Quiet approaches,
rigid faces and spent travel get no offer. Normal work above the
existing speed cushion is already capped by the resolved row loss.

For each such row let n be the unit contact normal, r the arm about
a body's centre, m its mass and I its world inertia. A unit normal
impulse changes the speed at that point by

```text
k = 1/m + (r × n) · I⁻¹ (r × n)
```

For an isolated normal impulse, integrating each speed change against
the common impulse divides the relative kinetic energy in proportion
to these two mobilities. Offer the previously unfunded face at most
`normal_loss × k_face / (k_face + k_other)`. On coupled rows this is
a local approximation. Tangential loss and the cushion stay with
the original frame.

Both contact pulses still carry the resolved forces and moments.
The reservation reduces the opposite side's allowance by the same
amount. The existing fold trial checks load angle, pressure,
remaining material travel and spin at current and terminal depth.
Only accepted local work consumes the reservation. Any unused amount
returns to the opposite pulse before panel release, including when
the isolated part is a detached piece without pulse storage. The
wear rating never contributes a second energy budget.

## Measurements

For the 50 m/s encounter, values below are in joules. The last column
is the net kinetic loss after charging spin at the new inertia. In
these tests the single tank holds less than 10⁻⁶ J of remaining pulse.
The first two paid columns include work committed to later travel.

| Geometry | Method | Stack fold | Single fold | Stack pulse | Spin increase | Net loss |
|---|---|---:|---:|---:|---:|---:|
| Swept | Stock | 191,019.02 | 0 | 12,085.77 | 22.27 | 203,082.52 |
| Swept | Trial | 59,874.41 | 131,144.61 | 12,085.77 | 18.28 | 203,086.51 |
| Swept, reversed | Trial | 60,422.24 | 130,596.95 | 12,085.70 | 18.27 | 203,086.62 |
| Midpoint | Stock | 185,554.00 | 0 | 12,384.57 | 0.88 | 197,937.68 |
| Midpoint, either order | Trial | 57,267.62 | 128,286.38 | 12,384.57 | 102.69 | 197,835.88 |

The injected point reproduces 197,938.57 J gross in either order.
The sweep selects different rim loads when the order changes. The
independent `21-local-work` calculation used unit impulses and integrated
the material force over stroke. It found a 139,218.90 J offer on the
first sweep, 67.03 mm of paid travel and 25.16 mm initially visible.
At 260 m/s centred, the single tank reached its full 1.35 MJ capacity
on a 4.2612 MJ offer. The frame retained 2.91453 MJ. An adapter, top
caps, low normal speed with large slip, and a near-rim saturation case
also went through independent checks.

Both configurations cover 32 strikes. Each geometry and body order
is run with another ship and with a released assembly. Controls include
a centred 18 m/s strike, 7 m/s slip at 50 m/s closure, and a 1 m/s
approach. All 24 hard cases paid both folds on the trial and retained
a positive stack pulse. The eight slow cases matched all reported
fields. Maximum absolute trial discrepancies were 3.28×10⁻¹¹ J for
the budget, 8.74×10⁻¹¹ J for mechanical loss, 1.84×10⁻¹² kg m/s and
9.10×10⁻¹³ kg m²/s for momentum about the test origin. The swept
comparison advances a separate no-contact copy to the same epoch.

### Synthetic fin contacts

[The two-row test](mixed.rs) uses symmetric arms and identical normal
directions, then varies the feature labels on the finned motor.
These are controlled inputs to delivery. The fixture does not claim
that the sweep can generate the two labels at those exact points.
At 40 m/s two inward witnesses paid 94,791.88 J. One inward and one
transverse paid 47,395.94 J in either sequence. Two transverse witnesses
paid zero. A 1 m/s inward pair also paid zero. At 170 m/s the shared
fin exhausted its 425 kJ capacity against a 1,720,295 J offer. The
frame retained 4,023,819.81 J out of a 4,448,819.81 J loss. Reversing
the two bodies reproduced all six results exactly. The second trial
test run also repeated the 32 tank ledgers unchanged.

## Flight checks

Fifteen stock and eighteen trial library tests passed. The filtered
tests include [fast ground](../../../src/ground/fast_ground.rs),
[small spacecraft and dry tanks](../../../src/intercraft/fast_pair.rs),
gentle, rotating, fin, side and end contacts. The diagnostic export
test remained ignored. The ground set includes normal, oblique,
ridge, Earth, clear and slow controls. The paired tests cover 8 and
16 km/s closure, a 5 mm miss, a slow encounter, warp interruption,
collar travel and recovery at published boundaries. No new continuous
overlap bound was measured.

The uninstrumented headless example matched one and four workers for
every step in each build. A second run reproduced all 18 trace and outcome files.
Stock and trial were byte-identical on all
181 steps at 500 m/s and 1,200 steps on `fly 120` (pitch at tick 120).
The table gives stock then trial. All steps advanced with synchronized
clocks. These are work counts. No comparative timings were taken.

| Case | Searches | Trials | Peak trials per tick | Collision starts | Terrain revisions |
|---|---:|---:|---:|---:|---:|
| Parked 500 | 31,394 / 31,394 | 3,340 / 3,340 | 177 / 177 | 1,594 / 1,594 | 454 / 454 |
| Parked 250 | 10,295 / 10,090 | 2,204 / 2,318 | 57 / 63 | 466 / 461 | 875 / 935 |
| Fly 120 | 29,942 / 29,942 | 4,379 / 4,379 | 108 / 108 | 316 / 316 | 468 / 468 |

At 250 m/s, the first state and work differences occur at zero-based
tick 100, with 25 debris bodies already present. Searches on that
tick drop from 53 to 44. On tick 101 the trial count rises from
44 to 63. Both runs end crashed at 3.026520141 s with 25 debris bodies,
19 lost parts and a displayed surface speed of 43.336 m/s. A zero-only
rule is discontinuous when one body has a tiny positive elastic response. The experiment
does not establish a material law for that transition.

## The first paid dent at 250 m/s

**Offline diagnostic, `14-yield-trace` on `542399a2`.** Suppressing just
the second positive reservation restored the stock work counts on
all 181 ticks and the final 875 terrain records. State digests matched
stock through tick 113. A later strike at tick 114 still changed the
state digest. Tick numbers start at zero.

### Which impact changed

At tick 61, body 19 struck body 22. The first 116.973 MJ offer to 22
returned in full. Its proposed dent needed 117.496 MJ of extra spin
energy at full travel against a 28 MJ wall budget. The solver rejected
the fold within a resolved contact. No payment survived.

At tick 100, trial 13 projected motion from 1.692044655096115 to
1.6923918773183373 s. The solver replayed only the first 141.27 ns
and delivered row 0 at **1.6920447963679752 s** on the accepted world.
The discarded endpoint supplied no second payment. The row closed at
69.1434 m/s between two released bodies.

| Fleet body | Struck hardware | Condition before the hit |
|---|---|---|
| 22, born at 0.8946034 s | Dry 65,936.37 kg S-IC tank, part index 15, slot 0, feature 0 | Singleton, 100% damage, 14.5 m axial shortening already complete, wall untouched |
| 23, born at 1.0845930 s | Five J-2 engine cluster, part index 13, slot 2, feature 5, on the S-II tank and transition | 100% damage on the cluster, 34.576 mm prior width loss, no further fold on this row |

The contact normal was perpendicular to the tank axis within 10⁻¹⁵.
Its wall projection was 1 and the axial projection was zero. Both
features had no fin. Body 22 received zero elastic share. Of 69.005288 MJ
row loss, 60.609514 MJ qualified as normal work. The trial moved
**21.942458 MJ** from body 23 to body 22, leaving 47.062830 MJ on
the engine side of the row. The whole assembly's pending pulse after delivery
fell from 73.244736 to 51.302278 MJ, including other loads.

The full reservation paid for 78.366% of the 2.01168 m side stroke
(1.57647 m). The wall moved 30% immediately, giving a quantized
**0.597218 m** width loss. The extra spin energy was 1.631073 MJ
immediately and 4.949408 MJ at the projected end. Both passed the
budget check. No work returned, no new tank rupture or panel release
was recorded for the fold, and the debris count stayed at 25.
The test changes both the dent and the opposite pulse together.

### Subsequent contacts and ground marks

The next accepted sweep at 1.6922184074790863 s still carried the
22/23 pair in stock. The trial carried only bodies 1 and 10. Counts below are
stock then trial. The pair column counts accepted sweep results
containing 22/23 before resolution, including partial or zero-length
prefixes. A retry discards the proposed interval.

| Tick | Accepted | With 22/23 | Retries | Casts | New terrain records |
|---|---:|---:|---:|---:|---:|
| 100 | 14 / 14 | 4 / 1 | 3 / 3 | 53 / 44 | 13 / 13 |
| 101 | 21 / 27 | 7 / 0 | 23 / 36 | 134 / 78 | 15 / 17 |

Starting with 163 records after tick 99, every subsequent addition
through tick 180 was a sliding trough. Tick 101 added three more
records from body 25 and one fewer from 23. Across ticks 100–180 the
net **+60** breaks down by fleet ID as 23 (+57), 25 (+27), 19 (+7),
5 (+3), 16 (−33) and 15 (−1). Body 22 added none. The observer compares
the journal length on either side of each committed mark. Extending
a trough can leave that length unchanged. The counts alone cannot
establish excavation volume or assign every later slide to one force.

The counterfactual zeroes only offer 2 before the split. Its tick 100
and 101 sweep and terrain logs match stock. At tick 114, 22 encountered
feature 4 on the same cluster at 9.2904 m/s. Of a new 144,080.35 J
offer, 144,019.15 J paid for 10.35 mm of continuous side motion and
61.20 J returned. The motion was below one visible crease. This is the
first new digest difference in that run. The original trial made no
further positive offers after tick 100.

### Recheck the trace

Run `bash benchmarks/encounters/local-yield/trace.sh` in a clean
disposable checkout with this report and game sources from `542399a2`.
The [runner](trace.sh) builds four pins under the shared Cargo lock,
restores the temporary source edits and runs the isolated headless
example. [Events](events.patch) adds accepted sweep and terrain
observations to both builds. [Offers](offers.patch) adds the payment
ledger and optional single omission to the exact [trial](candidate.patch).
Recheck retained outputs with
`python3 -B benchmarks/encounters/local-yield/trace.py dist/14-yield-trace`.

The [checks](trace.py) compare all three scenarios at one and four
workers. Both observers matched their ordinary state digests and
work tables. The 500 m/s and fly controls had no positive offers.
All 18 ordinary exports also matched the earlier `db6db3cb` records.
Stock matched the `a867a39d` verification exports after dropping
`step_ms`. These are fixture comparisons only. No comparative timings
were taken. The runtime, models and collision tolerances are unchanged.

## Reproduce

Use a clean, isolated checkout with this report and the game files
from `e5616a3c` (identical to `517a4c4c`). The previous tree recovery
experiment stays disabled. [The test overlay](probe.patch) adds the
probes to an existing unit test module. The stock pass selects only
the opposed test, the mixed controls run on the trial.

```sh
set -eu
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export P="$PWD/benchmarks/encounters/local-yield"
export D="$PWD/dist/local-yield-reproduction"
mkdir -p dist
mkdir "$D"
git apply "$P/probe.patch"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" sh -eu <<'BUILD'
controls="local_yield_opposed fast_ground fast_pair t05_gentle_large_frame t05_fin_hits t05_side_strikes t05_opposing_tank_ends contact_pulses_cannot_spend t05_grazing_support t05_a_rotating_graze"
for arm in stock trial
do
    if [ "$arm" = trial ]; then
        git apply "$P/candidate.patch"
        controls="$controls a_destroyed_fairing t05_off_center_friction t05_cart_patch_order"
    fi
    touch -c src/lib.rs src/impact_fixture.rs
    cargo test --frozen --no-default-features --lib -- $controls \
        --test-threads=1 --nocapture >"$D/$arm.log" 2>&1
    touch -c src/lib.rs examples/saturn_crash.rs
    cargo build --frozen --release --no-default-features --example saturn_crash
    cp "$CARGO_TARGET_DIR/release/examples/saturn_crash" "$D/$arm"
done
touch -c src/lib.rs src/impact_fixture.rs
cargo test --frozen --no-default-features --lib -- local_yield_ \
    --test-threads=1 --nocapture >"$D/mixed.log" 2>&1
BUILD
git apply -R "$P/candidate.patch"
git apply -R "$P/probe.patch"
bash "$P/capture.sh" "$D"
python3 -B "$P/check.py" "$D" >"$D/recheck.txt"
cmp "$P/results.txt" "$D/recheck.txt"
```

[Capture](capture.sh) runs both pins with an isolated home and the
stock parts. [The reduction](check.py) checks all first-contact
ledgers and deterministic state traces, then prints the counts and
first differing steps. Retained original arm64 pin hashes follow.
The stock pin was also used for the earlier stock control.

| Executable | SHA-256 |
|---|---|
| stock | `0643616a8257bf9ae5ab2768af54b95a94dd1915bbaf78e633f24d3cf4268650` |
| trial | `a8504afb006e76bb27e0f9cc5abc7a307f354b91b7628d1647f62f354f5e5228` |
| candidate.patch | `6c256740d4561934e1cafa1c33aa3e34af50f53d66c69d8fd7fc1ddd89db9c3c` |
