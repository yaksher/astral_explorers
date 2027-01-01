# Headless mission replay

Run [the five flights](../../examples/mission_replay.rs) from the
repository root. The output directory receives new [KMR v18](FORMAT.md)
recordings. The following commands also compare them with the checked-in
inputs and compare all contact payloads from the reference run.

```sh
mkdir -p target/mission
RUSTC_WRAPPER= cargo run --frozen --release --no-default-features \
    --example mission_replay -- target/mission --cpu >target/mission/run.log
for name in lune formation closing impact avoid; do
    cmp benchmarks/mission/$name.kmr target/mission/$name.kmr || exit 1
done
grep 'ContactGroup' target/mission/run.log | cmp benchmarks/mission/contacts.txt -
```

Check the regenerated guided flight's six event ticks against the
current checkpoint and frame-window definitions, without rendering:

```sh
python3 benchmarks/mission/replay_events.py target/mission/run.log
```

Use `--cpu` on [platforms with a thread clock](../../examples/common/thread_clock.rs).
Add `--record-only` for timing the five
flights without the multi-worker replay. No window or graphics device
is needed. Use the same build for exact comparisons. A physics change
can legitimately change the contact log.

For the current 14 checkpoint cases, build the desktop executable and compare
fresh recording and restored-flight captures on the same graphics device.

```sh
RUSTC_WRAPPER= cargo build --frozen --bin astral-explorers
python3 -B benchmarks/mission/checkpoint_images.py target/debug/astral-explorers
```

Use `--case NAME` to select a case. Use the same graphics backend and settings for both captures so the script can compare KFR and PNG bytes.

## Paired solo replays

To compare two physics revisions, build each in a separate checkout
with `cargo build --frozen --release --no-default-features --example mission_replay`.
Set `BASE` and `CANDIDATE` to the checkout directories. Run from a revision
with the same stock catalogue. The two builds may use different flight
models and event ticks.

```sh
python3 -B benchmarks/mission/paired_replay.py target/paired.csv \
    --compare "$BASE/target/release/examples/mission_replay" \
              "$CANDIDATE/target/release/examples/mission_replay" \
    --reference "$BASE/benchmarks/mission" "$CANDIDATE/benchmarks/mission"
python3 -B benchmarks/mission/paired_replay.py target/paired.csv
python3 -B benchmarks/mission/paired_replay.py benchmarks/lan/solo-replay.csv
```

The [driver](paired_replay.py) runs each process with `--cpu --record-only`.
It discards one warmup per build, then shuffles 30 process pairs with
equal numbers in each order (`--pairs 30 --seed 5870`). Each flight must
repeat its own warmup recording and physical event log. The optional
`--reference` also checks all five KMR files and the contact groups against
each build's checked-in results. Every CSV must have one thread timing per
recorded tick. Use a fresh output filename.

Add `--window 36710 38000 --window 58892 61133` to the capture command to
measure two stretches of the same flight. Each window includes both tick
numbers. The driver appends windows in tick order after the standard cases.
The report reads these bounds from the CSV. Choose windows that fit both
recordings and check the event log before comparing different trajectories.
Events can move across a fixed tick boundary.

