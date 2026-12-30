# Recovering work on a branching frame

**Keep the existing fallback.** The `14-pulse-tree` experiment recovered
the elastic work on offset impacts, but its use on two disintegrating
fairings changed the breakup and increased collision searches by 42.5%
at 500 m/s. The game and its recording model are unchanged.

The auxiliary estimate divides a finite allowance between the struck
frames. The contact solver still determines impulse and kinetic energy
loss. The estimate neither pushes a body nor spends energy.

## Reproduce the failure

Use an isolated checkout at `3ac146a2` (game files from `517a4c4c`).
Set `PULSE_CASE` to the absolute path of this evidence directory. Start
in the isolated checkout, use a fresh output path under its `dist/` and
follow [AGENTS.md](../../../AGENTS.md). All three builds are untimed.
The third includes diagnostics and must never be timed.

```sh
set -eu
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)"
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
export PULSE_CASE="${PULSE_CASE:?set the evidence path}"
export pins="$PWD/dist/14-pulse-reproduction"
mkdir -p dist
mkdir "$pins"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" sh -eu <<'BUILD'
pin_saturn() {
    touch -c src/lib.rs examples/saturn_crash.rs
    cargo build --frozen --release --no-default-features --example saturn_crash
    cp "$CARGO_TARGET_DIR/release/examples/saturn_crash" "$pins/$1"
}
pin_saturn stock
git apply "$PULSE_CASE/candidate.patch"
touch -c src/lib.rs
cargo test --frozen --lib --no-default-features -- pulse_tree t03_pulse_work \
  t04_tree t05_gentle_large_frame t05_fin_hits t05_side_strikes \
  t05_opposing_tank_ends contact_pulses_cannot_spend t05_grazing_support t05_a_rotating_graze
pin_saturn trial
git apply "$PULSE_CASE/observe.patch"
pin_saturn observe
git apply -R "$PULSE_CASE/observe.patch"
git apply -R "$PULSE_CASE/candidate.patch"
BUILD
bash "$PULSE_CASE/capture.sh" "$pins" > "$pins/results.csv"
cmp "$pins/results.csv" "$PULSE_CASE/results.csv"
```

The [trial collision tests](candidate.patch) fly two dry tank columns
with two GR1 attachments on the top tank of each. The top caps face
each other across a 40 mm gap with the axes offset by 0.5 m. Each ship
approaches at 25 m/s in vacuum. The second is released as a complete
assembly. The first contact at 0.8 ms comes from the ordinary sweep
and velocity solve. The test also exchanges the two ships.

For 12 tanks against three, the resultant on the longer branch at slot
zero in local axes is (−1062.96992, −31163.04195, −127.70570) N s with
a couple of (−728.90068, 44.74646, −10846.77780) N m s about that tank.
The measured-wrench test retains the full values and disables recovery
on its first call. The 64-iteration solve returns no estimate. Before
recovery either side failing gave both frames half the loss.

## Limits on recovery

The first solve uses exactly the same input and operators as before.
On failure only, a hard normal approach above 2 m/s on a row losing
more than 1 µJ can trigger one leaf-to-root factorization per failed
side. The factor uses the 25 ms pulse time and 1.5 ms damping constant.
The source is the original inertially balanced wrench vector. Conjugate
gradients have overwritten their working copy by this point.

The [tree solve](../../../src/tree_solve.rs) uses the ordered spanning
tree of a connected assembly. A redundant seam, an active wall tangent,
a failed pivot or a failed original-operator residual check keeps the
equal fallback. The squared residual limit in the inverse mass metric
is the larger of 10⁻²⁶ and 10⁻¹⁸ of the squared load norm.

A stiff attachment can be connected to a soft shell. The same allowance
pays for a fin, end or side fold before the pulse reaches the frame.
Recovery therefore skips singletons and any patch with a potentially
folding face on a damaging normal approach. The test is conservative
about exposed ends, remaining travel and spin. One such point on either
side protects the entire patch. Successful estimates still use the old
split, even when a singleton has no elastic mode. That pre-existing
case can give a crushable part zero work and remains open.

## Observed delivery

The first body in each row is the longer dry column. The two work
estimates weight the split of the loss and do not add to it.

| Tanks | Long and short linear estimates in J | Loss in J | Long and short pending in J | Long fraction with bodies exchanged |
|---|---:|---:|---:|---:|
| 12 and 3 | 8,881.0683 and 1,086.2016 | 748,047.7632 | 666,527.8782 and 81,519.8849 | 89.3824% |
| 16 and 8 | 50,675.6474 and 23,573.5497 | 1,663,189.6915 | 1,135,139.7415 and 528,049.9500 | 68.3997% |

Before exchanging the bodies the longer frame received 89.1023% and
68.2508%. Casting in the other order can select a different set of
points and change the impulse. For example the 12 and 3 tank loss was
748,335.5936 J in the second order. This is a different load case.

Opposing the exposed bottom ends kept both allowances equal. With 12
and 3 tanks, each side paid 371,828.4951 J for its stroke and kept
2,195.4834 J. Maintaining angular momentum on the shortening shells
used 2.5068 J of that stroke budget, leaving 748,045.4501 J of
mechanical loss. A dry singleton opposed to the long column also
retained a paid fold in both orders. A detached singleton has no
frame to carry a vibration tail.

All eight first-contact runs balanced within 1.5×10⁻¹¹ kg m/s,
7.3×10⁻¹² kg m²/s and 4.7×10⁻¹⁰ J at the tested origin. The energy
comparison includes the recorded kinetic loss and post-fold spin.
The mixed-patch test injects a second side or fin witness at 3 m/s
and keeps the old fallback. The same hard top witness alone gives
the long assembly 85.18% on that single-point geometry.

The independent mixed velocity and socket-impulse calculation in
`21-pulse-reference` reproduced both upper-cap ratios from momentum
changes. Its single-point lower-end tests also checked a stiff pair
of tanks with 200% frame gauge against 12 branched tanks. Recovery
without the fold guard would leave only 42,794 J for the pair. The
guard preserved 391,990 J of paid fold and 4,733 J of reserve on that
side in both orders.

## First changed Saturn V contacts

[The observer](observe.patch) saves the original structure, stage row,
fuel and applied wrenches before balancing on each side. Its first
changed split freezes these inputs in `observed/<arm>-<case>/side-{0,1}.bin`.
The independent reference solved the six snapshots. Its first-side
fractions agreed within 2×10⁻¹⁵. The equal fallback starts at 50%.

| Scene | Flight time in s | Estimates in J, bodies in patch order | Loss in J | First fraction | J shifted to second |
|---|---:|---:|---:|---:|---:|
| Parked 500 | 0.018687239 | 399,904,944,759 and 400,231,227,958 | 141,058,393,687 | 49.979611% | 28,760,719 |
| Parked 250 | 0.020681675 | 100,972,885,927 and 101,054,857,765 | 35,393,654,898 | 49.979713% | 7,180,407 |
| Fly 120 | 10.544958610 | 28.468 and 335.717 | 1,798,082 | 7.816843% | 758,488 |