The report gives median thread nanoseconds per tick and median within-run
percentiles. The first 12,000 lunar ticks cover the same number of steps
even when touchdown moves. Each percentage compares a build with its
paired baseline before taking the median. The 95% interval uses 10,000
whole-pair resamples, following the [solo replay method](../lan/README.md#shared-solver-cost-in-solo-flight).
A zero measurement on either side leaves the ratio and interval blank.
Small cases can have fewer than 10,000 warm ticks. Treat these as controls
when assessing a performance change.

### Lunar coast windows

The [coast runs](frame-coasts-387.csv) repeat the [frame mass comparison](../../tracker/21.md#frame-mass-and-load-moments-after-a-tear)
with six fixed tick windows. The reference and candidate both start at
`8971476c`. The candidate uses the rebased load moments from `b4e4b1f4`
and the next available replay tags at the time, 389/390. It excludes the
Titan changes later shipped with those tags. To reproduce the source, run
from this checkout with `base` and `candidate` set to absolute paths to two
fresh worktrees at `8971476c`.

```sh
git diff -U1 b4e4b1f4^ b4e4b1f4 -- src ':(exclude)src/recording.rs' \
    ':(exclude)src/ground/drops.rs' | git -C "$candidate" apply -C1 -
git diff 8971476c f592fff5 -- src/recording.rs | git -C "$candidate" apply -
export RUSTC_WRAPPER=
for tree in "$base" "$candidate"; do
  (
    cd "$tree" || exit 1
    cargo build --frozen --release --no-default-features --example mission_replay &&
    mkdir -p target/reference &&
    target/release/examples/mission_replay target/reference --record-only >target/events.txt &&
    grep ContactGroup target/events.txt >target/reference/contacts.txt
  ) || exit 1
done
bin=target/release/examples/mission_replay
python3 -B benchmarks/mission/paired_replay.py target/coasts.csv \
    --compare "$base/$bin" "$candidate/$bin" \
    --reference "$base/target/reference" "$candidate/target/reference" \
    --window 23645 36709 --window 36710 38000 --window 38001 41513 \
    --window 58892 61133 --window 61875 82740 --window 83369 123300 \
    --pairs 30 --seed 21390
python3 -B benchmarks/mission/paired_replay.py benchmarks/mission/frame-coasts-387.csv
```

Collect work counts **after timing**. Apply the [counter patch](frame-coasts-work.patch)
to each of the two worktrees with `git -C "$tree" apply -C1 "$patch"`,
where `patch` is the absolute path to the file. Rebuild the same example
and run with a fresh output directory and `--record-only`. Check all five
KMR files and the lines containing `ContactGroup` against that build's
reference. The [base](frame-coasts-base.csv.gz) and [candidate](frame-coasts-candidate.csv.gz)
files contain the resulting `lune-work.csv` for each run. To sum any
inclusive interval, adjust the first and last tick in this command.

```sh
for run in base candidate; do
  gzip -dc "benchmarks/mission/frame-coasts-$run.csv.gz" |
    awk -F, 'NR==1 {for(i=2;i<=NF;i++) name[i]=$i; next}
      $1>=36710 && $1<=38000 {for(i=2;i<=NF;i++) total[i]+=$i}
      END {for(i=2;i<=NF;i++) print name[i], total[i]+0}'
done
```

Snapshots include reusable rollback buffers. The piece count sums the
number of detached bodies copied into them. Searches count attempted
pair trials, even if the trial ends early. A single debris pair means
exactly two detached objects and no pilot or companion in the candidate
set. Atmospheric steps count iterations for single-part pieces starting
inside the atmosphere, including rejected work. See the [results and
limits](../../tracker/23.md#lunar-coast-trials-after-rebasing-frame-loads).

The [model 455 follow-up](coast/) reproduces both historical work
series, aligns the changed flight events and tests copying only the
updated pose of quiet parked fragments. The patch remains offline.

## Historical recording updates

The electrical equipment catalogue update preserved the landing tick and contact log.

Earlier inputs used the catalogue with per-part shell flex
introduced at `9fae6a2`. The catalogue stamp covers the whole file,
including test parts and comments. Regeneration after that change
altered only the stamp and trailing checksum of each recording. The
seven contact groups matched that run. [Splitting a rebound at ground
impact](../encounters/README.md#ground-contact-before-a-rebound) changed the
debris events. The command recordings and landing tick remain unchanged.

The KMR v2 migration at `bde94ef` introduced KSP7 craft entries. Recording
the same five flights changed only the version byte, the embedded craft
version tags and the trailing checksums. The command bytes, contact log
and landing tick matched the KMR v1 run.

KMR v4 combines the planetary catalogue’s orbit starts with optional
boarding and EVA commands. The five reference flights start seated.
At that revision, native designs used model 3 and flights with imported parts used model 4.

KMR v5 adds fleet edits to that command stream. The five single-launch
recordings changed only in version and checksum.

KMR v6 records automatic reductions of manual physics warp. These five
flights use explicit ticks, so only their version and checksum changed.

### Rest on any hull

Models 5 and 6 use the same rest test for craft and debris. The five
recordings retain their command bytes and all 22 contact groups.
Kestrel first touches Lune at tick 1,289,096 and settles at 1,289,306,
54 ticks earlier. The other four tick counts are unchanged.

### Solid space center

Models 7 and 8 add collision surfaces to the space center. Running the
five flights above with `--record-only` preserved the command streams,
all 22 contact groups and the landing at tick 1,289,306. The model ID
and checksum changed in each recording. See the [site impact checks](../../tracker/15.md#solid-space-center)
for trajectories that deliberately hit buildings.

### Sliding on the space center

Models 9 and 10 keep track of the loaded building and vehicle shapes. The
[sliding contact check](../../tracker/15.md#sliding-on-a-rotating-building)
covers an impact that changes under this rule. The five flights above kept
all 22 contact groups, command streams and landing tick 1,289,306.
Only the model and checksum fields changed.

### Compression within a fleet

Models 11 and 12 apply the [finite contact solve](../../tracker/21.md#compression-within-a-fleet)
to an isolated pair with other craft present. The five reference flights
kept the same commands, contact log and landing tick. The new recordings
differ in the model and checksum.

### Simultaneous tank failures

Models 13 and 14 finish [all sudden failures](../../tracker/44.md#simultaneous-tank-failures)
at their original instant, including debris left behind by retired craft.
The five reference flights retained their command bytes, all 22 contact
groups and the landing tick. Only the model and checksum changed.

### Contact between two detached assemblies

Models 15 and 16 carry the [finite pressure pulse](../../tracker/21.md#contact-between-two-detached-assemblies)
across two detached bodies. The five reference flights retain their
command bytes, all 22 contact groups and the landing tick. Only the
model and checksum changed.

### Heat from tank failures

Models 17 and 18 send a share of each [tank release](../../tracker/44.md#heat-from-tank-failures)
to the ordinary part heat stores. The five reference flights retain
their command bytes, all 22 contact groups and the landing tick.
Only the model and checksum changed.

### Thermal pulses on the launch apron

Replay models 19 and 20 use the rotating facility geometry and the current pad support state when applying heat. Regenerate all five reference recordings with `mission_replay --record-only`. Relative to the preceding stock set only the model word and trailing checksums changed. All 22 contact groups were identical. The pad and hangar examples are in `cargo test --frozen --lib t06_beam_`.

### Direct structural solve for ordered stacks

Models 21 and 22 use [block elimination](../encounters/README.md#direct-structural-solve-for-ordered-stacks) for qualifying straight stacks. All five stock input recordings differ from their predecessors only in the model word and checksum. The two controlled contacts matched byte for byte. All 20 Lune debris groups retained the same body and part pairs in order. The first start moved by less than 0.1 ns, and later contacts by up to 8.513 ms. Kestrel still landed at tick 1,289,306 at 1.500019 m/s with 48.01% fuel. All 80 scheduled replays and 112 restores reproduced the revised reference across 1, 2, 4 and 8 workers.

### Repeated short contacts during breakup

Models 23 and 24 give recurring projection misses and grazing contacts shorter follow-up steps. The timing can change later wreck motion. Against `fdd36f5`, only the model IDs and checksums changed in the five recordings. All 22 contact groups matched exactly. The full run reproduced 80 schedules with 112 pre-event restores. See the [wider release sweep](../encounters/README.md#repeated-short-contacts-during-breakup).

### Terrain shadows for heat pulses

Models 25 and 26 account for terrain visibility during a pulse. The five recordings fit no emitters. Compared with `2bbedea`, their model IDs and checksums changed and all 22 contact groups matched. The [beam checks](../../tracker/44.md#terrain-shadows-for-heat-pulses) cover a timed crossing and a changing landscape.

### Pressure through a trapped fragment

Models 27 and 28 can [resolve persistent compression](../encounters/README.md#pressure-through-a-trapped-fragment) across several bodies. Re-recording with `mission_replay --cpu --record-only` preserved all five input streams and the 22 reference contact groups. Only the model identifier and checksum changed in the recordings.

### Contact identity under wear

Models 29 and 30 [retain a loaded part’s contact](../encounters/README.md#contact-identity-under-wear) through partial wear. The five command streams, all 22 groups and the order of body and part pairs are unchanged. The Lune landing remains at tick 1,289,306. Groups 18–20 involve detached parts and changed in the reference run. The first two have the same timestamps. In group 18 the reported point shifted 0.288 m and the impulse changed from 55.34 to 47.28 N·s. In group 19 it went from 97.14 to 106.70 N·s. Group 20 arrived 8.40 µs earlier with a 4.54 mm shift and an impulse within 0.4 N·s of the previous result.

### Late pressure transfer

Models 31 and 32 [check pressure one last time](../../tracker/20.md#late-pressure-transfer) after all scalar passes. Re-recording all five missions with `mission_replay --cpu --record-only` left the inputs and 22 contact groups unchanged.

### First ground impulse on the shared clock

Models 33 and 34 [retry to the first ground impulse](../../tracker/23.md#first-ground-impulse-on-the-shared-clock). Replaying the five original command streams kept all 22 contact groups and their body and part pairs. Seventeen Lune groups changed numerically. The largest time shift was 94.55 µs and the largest positional shift was 5.0 cm. Lune still landed on tick 1,289,306.

### Shelter from tank failures and charges

Models 35 and 36 account for [solid cover](../../tracker/44.md#shelter-from-tank-failures-and-charges) at each release. All five recordings retained their inputs and the same 22 contact groups.

### Pressure beside a settled vibrating part

Models 37 and 38 [isolate small residual speeds](../../tracker/20.md#pressure-beside-a-settled-vibrating-part) on an independent group when projecting a hard squeeze. The recordings kept all five input streams and the same 22 contact groups.

### Radial separators after failure

Models 39 and 40 use the [folded rail thickness](../../tracker/21.md#radial-separators-after-failure) on all contact surfaces. Compared with `7e919dc`, all five recordings differ only in model, catalogue stamp and checksum. The 22 contact groups match.

### A spinning booster against the hangar

Models 41 and 42 refine the [support interval on a wall](../../tracker/23.md#a-spinning-booster-against-the-hangar) during fast rotation. All five command streams and the 22 contact groups match `1f92b12`.

### Pressure through touching passive parts

Models 43 and 44 propagate [pressure through contacts](../../tracker/20.md#pressure-through-touching-passive-parts) which previously carried no load. The command streams and 22 mission contact groups match `fa36ee7`.

### Pressure beside a passing column

Models 45 and 46 use swept hull bounds when a nearby coasting ship overlaps the broad phase of a finite contact. A third possible strike still returns control to the impulse solver. Models 43 and 44 have their own save directories. The five recordings keep their commands, times and contact groups. Only the version and checksum bytes changed.

### Tank wall against a rectangular edge

Native 47 and imported 48 use a direct radial witness for contact between a cylinder wall and a box. A different point of contact changes torque and the subsequent path of the debris. The five saved inputs and 22 contact groups agree with models 45 and 46. The version and checksum fields change. Keep the flight slots separate.

### A positive gap below the rounding reserve

Models 49 and 50 keep the same command streams and 22 recorded contact groups. The convex cast can now finish at a grazing edge whose positive lower distance bound is smaller than the rounding reserve. The playback headers and checksums change.

### Bulk acceleration through a flexing origin

Models 51 and 52 separate the shift from burning fuel from the motion of a bending part. The five command streams remain identical. Lune still lands at tick 1,289,306. Compared with model 49 the first 20 Lune groups retain the same body and part pairs within 27 µs of their earlier times. The two fragments numbered 3 and 5 touch once more at 21,464.737631 s, 1.69 ms after their previous contact. The closing and impact groups are unchanged.

### A long pipe beside a tilted fitting

Models 53 and 54 require the penetration of a cap against a box to be supported by the other five faces. A long pipe can pass beside a fitting while the end projects inside a distant plane. The five command streams, 23 contact groups and Lune landing tick remain unchanged.

### Sliding contact inside a micrometre gap

Models 55 and 56 carry a verified narrow gap into the endpoint constraint for a slow, loaded slider. Only additional compression from the shared solve can produce a reaction across that gap. The five command streams and 23 contact groups match model 53.

### Contact during an internal vibration

Models 57 and 58 include interior turns of a vibrating attachment on a coasting assembly. The five input streams and both controlled contact groups are unchanged. The two last Lune fragments (3 and 5) now produce 50 contact records instead of 16. The eight preceding fragment records retain their body pairs. Total dissipation across all lunar contacts went from 3,570,885 to 3,569,648 J. The flight settles at tick 1,289,306 with a touchdown speed of 1.500019 m/s and 48.01% fuel.

### Curved retry at a loaded rim

Models 59 and 60 use the curved sweep on a short loaded chord that cannot resolve its first instant. This can change later collisions in a breakup. All five recordings kept the same commands and all 57 contact groups matched the previous build.

### Pressure through a longer stack

Models 61 and 62 allow more faces in one group to carry extra pressure. Breakups with a large number of simultaneous contacts can diverge. All five recorded command streams and all 57 contact groups stayed unchanged.

### A stack separator across a building edge

Models 63 and 64 allow a fixed building edge to support a round cap along its clipped chord. This changes some ground breakups. All five command streams and all 57 contact groups remained identical.

### Sideways motion during compression

Models 65 and 66 transfer impulse along the moving contact line and follow a partly engaged cap as it turns. Oblique rendezvous can exchange spin over a finite pulse. The five recordings retain their original commands and all 57 contact groups.

### Resolving tiny gaps between tilted rims

Models 67 and 68 refine a separating plane when the distance range would stall a near-grazing sweep. The five input streams and 57 recorded contact groups are unchanged. All 80 schedules and 112 restores agreed.

### Sweeping two turning rims

Models 69 and 70 use the curvature of two rims to place a short intermediate probe during a slow sweep. The five recorded command streams and 57 contact groups were unchanged. All 80 schedules and 112 pre-event restores agreed.

### Folding on touchdown

Models 71 and 72 include permanent shortening of engine bells and tank walls. The part catalogue checksum changed with the two new travel settings. The five input streams and all 57 contact groups are unchanged. All 80 schedules and 112 pre-event restores agreed.

### Collision timing during a fold

Models 73 and 74 keep the mass centre and elastic motion continuous over the approach to a ground strike. A folding shell changes shape at that event. The five input streams and all 57 contact groups are unchanged. The reference flights passed all 80 schedules and 112 pre-event restores.

### Rolling contact after a brief unload

Models 75 and 76 allow very short returns to a loaded rim within the ground response tolerance. All five input streams and 57 contact groups are unchanged. All 80 schedules and 112 pre-event restores agreed.

### Crush work between hulls

Models 77 and 78 apply axial deformation at shared encounters and account for the change in spin energy. All five input streams and 57 contact groups are unchanged. All 80 schedules and 112 pre-event restores agreed.

### Rolling past a facility edge

Models 79 and 80 advance loaded hulls on a turning facility contact plane where the inward motion fits the existing tolerance. The five input streams and 57 contact groups are unchanged. All 80 schedules and 112 pre-event restores agreed.

### Shared landing loads

Models 81 and 82 allow parallel shell ends to share a collapse stroke and distinguish axial from lateral booster wear. All five input streams and 57 contact groups matched over 80 schedules and 112 pre-event restores.

### Short chords between turning rims

Models 83 and 84 probe shorter intervals between close turning pieces before retrying the fleet. All five input streams and 57 contact groups matched over 80 schedules and 112 pre-event restores.

### Tank walls on the ground

Models 85 and 86 retain side dents when crumpled tanks separate. The five mission input streams and 57 contact groups matched over 80 schedules and 112 restores. KFS v8 includes both transverse offsets.

### Resolve shallow overlap between two rims

Models 87 and 88 accept a shallow rim overlap when a converged witness lies inside the opposite solid. The five reference recordings change only in the model word and checksum. All 80 schedules, 112 pre-event restores and 57 contact groups agree.

### Ground clearance immediately after a fold

Models 89 and 90 restore ground and building clearance immediately when a bearing shell folds. Only the model and checksum fields change in the five recordings. All 80 schedules, 112 pre-event restores and 57 contact groups agree.

### Rim inside a cap

Models 91 and 92 recognize the nearest face of a rim just inside another component when the distance simplex still spans zero. All five command streams and 57 contact groups replay unchanged.

### Folding booster fins

Models 93 and 94 fold fixed booster fins inward on ground strikes. KFS v9 checks all three strokes on the active craft and detached pieces. The five command streams and both controlled encounters match. During Lune descent the released parts now start nine contacts in six groups. The first three groups are unchanged. Landing remains at tick 1,289,306 at 1.500019 m/s with 48.01% fuel remaining. All 80 schedules and 88 pre-event restores matched.

### Alternating contacts in a short sweep

Models 95 and 96 use a shorter trial after two small advances without a new impact or cut. All five command streams and eight contact groups remain unchanged.

### Booster casing dents

Models 97 and 98 let ground strikes dent the [side of a booster](../../tracker/14.md#booster-casing-dents). The five command streams, first three contact groups, both controlled collisions and Lune landing at tick 1,289,306 are unchanged from 73bbbaa. Later collisions among discarded stages changed. The contact reference now contains 29 Lune groups and two controlled ones.

### Capsule shoulder

Models 99 and 100 let a [capsule shoulder](../../tracker/14.md#capsule-shoulder) buckle on a side impact and limit how far a fast strike can pass through a yielding shell. Compared with d3a2475 all five recordings keep their command bytes, all 31 contact groups and the same touchdown tick.

### Side dents between vehicles

Models 101 and 102 let the side wall of a tank, motor or pod absorb work in a collision with another vehicle. The five command tapes regenerate exactly. The pilot still lands on Lune at tick 1,289,306. The [reference](contacts.txt) first changes at group 19 when discarded bodies 3 and 5 meet again. There are 26 groups of debris contacts and two controlled encounters. Both controlled encounters match model 99.

### A rupture at the start of a tick

Models 103 and 104 complete a normal tick when a burst at the initial epoch removes control. Warp still stops at the impact. All five command tapes regenerate exactly. The contacts are unchanged from model 101.

### Collapsible fittings

Models 105 and 106 let configured fittings fold under brief loads and preserve the original pull-out limit. All five command tapes regenerate with the new model and catalogue checksum. The Lune run lands at tick 1,289,306. Discarded bodies 1 and 2 first meet at 21,464.3804 s. There are 23 [groups of debris contacts](contacts.txt). The two controlled encounters still match model 103.

### Folding control fins

Models 107 and 108 use the new fin strokes and steering authority. KFS v10 retains the fourth stroke in the checkpoint comparison. All five tapes, 25 contact groups, 80 schedules and 92 restores matched. The Lune landing still occurs at tick 1,289,306.

### Repeated folding under pressure

Models 109 and 110 accumulate fractional fin work and update the booster case in wider bands. All five input streams match model 107. During the Lune descent the first 11 debris groups agree. The remaining sequence between bodies 2 and 4 has ten groups instead of twelve. Both controlled collisions match byte for byte. All 80 schedules and 96 pre-event restores reproduced the 23 groups. Touchdown remains at tick 1,289,306.

### Fin strikes between vehicles

Models 111 and 112 fold the specific fin struck by another craft or fragment. Only the model word and final checksum changed in the five input recordings. The 23 reference contact groups and Lune landing tick 1,289,306 matched across 80 schedules and 96 pre-event restores.

### When a folding fin reaches the casing

Models 113 and 114 transfer load to the casing when a fixed fin cannot fold by another contact skin. The five command streams, 23 contact groups and Lune landing tick 1,289,306 matched model 111 across 80 schedules and 96 pre-event restores.

### When a flexible part withdraws from a wall

Models 115 and 116 limit retries when a flexible part withdraws from a building contact. The changed advances can move later impacts. The stream layout is unchanged.

### Limit withdrawal retries to open wall gaps

Models 117 and 118 give already overlapping wall contacts their regular starting-overlap response. Only positive gaps use the tighter withdrawal probe.

### Oblique rim against a tapered shell

Models 119 and 120 solve an oblique rim against a tapered wall from the two support points. The five recordings retain the same commands. Regenerate the contact reference with `mission_replay`. The same 25 contacts occupy 23 groups. In the Lune flight the largest timing change from model 117 is 0.575 µs. Landing remains at tick 1,289,306.

### Vale’s equatorial plane

Models 121 and 122 align the planetary reference plane with Vale’s equator and Lune’s orbit. Solar illumination and interplanetary encounters use the new geometry. All five command streams, the contact log and the landing tick match model 119.

### Retreating flexible parts beside walls

Models 123 and 124 use the material point's velocity to classify repeated building contacts on a flexing frame. All five flights replay with unchanged controls, event groups and landing tick. Only the model and checksum differ.

### Reaction inside a bursting assembly

Models 125 and 126 apply equal and opposite internal impulses along the same line when a tank bursts against an attached part. Neighboring bodies still receive pressure and ejecta. The five recordings keep all commands, event groups and the landing tick. Only model and checksum fields change.

### Full bore connections in a stack

Models 127 and 128 give ordinary axial connections the same yield load as their surrounding wall. The five command streams and the two fleet contact groups are unchanged. Regenerate `contacts.txt` with `mission_replay`. During the Lune descent the spent stage produces 67 contacts in 57 groups, up from 23 in 21. None touch the pilot. Landing remains at tick 1,289,306.

### Nose collapse and crushed fuel tanks

Models 129 and 130 let a pod absorb nose-first work and a tank rupture at the end of its stroke. The catalogue checksum changes. Regenerate all five tapes and `contacts.txt` with `mission_replay`. With the new radial seats in 648a7af, both model 127 and model 129 land at tick 1,289,301 and report 52 contact groups. Compared on that same geometry, only the impact pair’s dissipated work changes, by 0.000011 J. All command edges and contact times match.

### Clearance against launch site walls

Models 131 and 132 constrain the shift that resolves a vehicle overlap by the remaining gap to nearby site walls and roofs. Velocity, wear and heat still depend on real contact.

### Bearing changes during an existing overlap

Models 133 and 134 resolve changes of support face across the short elastic transition when two withdrawing surfaces remain compressed. Models 131 and 132 can stall in that state.

### Support on one spinning rim

Models 135 and 136 keep a single rolling rim in the support solve over a brief unload when its clearance stays within a micron at both ends and halfway. A second possible contact still forces a full search.

### Physics warp through contact

Models 137 and 138 allow manual physics warp down to the surface and through impacts. Regenerating the five recordings changed only the model and checksum. The contact log matched and Kestrel settled on Lune at tick 1,289,301.

### Tearing a tank across its wall

Models 139 and 140 let a continuous inline tank tear where its bending load exceeds that at the joint. Both sections keep their share of mass and contact geometry. KFS v13 checks the retained side. The five tapes and the contact log replay unchanged apart from model IDs and checksums.

### Continuous hull motion as fuel escapes

Models 141 and 142 preserve the deformed frame when venting or rupturing a tank. The Lune trip lands on tick 1,289,301 at 1.500019 m/s with 48.0116% fuel. The first four collision groups still match. Subsequent Lune debris now makes 60 contacts in total, one more than before. No group involves the pilot in this mission. The closing and impact groups are unchanged. Regenerate `contacts.txt` and the five model IDs and checksums.

### Refining the first ground hit on a detached stage

Models 143 and 144 refine a close ground deadline on the affected fragment before recasting the full trial. All 151,200 ticks in the standard and scale crash runs matched the preceding model, as did the mission contact log.

### Absorbing impacts on failed hardware

Models 145 and 146 remove elastic return when either colliding skin has failed. This also applies to ground and wall impacts, including simultaneous contact. The Lune replay now has 37 contacts between detached pieces and the same 1.500019 m/s landing. Two independent recordings agreed on all 34 contact groups across the five tapes.

### Stopping an approach at the first ground impulse

Models 149 and 150 end the encounter sweep at a new ground impulse. A trial no longer flies through subsequent bounces before comparing the first strike with the other bodies. All 34 contact groups in the mission suite still match.

### Comparing the seam and the wall at their own diameters

Models 151 and 152 evaluate continuous stack connections and adjacent walls with the same stress law. A taper uses its own bore at each station. The reference Lune flight retained its touchdown and completed with 30 contacts between released pieces.

Models 153 and 154 remove integral fins from stock engines and boosters. Kestrel carries six mounted fins and two spring radial decouplers. The solids separate at tick 6,824 and the core at tick 65,892. Regenerate the five recordings and contact log together.

### Letting vented fuel carry away its share of a pending impact

Models 155 and 156 reduce the unfinished translational impulse and work at each draining tank in proportion to the retained mass. The Lune mission keeps the same landing and contact counts. Contact impulses in the Lune descent have changed.

### Sharing a sliding load across the rim of a shell

Models 157 and 158 can carry pressure across two adjacent bands on the same revolved shell during a short slide. Five mission tracks and all six recorded collisions agree with 155 after changing the model stamps.

### Tearing through a tapered adaptor

Models 159 and 160 allow a native radius adaptor to tear through the wall between its collars. The five scheduled missions and six contacts reproduce the previous recordings after restamping.

### Rolling resistance on terrain

Models 161 and 162 increase [rolling resistance](../../tracker/15.md#rolling-resistance-on-terrain) for round hulls and fixed wheels. Only the model and checksum changed in the five mission recordings. All six contact groups matched model 159.

### Progressive ground collapse

Models 163 and 164 apply the contact impulse immediately and advance axial deformation through elapsed physics time, including on detached stacks. An engine can fail while its nozzle retains its actual shape. The five reference flights retain their inputs and all six recorded contacts. The Survey Plane short hop also uses this model.

### Compaction after tank rupture

Models 165 and 166 keep a pressure vessel's original travel to rupture and allow the wall to fold further at reduced resistance. A tank that already leaked or burned can expel its remaining mixture when crushed. A zero-time contact recheck leaves a moving fold in progress.

### Configurable wing planforms

Models 167 and 168 store the wing geometry and movement setting in KSP10 designs. [Sweep and taper](../air/README.md#configurable-wing-planforms) change the loads on Kestrel's fins. Regenerating the five tapes gives two contacts between discarded parts during descent. Kestrel lands on Lune at tick 1,288,104 at 1.504598 m/s with 48.0442% fuel. All 80 scheduled runs and 84 pre-event restores agreed.

### Stock part scale

Models 169 and 170 use the [new stack diameters and lengths](../../tracker/13.md#stock-part-scale). The narrower vernier craft starts closer to its target. The stock mission and the Survey short hop use the 55° adaptor.

### Side collapse of pods and liquid engine mounts

Models 171 and 172 share broadside ground loads across flush shell contacts. Pods can fold along their taper. The cylindrical engine mount deforms around the bell. Ground dents beyond the initial crease develop over time. Check the cabin, tank and engine together with `cargo test --lib t05_side_collapse`. Five Lune debris contact times changed. A second run reproduced all ten contact groups and all five input files.

### Capsule floor and oblique impacts

Models 173 and 174 let a nose or exposed floor load the cabin. A glancing ground strike splits its available work between shortening and a sideways dent. The first stroke folds the upper frame, then the buckled shell can compact further. The five command tapes and all ten contact groups replayed exactly with the new model IDs.

### Sweep, wave drag and leading-edge vortices

Models 175 and 176 use [leading-edge flow](../air/README.md#sweep-across-the-sound-barrier) for mounted wings and fins. Regenerating all five tapes put the second separation at tick 65,840, the Lune crossing at 993,154 and the first debris contact at 1,286,157. The landing moved seven ticks later. The [Survey hop](../spaceplane/README.md) was also regenerated.

### Stock propulsion and mass

Models 177 and 178 use the revised [part ratings](../../content/parts.toml). With the solids limited to 80%, Kestrel releases the boosters at tick 3,167 and the core at 63,783. It enters Lune's sphere at 1,038,783. The released hardware makes no mutual contact on this flight. The [descent window](FRAMES.md) now checks the first braking pulse at tick 1,322,135. The [Survey hop](../spaceplane/README.md) uses the new forward fuel load.

### Crushing against buildings

Models 179 and 180 limit inward speed during end-on collapse against a building to the wall sweep allowance per material step. The first impulse transfers the excess momentum and the paid stroke continues over subsequent steps. This changes the trajectory at a loaded wall. The recording and flight layouts are unchanged.

### Progressive collapse between vehicles

Models 181 and 182 let impacted shells continue folding after the impulse. A pressure pulse reaches the structure immediately. End crush then travels through the stack, and a lateral hit pushes the casing inward over time. Before accepting the stroke the solver checks the energy needed to spin both the first crease and the fully folded shape at fixed angular momentum. The impact ledger uses the spin change at contact.

### Keep capsule damage on the struck end

Models 183 and 184 track the part of a capsule’s shortening that came from a floor strike. Both ends use the same crush limit. A floor strike shortens the cone while preserving the narrow top. Only the part of the stroke from a nose hit widens the cap, including when that pod hits another vehicle.

### Fin contacts on tapered shells and rims

Models 185 and 186 solve a fin corner on a sloping wall and a fin edge on a circular rim using both support planes. The contact normal and lever arm can change in a grazing strike. An uncertain fit still goes through the general convex solver.

### Stiff heat exchange

Models 187 and 188 finish a thermal step when the temperature reaches floating-point equilibrium. The five mission tapes changed only in the model and checksum. The contact log and all five Kestrel event ticks matched.

### Stable flight for a released wing

Models 189 and 190 use the tapered plate inertia of each wing about its mounting station, including sweep. Both piloted and released hardware sample air loads sooner when a light panel would turn through a large angle or overshoot its damping impulse. Kestrel now lands three ticks later with the original commands. The other five stock recordings change only in model stamp and checksum. Old flights remain in their own model directories.

### Aster wheel authority

Models 191 and 192 reduce [Aster’s built-in wheel torque](../../tracker/22.md#aster-wheel-authority). Kestrel drops the solids at tick 3,167, releases the core at 66,444, crosses to Lune at 1,313,465 and starts descent braking at 1,597,146. The two encounter contact records match model 189. All six recordings, including the [Survey short hop](../spaceplane/README.md), use the new stock catalogue stamp.

### Dormancy for grounded contact groups

Models 193 and 194 let quiet stacks go to sleep on rotating ground and wake together after a hit or loss of support. Parallel round tanks share their resting load between the ends of the overlap. These changes can alter later contact times. Models 191 and 192 keep their own save directories.

### Engine thrust vectoring

Models 195 and 196 apply [vectored thrust](../../tracker/22.md#engine-thrust-vectoring) at each motor mount. Kestrel drops the solids at tick 3,167 and releases the core during ascent at 22,076. Pico finishes the parking orbit and flies the transfer. Lune entry occurs at 1,078,204 and descent braking begins at 1,361,812. Both encounter records match model 193. The [Survey hop](../spaceplane/README.md) uses the elevons to pitch with a fixed Breeze nozzle.

### Tracking station clock

Models 197 and 198 allow the [tracking station](../../tracker/32.md#tracking-station-map-and-time-warp) to advance a fleet even while its last craft is held on the launch clamp. The five mission recordings and [Survey hop](../spaceplane/README.md) have the same inputs as model 195. Only the model number and trailing checksum changed.

### Reuse the structural solve on branching airframes

Models 199 and 200 reuse the structural response matrix over equally spaced substeps on branching vehicles. Each result must pass the original force and moment check. With fewer retries at shorter steps, Kestrel releases its core at tick 21,991, enters Lune at 1,077,816, starts descent braking at 1,361,423 and lands at 1,372,781. The commands are unchanged. The Lune recording has a new endpoint and the [capture windows](checkpoint_images.py) follow the new events.

### Grazing encounters under steady thrust

Models 201 and 202 include the first change in acceleration as a powered craft or fragment loses propellant during a vacuum sweep. The reference commands and contact order are unchanged. All 80 schedules and 84 pre-event restores agree.

### Control surface rate damping

Models 203 and 204 account for [aerodynamic steering torque](../../tracker/32.md#fin-rate-damping) when damping body rates. The five mission recordings keep their input streams, event ticks and contact payloads. The Survey short hop also keeps its commands.

### Carry pressure through successive impacts

Models 205 and 206 retain a loaded face for up to 1/480 s when another vehicle interrupts the pressure. Each reuse checks the current face, normal and gap. After repeated trials on three or more loaded pairs, the next prediction spans at most one structural response step. See [the crash checks](../../tracker/23.md#carry-pressure-through-successive-impacts).

### Settle rocking hardware on the ground

Models 207 and 208 include all supports reached during a shallow step of sustained ground contact. The guided Kestrel reached rest at tick 1,372,728, 53 ticks sooner. Touchdown speed, fuel, peak load and recorded inputs were unchanged. See [the contact checks](../../tracker/20.md#settle-rocking-hardware-on-the-ground).

## Tank release timing

The reference includes the tank damage and release timing changes through
`1bc3472`. Comparing with `f2c468e` preserves all five input files, nine
groups and the order and identities of the 12 colliding pairs. The only
changed lines are the last two Lune debris contacts between bodies 3 and
4, parts 8 and 7. They arrive 18.13 and 18.38 µs later. The changes are bounded by
10.22 mm in position, 0.051 m/s in closing speed, 480 N·s in impulse
and 13.1 kJ in dissipated energy. These rounded bounds describe that
comparison. The command above still compares every byte.

The release build at `85af8b3` reproduced the new log and landed on tick
1,289,236 at 1.502735 m/s with 48.0162% fuel. All 80 scheduled runs and
88 restores matched.

## Driven rotation timing

The [revised turn integration](../orbit/README.md#driven-turns-and-free-tumbling) advances the same controls to touchdown at tick 1,289,230, six ticks earlier than `6a0f7a2`. All five previous recordings still replay to their original endpoints. Only the Lune recording's final tick count and checksum changed. The command bytes are identical.

The nine contact groups keep the order and identities of all 12 pairs.
The two controlled encounters are unchanged. Across the ten Lune debris contacts, the largest differences are 108 µs in time, 61.54 mm in position, 0.089 m/s in closing speed, 134 N·s in impulse and 6.05 kJ in dissipated energy. All 80 scheduled replays and 88 checkpoint restores reproduced the revised reference. [Saving and restoring](FLIGHT.md) at ticks 1,289,229 and 1,289,230 reproduced the frame data and rendered pixels byte for byte.

On the M3 Max, four alternating release runs per build using the command
above with `--cpu --record-only` gave median thread CPU totals of
4.301 and 4.235 s for Kestrel. Run-to-run variation exceeded the
difference. From tick 1,287,532 through touchdown the median rose
from 100 to 115 ms in total. The different debris trajectories affect
the amount of contact work in that interval.

## Tumbling debris

[Tracking the changing rotation axis](../encounters/README.md#tumbling-twin-tanks)
on a rigid coast kept the five recordings byte-identical and preserved
all nine contact groups and 12 pairs in order. Comparing with `1dc6945`,
the six changed Lune impact times moved by at most 2.781 µs. The largest
changes were 1.52 mm in position, 0.00145 m/s in closing speed, 2.16 N·s in
impulse and 51 J in dissipated energy. The older and newer part catalogue
loaders both reproduced the same contact log before the turn correction.

## Elastic debris

Tracking [the onset of weld flex](../encounters/README.md#first-contact-under-flex)
adds one contact point for bodies 1 and 2 within the third debris group
on descent. The seven debris groups retain their order. The four other
recordings and the controlled encounters match `75aa5b8`. Only the
end tick and checksum changed in the Lune recording.

At tick 1,287,450, branch the flight and remove the distant stage in the
copy. Its breakup over 55 km away makes guidance run extra times on the
original branch. Both landers first touch at tick 1,288,793, within
3 nanometres per second of the same speed. The original settles at
1,289,232 and the isolated lander at 1,289,239. This difference measures
sensitivity to the length of a physics step during independent events.

## Pressure-dependent engine performance

The stock motors now lose thrust in atmosphere at the same propellant flow.
The reference run with `--cpu --record-only` landed Kestrel 118 ticks later,
with 20 contact groups among the released parts. The orbital encounters
kept their tick counts and contact payloads. All five files carry the new
catalogue stamp. The historical timings below use an earlier version.

## Independent descent

On [a clear pilot path](../../src/intercraft.rs), advance the active craft
once over an ordinary control interval. Keep that result private. The
detached bodies may need shorter steps for impacts, a fracture or a
rebound. Check every new track against the pilot's whole sweep. If a
possible interaction appears, discard the trial and its events and
repeat on the common clock. Target tracking, shared supports, tank
ruptures and warp still use that clock.

Run `cargo test --locked --lib t05_debris_ricochet`. Two dry tanks approach one another on paths that clear a powered stack. From 1 km away the
stack's state matches a solo burn. From 9 m away a scattered tank reaches
the stack. Both impact records, the time, position, velocity and angular
momentum match a direct common-clock solve including the fuel pulse.
Stepping again continues the wreck.

On the pressure-dependent engine model, clone the guided flight after
tick 1,287,750 and clear the debris list and target in the copy. Check
position, velocity, attitude, momentum, fuel, throttle and status on
every following tick. The original flight resolved distant impacts over
55 km away. Both vehicles first touched down at tick 1,289,096 and
settled at 1,289,360. They matched exactly across all 1,610 ticks.

At `fa09722`, repeatedly updating the pilot on the debris clock changed
the lander's position by up to 12.32 mm and advanced settling by ten
ticks. Only the final tick and checksum of `lune.kmr` changed. All 22
contact groups and the other four recordings matched byte for byte.

For the [crash sweep](../encounters/README.md), compare a clone before
each tick with a second clone forced onto the common clock. At the first
changed tick in 17 runs, the debris kinematics and collision records
matched in all 17. In 15 cases the pilot matched a third, solo clone
exactly. In the other two cases, tank explosions split the interval.
Both clocks reached the same unresolved ground approach in the steered,
powered release at tick 115 of the two-booster configuration, 345 ticks
into the run. Check that case separately.

Models 321 and 322 use the [Mach-dependent pressure line and high-speed
lift law](../air/README.md#sweep-across-the-sound-barrier) on the Saturn
first-stage fins. The new ascent changes the spent-stage trajectory and
the guidance commands. The cut at tick 9,112 is unchanged. Subsequent
cuts occur at ticks 41,669 and 58,891. The flight log records 20 debris
contact groups. Closing and Impact each add one.

Models 323 and 324 include [aerodynamic steering for Stability](../air/README.md#powered-supersonic-flight) and the stock Spear engine. Against model 321 the five mission tapes and the short hop change only in model ID, catalogue stamp and checksum. The recorded controls, event ticks and all 22 contact groups match.

Models 325 and 326 [integrate wing volume across overhangs](../air/README.md#supersonic-fuselages). The five mission tapes and the short hop retain their controls and event ticks.

Models 327 and 328 [keep pressure through rebound on branching frames](../encounters/README.md#pressure-on-branching-frames). The five mission tapes and the short hop change only in the model ID and checksum. The six lunar event ticks and all 22 contact groups match model 325.

Models 329 and 330 add [retractable aircraft wheels](../air/README.md#powered-supersonic-flight). KSS v35 distinguishes wheel and leg linkages in the saved contact geometry. The five mission tapes and short hop change only in model, catalogue stamp and checksum. The six lunar events and all 22 contact groups still match.

Models 331 and 332 add [pitch moments from section camber](../air/README.md#camber-and-trim). KSS v36 includes both baked moment coefficients. The six recordings change only in model ID and checksum. All six lunar events, all 22 contact groups and the 14 Metal checkpoint pairs match.

Models 333 and 334 use [mapped terrain](../../content/terrain/README.md). All six input streams retain their commands. The lunar flight now ignites for descent at tick 83,363 and ends twelve ticks earlier. The discarded Earth stages have six contacts in four groups. Both controlled contact payloads are unchanged. The KMR v12 layout stays the same.

Models 335 and 336 resolve [temperature within parts](../../tracker/42.md#temperature-within-a-part). KSS v37 stores eight temperatures per member, material conductances and connections between facing regions. The six command streams and lunar event ticks are unchanged. The discarded stage reaches its heat limits earlier. Its contact payloads change, with the same six contacts in four groups. Both rendezvous groups match.

Models 337 and 338 preserve the [inboard and outboard heat loads on wings](../../tracker/42.md#heating-along-a-wing). The six command streams, lunar event ticks and two encounter payloads are unchanged. The four contact groups on the discarded stage have new measurements. KSS remains at v37.

Models 339 and 340 reuse the [large frame vibration solve](../../tracker/20.md#vibration-after-rebound) after contact. The five mission tapes and the short hop differ from model 337 only in the model ID and checksum. The six contact groups are unchanged.

Models 341 and 342 check [Swift wheel clearance](../../tracker/31.md#swift-wheel-clearance-31-s8) during deployment. The five mission tapes and the short hop differ from model 339 only in the model ID and checksum. The six lunar event ticks and six contact groups are unchanged.

Models 343 and 344 use [Cassini stereo on Iapetus](../../content/terrain/iapetus.md#game-terrain). All six recordings change only in the model ID and checksum. The six lunar event ticks and all six contact groups match model 341.

Models 345 and 346 refine [powered foot contact](../../tracker/40.md#powered-foot-convergence-40-s1) on a vibrating frame. Only the model ID and checksum change in the five mission tapes and the short hop. The six contact groups and all six lunar event ticks match model 343.

Models 347 and 348 track [loaded sliding caps](../../tracker/21.md#sliding-contact-with-a-full-t-22-21-s4) through release. Only the model ID and checksum change in all six stock recordings. The six contact groups and six lunar event ticks match model 345.

Models 349 and 350 use [SLDEM2015 and Kaguya at the lunar landing site](../../content/terrain/landing.md). The guided descent starts at tick 83,357 (six ticks earlier) and ends 70 ticks later than on model 347. The six command streams and six contact groups are unchanged.

Models 351 and 352 adapt [pressure and rebound timing](../../tracker/20.md#60-hz-fleet-recovery) for large assemblies. The five mission recordings and the short hop change only in model ID and checksum. All six contact groups and six lunar event ticks match model 349.

Models 353 and 354 split [vibration energy on gentle contact](../../tracker/20.md#gentle-contact-on-large-frames) equally when either frame has at least 32 members. All six recordings changed only in the model ID and checksum. The six contact groups and six lunar event ticks match model 351.

Models 355 and 356 measure [pressure between unequal tilted caps](../../tracker/21.md#height-across-unequal-tilted-caps-21-s6) at their overlap. The Saturn recording selects warp at tick 36,710, one tick later than model 353. Moon entry moves to 61,117, descent ignition to 83,343 and touchdown to 123,324. All three staging ticks and the four debris contact groups retain their order. The other five recordings change only in the model ID and checksum.

Models 357 and 358 [resolve nozzle motion during close encounters](../../tracker/11.md#contact-while-a-nozzle-turns). Compared with model 355 the six command streams and contact log are unchanged. The Saturn recording now reaches the Moon at tick 61,118, starts its descent burn at 83,352 and lands at 123,354. The three stage cuts keep their original ticks.

Models 359 and 360 keep the [rim of a releasing disk](../../tracker/21.md#following-a-rim-across-updates-21-s7) attached to the same collision report between simulation advances. KSS v39 and ALC v3 store the active contact time, body slots and features. All six recordings change only in model and checksum. Contact groups and lunar events match model 357.

Models 361 and 362 [preserve spin energy](../../tracker/21.md#spin-during-position-correction-21-s5) while correcting an overlap at the end of pressure contact. Relative to model 359, the six recordings change only in model and checksum. Contact groups and lunar events are unchanged.

Models 363 and 364 share the [sloping wall geometry](../../tracker/13.md#welds-between-tapered-tanks) between weld placement and bearing contact. KSS v40 and ALC v4 store the radius slope for each tank panel. All six KMR v12 recordings change only in the model ID and checksum from model 361. The contact log and all six lunar event ticks match.

### Fittings on a torn tank

Models 365 and 366 use the [surviving tank volume](../../tracker/21.md#fittings-on-a-torn-tank) to place the cut and evaluate each fragment’s inertia. The six KMR v12 recordings differ from model 363 only in the model ID and checksum. All six lunar event ticks and the contact log match.

Models 367 and 368 follow [approaches that reverse under drag](../../tracker/11.md#close-passes-under-drag-11-s2). A clear start and a clear endpoint can bracket a short impact. The six reference flights keep the same commands and event ticks.

### Bearing after a tank tears

Models 369 and 370 [shorten the load-bearing wall](../../tracker/21.md#bearing-after-a-tank-tears) on each side of a transverse cut. The saved panel already carries its centre, slope, radius and half-length. All six KMR v12 recordings retain the model 367 command bytes. The six lunar events and the contact log are unchanged.

Models 371 and 372 [interpolate drag during short trials](../../tracker/20.md#drag-during-short-contact-trials) on large, slow bare hulls. All six KMR v12 recordings retain their model 369 commands. The lunar event ticks, six contact groups and short hop replay matched.

### Mercury longitude

Models 373 and 374 [register Mercury ground heights](../../tracker/51.md#mercury-longitude-registration) with the camera mosaic. All six KMR v12 files differ from model 371 only in the model ID and checksum. The event ticks and contact groups are unchanged.

### Velocity of a detached shell section

Models 375 and 376 [transfer local motion using the mass centre and inertia of a detached tank or adapter section](../../tracker/21.md#velocity-of-a-detached-shell-section). All six KMR v12 streams keep their model 373 commands. The lunar event ticks and the contact log match. The flight and world save layouts are unchanged.

### Mass and heat at an adapter tear

Models 377 and 378 [divide a tapered adapter at mid-length and conserve mass and heat on both sides](../../tracker/21.md#mass-and-heat-at-an-adapter-tear). All six KMR v12 streams keep their model 375 commands. The lunar event ticks and the contact log match. The flight and world save layouts are unchanged.

### Beam power through a fracture

Models 379 and 380 [recast a thermal beam at a fracture](../../tracker/21.md#beam-power-through-a-fracture). All six KMR v12 streams keep their model 377 commands. The lunar event ticks and the contact log match. The flight and world save layouts are unchanged.

### Cooling a torn shell

Models 381 and 382 [use each section’s exposed ends and remaining length for heat transfer](../../tracker/21.md#cooling-a-torn-shell). All six KMR v12 streams keep their model 379 commands. The lunar event ticks and the contact log match. The flight and world save layouts are unchanged.

### Sliding approaches in air

Models 383 and 384 [check the closing speed across facing end caps](../../tracker/11.md#sliding-across-a-tank-cap-11-s3) when the tanks also slide past one another. The six KMR v12 recordings keep the same commands as model 381. Only the model ID and checksum changed. The event ticks and contact groups match.

### Limits after a collision

Models 385 and 386 [release a drag step limit](../../tracker/11.md#after-an-impact-in-air-11-p1) when the collision brings the two limiting bodies to the same velocity within the collision skin. The six KMR v12 recordings retain their model 383 command streams and event ticks. Only the model IDs and checksums changed.

### Cross-build replay through contacts

Models 387 and 388 use the [same contact pulse integral, shoulder geometry and small fuel burn series](../../tracker/50.md#trace-the-first-differing-checkpoint-across-cpu-architectures) on the host, guests and in solo flight. All six KMR v12 tapes retain their model 385 commands. The lunar contact groups retain their order with changes to the last digits of the payloads. Moon entry moves to tick 61,117, descent ignition to 83,347 and touchdown to 123,344. The file layouts are unchanged.

### Lakes and seas on Titan

Models 389 and 390 use [Cassini shoreline polygons](../../tracker/51.md#shorelines-in-flight-and-orbit) to distinguish low dry ground from liquid on Titan. The six KMR v12 recordings retain their model 387 command streams. Only model IDs and checksums changed. The lunar event ticks and contact log match.

### Frame mass and load moments after a tear

Models 391 and 392 [use the surviving shell’s mass centre and inertia for structural loads and contact moments](../../tracker/21.md#frame-mass-and-load-moments-after-a-tear). Compared with model 389, Saturn selects warp one tick earlier, at 36,709. The other five KMR v12 files keep their inputs. The stage ticks are unchanged. Moon entry moves to tick 61,133, powered descent to 83,368 and landing to 123,388. The six contact groups keep the same part pairs. The flight and world save layouts are unchanged.

### Light pulses on large branches

Models 393 and 394 [group vibration steps](../../tracker/20.md#light-pulses-on-large-branches) during gentle contact on large, intact branches. Both keep the full bulk impulse and torque. The six KMR v12 recordings have the same inputs as model 391. Only the model IDs and checksums changed. The lunar event ticks and contact log match.

Models 395 and 396 check for [contact through an entire powered turn](../../tracker/40.md#contact-during-a-powered-joint-step-40-s3). A drive that starts against another fitting can no longer cross it between two tangent endpoints. The six recordings changed only in the model number and checksum.

Models 397 and 398 check [landing gear on a moving assembly](../../tracker/13.md#landing-gear-on-a-moving-assembly-13-s2). KSS v41 preserves which way a blocked stroke was travelling. The six KMR v12 recordings changed only in model number and checksum.

### Deployable fairings

Models 399 and 400 add [deployable payload fairings](../../tracker/13.md#deployable-payload-fairings). KMR v13 records manual release. KSS v42 and ALC v6 retain the installed shell or its release pose. All six reference recordings retain the model 397 commands and tick counts. The lunar event ticks and contact log match.

### Saturn V mounts

Models 401 and 402 [reinforce the S-IC fins and both interstage rings](../../tracker/14.md#saturn-v-fin-roots-and-interstage-rings). The first stage still separates at tick 9,112. The discarded booster's fins first make contact at 404.52 s. The second and third cuts move to ticks 41,718 and 58,940, Moon entry to 61,177 and descent ignition to 83,405. The other five recordings keep their inputs and tick counts.

### Eagle and the Saturn V fairing

Models 403 and 404 [fit the fairing ring to the shell](../../tracker/13.md#eagle-and-the-saturn-v-fairing). Saturn V releases four panels with the S-IC at tick 9,111. The second and third stages separate at ticks 42,024 and 59,320. Eagle enters the Moon's sphere of influence at tick 61,529 and begins powered descent at 83,736. The other five recordings keep their inputs and tick counts.

### Rest on the launch deck

Models 405 and 406 [check the support polygon at clamp release](../../tracker/15.md#rest-on-the-launch-deck). An idle, balanced stack follows the rotating surface immediately. The five mission recordings and the short hop retain their controls and event ticks from model 403. Only the model number and recording checksum change.

### Saturn V under severe crossflow

Models 407 and 408 [retune the Saturn V fin roots and interstage rings](../../tracker/14.md#saturn-v-tumble-at-400-ms). All six recordings retain the controls and tick counts from model 405. Only the model number, catalogue stamp and checksum change. The guided flight reaches all six lunar checkpoints on the same ticks. The discarded S-IC first makes contact with its detached fins at 399.43 s, down from 403.52 s.

### Smooth fairing shoulder

Models 409 and 410 [smooth the transition from the fairing ring to the barrel](../../tracker/13.md#smooth-fairing-shoulder). The Saturn V recording adds a 1 m support under Eagle. The first stage and fairing still release at tick 9,111. The second and third stages separate at ticks 41,719 and 59,128. Moon entry moves to tick 61,302 and descent ignition to 83,577. The other five recordings change only in model number and checksum.

## Coverage

The current [surveyed Saturn stack](../../tracker/13.md#surveyed-saturn-stack-13-l3)
lands on the Moon. The other four tapes exercise orbital encounters.

| Recording | Tick count | What happens |
|---|---:|---|
| [Saturn](lune.kmr) | 123,469 | Launch, jettison the fairing, release three stages, cross to the Moon, brake and land at 0.349581 m/s with 8.5398% fuel. Peak 4.6869 g |
| [Formation](formation.kmr) | 145 | A co-orbiting unlit target stays clear for over 120 s |
| [Closing](closing.kmr) | 91 | Contact at 25.690330805 s, closing at 1.001 m/s |
| [Impact](impact.kmr) | 68 | Contact at 6.067908777 s, closing at 25.001 m/s |
| [Avoidance](avoid.kmr) | 234 | Start the right jets at the 20th boundary, release after 1.5 s, then coast past the target. Minimum sampled center distance 10.684181 m |

The program records inputs on the writer, reads the files back and checks
byte-for-byte re-encoding. Each replay consumes 60 Hz ticks in batches
scheduled at 24, 60, 120 and 144 Hz. It runs all 20 combinations with
1, 2, 4 and 8 workers. Different flights can run concurrently. A single
writer advances each world.

Every tick checks the stage, primary, status, thrust, topology and contact
cursor. Each change, 3,600th tick and end of run checks position, velocity,
time, coast epoch, orientation, momentum, gear, mass, throttle, translation,
warp, stop reason, wear, inventories, heat, debris motion, impact records,
cut energy, pending work, touchdown and peak load. The 60 Hz replays also
restore a private playback copy immediately before each change and advance
it across the boundary. The [fairing shoulder check](../../tracker/13.md#smooth-fairing-shoulder)
matched all 80 runs and 128 restores.

[Contact groups](contacts.txt) start with the index of the first accepted
pair. Equal accepted times share one record. The Saturn flight has 22
fragment contacts in 20 groups. The closing and impact flights each have one group.
A finite contact begins with zero impulse. Later compression can update
its impulse without a new onset. This log observes the solver and never
re-applies its impulses.

## Timing

The timing and catalogue-update results below are historical and apply to the
recordings and builds identified in each section.

Apple M3 Max, 36 GiB, macOS 27.2.1 (26B131), Rust 1.95.0 release,
headless simulation at `4c09503` with the linked runner. This is a
single instrumented flight per case. Readings in ms include the clock
probes and any subsequent command at that boundary. The timing interval
ends before comparison, console output or file writes.

| Flight | Elapsed p50 | p95 | p99 | Max | CPU at max | Slowest tick |
|---|---:|---:|---:|---:|---:|---:|
| Kestrel | 0.002834 | 0.004625 | 0.005834 | 6.554958 | 6.547500 | 1,287,537 |
| Formation | 0.001875 | 0.003583 | 0.003834 | 0.025459 | 0.025000 | 1 |
| Closing | 0.006208 | 0.190792 | 1.487250 | 1.487250 | 1.487000 | 33 |
| Impact | 0.186333 | 0.230333 | 0.245834 | 0.245834 | 0.242041 | 28 |
| Avoidance | 0.002459 | 0.006125 | 0.013042 | 0.019917 | 0.019791 | 21 |

The [raw readings](ticks.bin.gz) are consecutive little-endian u32 pairs
of elapsed and thread CPU nanoseconds in table order. Each flight starts
at tick 1. For example, to check the worst Kestrel tick from the root
directory, run

```sh
python3 - <<'PY'
import gzip, struct
with gzip.open('benchmarks/mission/ticks.bin.gz') as f:
    pairs = struct.iter_unpack('<II', f.read(1289236 * 8))
    print(max(enumerate(pairs, 1), key=lambda p: p[1][0]))
PY
```

No recorded tick accrued simulation debt. Debt carries forward the
positive remainder after subtracting 1/60 s per tick. An earlier
elapsed-only run concurrent with a development build showed a 21.020 ms
outlier at tick 515,488 and 4.354 ms of debt, retired on the next tick.
There is no matching CPU sample for that outlier. These runs measure
simulation only. [Frame timing through recorded flight events](FRAMES.md)
covers rendering and presentation. Coordinate-invariance tests and a
parallel solve within one encounter remain separate checks.

## Kite catalogue update

Compare the five recordings with `8f15525`. Only the part catalogue stamp
(bytes 24–27, zero based) and final checksums changed. Both input schedules
and contact logs are unchanged. The new ejection behavior requires a
positive rail charge. The existing designs have none. Run `cargo test
--frozen --lib t06_impactor` for firing, recoil, midpoint interception and
recording through ignition and a later activation.

## Lumen catalogue update

Compare with `a6cde5c`. The heat emitter extends the stock catalogue.
All five recordings differ only in their catalogue stamp and final checksum.
The 22 contact groups match. Run `cargo test --frozen --lib t06_beam`
for the active-source cases, including a save and resume during exposure.

## Pyre catalogue update

Compare with `08ef6c2`. The five recordings change only in their catalogue stamp and final checksum. All 22 contact groups match. `cargo test --frozen --lib t06_charge_replay` also restores a new design with a running countdown.

Models 411 and 412 share terrain excavation across the fleet. TER v7 records troughs with two endpoints. All six stock recordings change only in model number and checksum.

Models 421 and 422 handle [ground corrections in an overlapping stack](../../tracker/23.md#saturn-v-ground-impacts). The six stock tapes change only in model and checksum.

Models 423 and 424 apply [ground firmness](../../tracker/20.md#ground-firmness) to hull strikes on Earth. The stock tapes retain their controls.

Models 425 and 426 [batch skid strokes and select terrain contact by energy](../../tracker/23.md#saturn-v-ground-impacts). They also refine repeated ground probes and projected encounters. The terrain journal remains TER v7.

Models 427 and 428 [release destroyed fairing panels during hardware collisions](../../tracker/23.md#saturn-v-against-a-parked-saturn-v). All six recordings change only in model and checksum.

Models 429 and 430 [stop rejected fleet sweeps at the first interruption](../../tracker/23.md#ground-retries-in-a-fleet). The new trial endpoints can affect the breakup sequence. The stock recordings retain their controls.

Models 431 and 432 use [JunoCam stereo heights on Ganymede](../../tracker/51.md#ganymede-in-flight) for both contact and rendering. The six KMR v14 recordings retain the model 429 commands and differ only in model number and checksum.

## Part controls and EVA

Models 433 and 434 combine these terrain and collision changes with
[individual part controls and suit movement](FORMAT.md#command-edges).
KMR v15 assigns tag 39 to part controls, 40 to suit pace and 41 to jumps.
KSS v44 preserves part settings and the pilot's grip.
The five reference missions and the [short hop](../spaceplane/README.md)
predate those commands. Check their encodings, LAN restrictions and EVA
replay separately with

```sh
RUSTC_WRAPPER= cargo test --frozen --no-default-features --lib -- \
    all_commands_have_bounded_unambiguous_records part_inputs_preserve_hardware_ids astronaut
```

## Atmospheric EVA

Models 435 and 436 allow pilots to leave a flying capsule in atmosphere.
[KMR v16](FORMAT.md#command-edges) records a personal parachute pull
as tag 42. KSS v45 retains the suit and pilot state
through canopy deployment and blackout.

Against `1b56d017`, the six recordings change only in the format byte,
model ID and checksum. All 22 contact groups and the six lunar event
ticks match, including touchdown at tick 123,469.

For a quick check use `--record-only` in the five-flight command above.
Regenerate and compare the sixth reference flight with

```sh
RUSTC_WRAPPER= cargo run --frozen --release --no-default-features \
    --example short_hop -- target/mission/short-hop.kmr
cmp benchmarks/spaceplane/short-hop.kmr target/mission/short-hop.kmr
```

## Canopy controls

Models 437 and 438 use the existing [KMR v16 suit inputs](FORMAT.md#command-edges)
to steer, brake and flare the personal parachute. KSS v46
preserves the canopy state between suspension and resume.

Compared with `36badc21`, all six recordings change only in their model ID
and checksum. The 22 contact groups and six lunar event ticks match.

## Glide warp

Models 439 and 440 accept physics warp while a pilot is descending under
canopy. The [KMR v16 commands](FORMAT.md#command-edges) and KSS v46
layout are unchanged. Compared with `be7121ad`, the
six regenerated recordings differ only in model ID and checksum. All
22 contact groups and six lunar event ticks match.

## Command-module hatches

Models 441 and 442 use the [hatch mounts](../../src/craft/hatch.rs) for the
boarding approach, suit exit pose and handrail grip. Regenerating the five
mission references with `mission_replay --record-only` and the runway reference
with `short_hop` changed the model word and checksum in each recording. All 22
contact groups and six lunar event ticks match.

## Adjustable stack separators

Models 443 and 444 store the ring diameter, charge and reinforcement in
[KSP21 designs](FORMAT.md#layout) and KSS v47 snapshots.
Compared with model 441, the five mission recordings and runway hop change
only in the model ID, catalogue stamp and checksum. All 22 contact groups
and six lunar event ticks match.

## Stack separator compression

Models 445 and 446 raise the compression rating on both axial faces of the
adjustable separator. The six regenerated stock recordings differ from
model 443 only in model ID and checksum. All 22 contact groups and all six
lunar event ticks match. The runway hop replay also passes.

### Workshop hardware and assembly tools

Models 447 and 448 add combined aileron control, fitted hardware, shared tank volume and deployable parts. KMR v17 carries the mechanism control and KSS v49 retains each deployed copy. The five mission recordings and the short hop keep the same command bodies. Re-recording the missions with `--cpu --record-only` reproduced the reference contact groups byte for byte. The lunar vehicle landed at tick 123,469 with a touchdown speed of 0.350 m/s.

Models 449 and 450 add removable structural contact welds, launch stands, offset fuselages, landing skids, adjustable ballast and scalable batteries and reaction wheels. KMR v18 accepts craft records through KSP25. KSS v51 and ALC v10 retain the new geometry and launch state. The five mission recordings and the short hop changed only in the format version, simulation model, catalogue stamp and checksum. All six lunar event ticks and the complete contact log match model 447.

### Structural compression and impact replay

`23-fast-integrate` advances the stock and imported physics models to
451 and 452 with the [compression guard](../encounters/high-speed/split/).
KMR v18 and KSS v51 keep their layouts. Rebuild the five recordings
as above, then run

```sh
RUSTC_WRAPPER= cargo run --frozen --release --no-default-features \
    --example short_hop -- target/mission/short-hop.kmr
cmp benchmarks/spaceplane/short-hop.kmr target/mission/short-hop.kmr
```

On d42d1452 all six regenerated tapes differed from 449 only at the model
and trailing checksum. The five replay cases passed 80 combinations
of rates and worker counts and 128 pre-event restores. All six guided
event ticks and the complete contact log matched. The optional 8 km/s
Rendezvous start (origin 12) has a separate [recording and suspended
restore test](../../src/recording/tests.rs) across first contact. See the
[combined checks](../../tracker/33.md#high-speed-recordings-and-saves).

### Strike practice and node warp

`23-strike-integrate` advances the stock and imported model IDs to 453
and 454. A previous-pose test can change impacts on excavated lunar walls,
and Warp to Node can now request 1,000,000×. Saturn V starts consume two
new values of the existing origin byte. KMR v18, KSS v51 and the LAN craft
handshake keep their layouts. Peers and local readers check the model ID.

The regeneration procedure above produced six recordings with identical
inputs and lengths. Only the model field and final CRC changed from 451.
All 80 replay schedules and 128 pre-event restores passed. The contact log
matched byte for byte, as did all six guided event ticks. The short hop
also replayed successfully. See the [model checks](../../tracker/33.md#strike-practice-models).

### Wren hardware and pad boarding

Models 457 and 458 include the Wren cockpit, tractor installations and
the updated handling of pilot mass at the clamps. The five live mission
files and the [runway hop](../spaceplane/README.md#combined-survey-plane-acceptance)
were recorded twice from the simulation. Against model 455, each
KMR v18 file differs only in the model, catalogue stamp and final CRC.
The 22 contact groups and all six guided event ticks matched, including
touchdown on tick 123,469. See the [checkpoint and resume checks](../../tracker/33.md#wren-recordings-and-checkpoints).

### Dry spaceport craters

Models 459 and 460 change how [water reaches an impact bowl](../../src/terrain/edits/basins.rs).
Previously an isolated bowl near the pad could fill to sea level.
The five missions retain the tick counts, designs, commands and catalogue
stamp of model 457. The [runway hop](../spaceplane/README.md#combined-survey-plane-acceptance)
changes pitch inputs during rollout and stops one tick later. See the
[recording checks](../../tracker/33.md#dry-crater-recordings-and-checkpoints).

To check just the six recordings on the project Mac, use the
[shared Cargo exports](../../AGENTS.md#share-cargo-build-artifacts) and
set `OUT` to a fresh absolute directory outside the build cache.

```sh
set -eu
unset ASTRAL_KSP_PARTS
export OUT ASTRAL_STOCK_PARTS="$PWD/content/parts.toml"
mkdir -p "${OUT:?}/bin" "$OUT/mission"
/usr/bin/lockf -k "$CARGO_TARGET_DIR/astral-flight-round.lock" sh -ec '
  touch -c src/lib.rs src/main.rs build.rs examples/mission_replay.rs examples/short_hop.rs
  cargo build --frozen --release --no-default-features --example mission_replay --example short_hop
  for tool in mission_replay short_hop; do
    cp "$CARGO_TARGET_DIR/release/examples/$tool" "$OUT/bin/$tool"
  done
'
"$OUT/bin/mission_replay" "$OUT/mission" --record-only > "$OUT/mission/run.log"
"$OUT/bin/short_hop" "$OUT/short-hop.kmr"
for name in lune formation closing impact avoid; do
  cmp "benchmarks/mission/$name.kmr" "$OUT/mission/$name.kmr"
done
cmp benchmarks/spaceplane/short-hop.kmr "$OUT/short-hop.kmr"
grep ContactGroup "$OUT/mission/run.log" | cmp benchmarks/mission/contacts.txt -
python3 -B benchmarks/mission/replay_events.py "$OUT/mission/run.log"
```

### Aircraft gear and mounts

Models 461 and 462 use the new wheel catalogue, folding gear, aircraft
mounts and bay shielding. The stock catalogue CRC-32 is `5c592477`.
The five missions retain their model 459 command streams, 22 contact
groups and six lunar event ticks. The [Dove hop](../spaceplane/README.md#combined-survey-plane-acceptance)
has 91 control edges, down from 95. Use the [same six recording commands](#dry-spaceport-craters)
with the current checkout and catalogue. [Combined checks](../../tracker/23.md#aircraft-gear-and-airframe-integration)
cover the new snapshot formats.

### Cold engine starts

Models 463 and 464 include airbreather drive in [KSS v54](FLIGHT.md#kss-v54)
and ALC v12. The stock part file has CRC-32 `1788ed30`. All six
recordings use KMR v18, model 463 and 60 Hz. The five mission streams
preserve the gear commands, 22 contact groups and all six lunar event
ticks. The [Dove controller](../spaceplane/dove.md#combined-flight)
now peaks at tick 533 and stops at 1,539. Before the hinge change
the same controller stopped at 1,533. The temporary pre-integration
run peaked at 531 and stopped at 1,535. Run the [six recording checks](#dry-spaceport-craters)
on this checkout. [Integration notes](../../tracker/23.md#airbreather-recordings-and-checkpoints)
include the old-layout rejection tests.

### Surface expeditions

Models 465 and 466 add [Split Ridge](../terrain/split-ridge/README.md) to
Earth and let an EVA pilot log two sites. The optional mission board uses
[World v29](FLIGHT.md#solo-world). KSS v55 and ALC v13 store the new crew
layout. KMR v18 keeps Moon landing start 17 separate from site command 43.
The catalogue CRC-32 remains `1788ed30`.

The [six recording commands](#dry-spaceport-craters) produced identical
files twice. Relative to model 463 only the model and trailing CRC changed.
All 22 contact groups matched. The three stage cuts occurred at ticks
9,111, 41,719 and 59,128, Moon entry at 61,302, descent ignition at 83,577
and touchdown at 123,469. The Dove hop peaked at tick 533.
[Combined checks](../../tracker/23.md#signed-surface-expeditions) include
the independent survey command stream.