The two parked ships have 21 members each. Both iterative estimates
fail at slot 6, a single fairing witness with zero penetration. Closing
along the normal is 411.00 or 205.53 m/s. The shift is only about 0.020
percentage points. In absolute terms it is 320 or 80 times the
[fairing's 90 kJ wear rating](../../../content/parts.toml). This rating
measures damage severity. There is no corresponding local crush stroke
or measured energy absorption capacity for the fairing.

Both wear scores saturate independently of this split. The original
impulse and work arrive at the closed shell, then
[shell release](../../../src/jettison.rs) vents the outgoing mass share.
The 90 kg ring retains 90 / 1623.46751 of the remaining allowance.
Applying that rule to the single row leaves a **1.594 MJ** or
**0.398 MJ** shift at the rings, before any later loading or response.
This redistributes existing work. By the end of tick zero the 500 m/s
trial has 183 collision starts against 196 in stock, and 36.87 MJ of
remaining pulses against 37.92 MJ. At 250 m/s the counts are 152 and
154, the pulses 31.84 and 23.31 MJ.

The first changed fly patch involves two and 15 members, both vibrating
with 31.3 and 171.3 MJ of pending work. Only the second solve failed.
One of four witnesses pushes, closing at 5.45 m/s with a 3.388 m depth
already present in stock. In the independent unforced calculation,
including prior free vibration changes the two work estimates to
−1,212.51 and +1,351.57 J. Even the parked first ship has static strain.
Removing ongoing forces there gives contributions of −78.17 MJ at 500
and −8.11 MJ at 250. These diagnostics exclude earlier pulse tails,
continuing external forces, yielding and release. A precise answer for
a resting linear frame cannot establish the correct division here.

## Breakup and progress

[Capture](capture.sh) and [reduction](check.py) compare three runs.
`stock` computes the recovery and suppresses its change to the share.
`trial` uses the patch. `cold` suppresses changes on either active
vibration or existing pending work. This last control allows static
strain. The first two observers matched uninstrumented four-worker
state traces on all 1,562 steps per arm. Trial also matched with one
worker. Repeating the capture from pinned executables reproduced all
[results](results.csv), snapshots and logs. The focused suite passed
13 tests. No wall-clock comparison was made.

The table uses 181 ordinary steps at each parked speed and 1,200 for
`fly 120`. Each cell lists stock then trial. A cast is a narrow-phase
search. Loss here sums newly recorded collision starts in GJ.

| Scene | Trials | Maximum trials in a tick | Casts | Starts | Loss in GJ | Terrain revisions |
|---|---:|---:|---:|---:|---:|---:|
| Parked 500 | 3,340 / 4,297 | 177 / 188 | 31,394 / 44,744 | 1,594 / 1,589 | 223.177 / 222.453 | 454 / 1,657 |
| Parked 250 | 2,204 / 2,406 | 57 / 56 | 10,295 / 10,641 | 466 / 443 | 46.2452 / 46.2456 | 875 / 902 |
| Fly 120 | 4,379 / 4,670 | 108 / 117 | 29,942 / 34,007 | 316 / 418 | 1.412 / 1.086 | 468 / 282 |

At 500 all changes follow one recovered split. Suppressing loaded
retries reproduces the entire trial there. At 250 this excludes two
later changes. It preserves the listed trial totals but changes the
state hashes. All five fly changes involve loaded frames. Suppressing
them reproduces the stock flight exactly.

The 1,203 extra revisions at 500 break down into 1,213 more troughs
and 10 fewer hardware craters. The observer counts changes in
[accepted ground marks](../../../src/ground_damage.rs) only. Three
revisions per arm fall outside it. Troughs rose from 405 to 1,618,
each with a distinct end coordinate, across 88 and 159 commit epochs.
Total path length grew from 3.87 to 12.86 m, with median marks of
6.27 and 5.18 mm. This is repeated sliding over short distances.
Distinct endpoints cannot rule out excessive excitation of debris.

Every ordinary step advanced, with one short step per scene and no
reported encounter limit. At 500 the shortest step was 0.350 / 0.349 ms.
Both arms lost control and crashed on zero-based ticks 20, 39 and 632.
The parked runs start after a 1/60 s setup. Since the ordinary runs
end at slightly different times, `fixed` also shortens the last step
to end exactly three simulated seconds after setup.

| Matched endpoint | Surface speed in m/s | Total surviving kg | Debris count | Parts lost |
|---|---:|---:|---:|---:|
| Parked 500 | 72.745 / 72.762 | 379,627 / 379,627 | 29 / 29 | 20 / 20 |
| Parked 250 | 43.402 / 52.908 | 594,342 / 594,378 | 25 / 27 | 19 / 19 |
| Fly at 19.994959 s | 0 / 0 | 289,526 / 294,341 | 12 / 12 | 20 / 20 |

No post-step ship-plus-debris mass increase, negative fuel release sink
or net gain from a solved contact group appeared. Signed impulse work
at the mean velocity agreed with assigned loss within 1.91 µJ per
group before spin adjustment. This includes ground and continuing
contacts, so differs from the sum over new starts. It does not close a
global ledger for fragments, shed panels and escaping material.

The largest mutual rebound target was 2 m/s. Coupled pushes can give
higher outward speeds on an individual row. Peak outward speeds on
pushing rows were 3.23 / 6.52, 2.29 / 2.29 and 28.10 / 28.10 m/s.
Maximum pre-separation witness depths through breakup were
4.522 / 1.424, 0.565 / 0.585 and 3.388 / 3.388 m respectively. These
are sampled witnesses on breaking assemblies. Continuous hull overlap,
recovery of each interface and physical accuracy of the changed debris
trajectories remain unverified.

### Retained executables

Headless arm64 release, rustc 1.101.0 (4fe83d837). The stock executable
was shared from the same source by `23-coast`. Trial includes the
candidate runtime. The final diagnostic assertions are test-only.

| Pin | SHA-256 |
|---|---|
| stock | `0643616a8257bf9ae5ab2768af54b95a94dd1915bbaf78e633f24d3cf4268650` |
| trial | `1173b3841ea7001f4b485971a37d7c211c59dd0ba12f68e013a4ac2a2d6af9ee` |
| observe | `1ebdf20b919d716a4d9d6bae190dd3b7622c7aa4e41d61fd0e13359575b30781` |
