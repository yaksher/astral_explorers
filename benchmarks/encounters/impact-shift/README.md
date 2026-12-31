# The first missed rim on Saturn V debris

This offline regression for `21-impact-shift` starts with two independent
observations from `73b15770` and `e2bc690b`. The assigned checkout was
`4b6e8dc6`. The source pin `57520f6c` matches the approved combined dry
and visual build `c522446d` everywhere except the assigned ticket tree.
The archived stock control uses `e786fb05`, model 457. The combined dry
case uses 459.

## Same material, different contacts

[The reduced control](bracket.py) reconstructs the damaged tank's axis
in its deflected frame and checks **both** circular ends. Each ring uses
256 azimuths and 18 local halvings. It also evaluates the solver's actual
material arm. The independent reference uses the original TER7 journal
from before the energy selection and the immutable impact bowls underneath
the skid marks. These poses are on the rotating flat apron.

The ground search sees a negative gap at the start of both stock steps.
`Sweep::terrain_advance` treats that as established support, even though
the sole tangent point is more than 10.98 m above the surface and separating.
At the next accepted pose the tangent gap has **increased** by 4.58 mm.
The opposite end has crossed the lip. Following the exact same material
arm at both epochs brackets that event on both views of the terrain.
A linear chord puts its zero near 0.538318786 s. This estimate does not
date the first contact of the continuous rotating body.

| Stock time (s) | Tangent gap (m) | Low end (m) | Other end (m) | Translation (m) |
|---:|---:|---:|---:|---:|
| 0.538305426 | −0.92238 | +0.00853 | +10.53772 | 0 |
| 0.538345233 | −0.91781 | −0.01689 | +10.53481 | 0 |
| 0.541690618 | −5.17887 | −2.06885 | +10.38893 | 5.17887 |

The later jump is the first large displacement. The earlier accepted
penetration is already a failure. On the two frozen dry poses the original
translations of 836 and 738 mm have no physical support. A subdivision of
the solid, allowing positive lip relief and discarding all excavation,
bounds the clearances below by 772 and 1,538 mm respectively.
[Full-precision results](bracket.csv) distinguish radial and tangent gaps.
The bounds apply to these sampled instants. Neither the two rings nor a
sample of the barrel certifies an entire swept volume.

## Reproduce the reduced control

Run from the repository root with an unused task output directory. Both
archives come from local Git objects. The previous studies remain unchanged.

```sh
d=dist/21-impact-shift
r=benchmarks/encounters/impact-shift
mkdir -p "$d/inputs"
echo '*' > "$d/.gitignore"
git archive 73b15770 benchmarks/encounters/impact-depth | tar -x -C "$d/inputs" --strip-components=2
git archive e2bc690b benchmarks/encounters/rest-pair | tar -x -C "$d/inputs" --strip-components=2
ln -s "$PWD/benchmarks/encounters/crash-records" "$d/inputs/crash-records"
python3 -B "$r/bracket.py"
cmp "$r/bracket.csv" "$d/bracket.csv"
```

## First private trial

The private [observer builder](lab.py) inserts [a clearance bound](ceiling.rs)
and [a detached contact test](apron.rs) in temporary source archives. The
extra path requires an unpowered, gearless, damaged single tank with two
equal rings, high energy, Earth edits, no building, and an original
negative gap exceeding the skin. The wider floor check uses the journal
before energy selection. For a whole-hull clearance certificate it compares
the lowest supporting plane to the sum of all possible impact rims within
reach plus the largest skid lip. For a newly crossing rim it checks both
ends, follows the endpoint material arm back through the previous rigid and
part transforms, and requires descent into **both** beds. The velocity solve
uses the slope at the material point. The position adjustment acts along
the same radial ray. Neither the tangent nor the speed test can establish
clearance. The coupled pair footprint and separation paths stay unmodified.

The trial leaves the negative-start support decision in the time search
alone and checks the actual unprojected endpoint in the response. This is
a deliberately limited experiment. It cannot classify an earlier graze
between clear endpoints, a deeply intersecting side or fresh penetration
from a changing edit. The search uses 32 angles per eligible ring and
14 local halvings after a sampled crossing. It declines material changes
over 50 mm and closing speeds under 100 m/s. The original solver remains
in use when neither the clearance test nor a crossing is conclusive.

Run these checks after extracting the frozen controls above. The runner
uses the repository's shared target, serializes Cargo and verifies newly
compiled crate paths before copying the exact observer under lock. It uses
private HOME, XDG and temporary paths. Retain both pins. Never time them.

```sh
bash "$r/build.sh" stock stock1
bash "$r/build.sh" dry dry4
python3 -B "$r/matrix.py" stock1 early
python3 -B "$r/matrix.py" dry4 early
python3 -B "$r/matrix.py" dry4 long
python3 -B "$r/matrix.py" dry4 birth
python3 -B "$r/matrix.py" dry4 late
python3 -B "$r/screen.py" stock1/trial-witness-500-1 dry4/trial-witness-500-1
```

Both 181-request baseline series at both speeds match all four archived
marker hashes. One and four workers match on all ten observation streams.
The stock trial detects the incoming arm, but a new edit is followed by
an even larger jump. At 0.538327873 s the actual arm travels from +19.626
to −5.806 mm on both beds. The normal impulse and friction remove 4.795 GJ
of rotating-frame kinetic energy. The 5.806 mm radial correction adds
3.747 kJ of effective potential. A probe with a populated coast at the
preceding separating endpoint preserves the conic and both state vectors.
A tenth of a microsecond after the strike, the original projection adds
915 mm. At 0.538918753 s it adds 5.251 m. Post-cut depth against 12/3
reaches 5.096 m. **Reject this trial.**

On the dry game clock all debris park at both speeds and in fly. The
500 m/s common-target replay instead changes from 4,136 starts after tick
599 to zero. The breakup and roster differ. When restored on the original
six local fixtures, the candidate reproduces every recorded start and
every one of the 120 expected stream hashes, including the late lifts.
The new control's six 459 snapshots are identical to the old 457 seeds
except for the model field. The runner loads only the freshly generated
459 files without modifying either set. Changing the earlier trajectory
does not repair this late cycle.

## Decision after the second trial

**Reject both changes.** The first bad accepted movement on the stock
lip occurs before the large translation. An actual descending arm enters
the ground while the one tangent arm is separating. The narrower guard
stops the first jump. When the barrel becomes partly buried again, a
different ground projection still drives it through another part. On the
approved combined dry source a separate engine cluster does the same
thing to the tank. The 100 mm fast target, 300 mm brief cap and two-tick
recovery requirement stay in force. Slow contact limits are unchanged.
No game code, version, recording, shared build setting or prior experiment
is enabled by these files.

### Placement versus impulse

[Independent bounds and rotating-frame work](results/shifts.csv) use the
same two accepted solids at each epoch. Reset only the moving centre to
its pre-projection value for the first measurement. This isolates the
displacement with the other body held fixed. It does not rewind the entire
step. The lower bound is the separating-axis depth of inscribed 128-sided
hulls. The upper bound is an analytic support plane of the circular solids.
Positive lower values certify intersection. Negative upper values certify
at least that much projected clearance. Distances are in metres.

The [observer](measure.rs) records kinetic energy relative to the rotating
Earth for both translation and spin. Effective potential uses central gravity
and the centrifugal term. Compute the change in kinetic energy from the
position correction alone at **unchanged inertial velocity**, then assign
the remaining kinetic change to the velocity response. Compare the observed
changes in linear and angular momentum with the accumulated impulses and the
arm cross the linear impulse. Residuals on the selected single-contact
solves stay below 0.000001 N·s and 0.000001 N·m·s respectively.

* On stock the unshifted 11/12 depth is at most 0.10 µm. After the
  5.178866 m ground translation it is 4.520387–4.521739 m. Placement adds
  4.329 kJ of kinetic energy in the rotating frame and 2.345 MJ of effective
  potential. The velocity response removes just 2.057 kJ. The tank was
  already buried at another point.
* Both trials catch the material crossing at 0.538327873 s. The first
  5.806 mm adjustment leaves at least 0.891 mm clearance against 12/3.
  Using the archived second-trial journal, [shifts.py](shifts.py) checks
  both endpoint gaps on both surfaces, zero after correction and a separate
  1 cm slope calculation at the point. After the next edit the first trial
  moves the tank by 915 mm, going from at least 0.884 mm clear to at least
  856.71 mm deep. The subsequent 5.251 m translation starts with over
  654 mm of existing overlap. At that pose the independent upper bound is
  5.095234 m and the engine reports 5.096040 m.
* On the two original dry poses the chosen arm is 5.689/6.418 m over the
  incoming journal and 5.413/6.166 m over the selected substrate. The
  first trial's whole-volume test has at least 819 and 1,586 mm of margin
  respectively, even allowing all reachable lips. This independently
  checks the guard on the **old** geometry. The new trajectories no longer
  visit both exact poses. The first dry trial retains the original call
  markers through tick 33 and no longer has the two false shifts. The
  original impacts near 29 already had 11.49 and 413.22 mm of overlap
  before those two movements.

### Tighter bound and its failure

The [second trial](second.py) keeps the material check and tightens the
positive height bound over a ball. For distance range `[lo, hi]` in
crater radii, the increasing lip factor is bounded by its value at
`hi`, the decreasing factor by its value at `lo`. Only subtract excavation
guaranteed at `hi`. The upper bound allows the largest reachable skid lip.
[Subdivide the barrel](cells.rs) into at most 192 visited boxes when the
first certificate fails. A supporting plane bounds the entire box from
below. Clip the radial range by the outer circular profile. Every box
must pass the skin test or be outside the cylinder to certify clearance.

The last clear stock substep before re-entry is at 0.540346962 s with a
supporting plane 729 mm below the reference radius inside the bowl. At
0.540409485 s the check becomes inconclusive. The later separating tangent
point turns into a closing point at 0.543446001 s. That arm is **10.982 m
clear** on both views, while the selected 576-point wall sample reaches
−742.5 mm. The original fallback now moves 11 by 5.132989 m. Against
28/0, at least 15.945 mm of real clearance turns into 4.50137–4.50260 m
of depth. Placement adds 3.615 kJ of rotating kinetic energy and 2.335 MJ
of potential. The velocity response removes 42.73 J. There is no saved
unfiltered journal at this last epoch. The arm values are observations
from the two terrain views and the grid uses the selected view.

The 11/28 upper bound is 4.415623 m after the cut, 788.668 mm at tick 32
publication, and 0.78 µm at tick 33 publication. Tick 34 re-enters with
an internal near-pair depth above 1.90 m and ends at 86.37–88.41 mm for
11/28. Tick 38 has another depth over 3.9 m. A much smaller endpoint
alone cannot establish recovery.

On [combined dry 10/11](results/cluster.csv), at 0.536129577 s the tank
has over 4 m of certified clearance to terrain. The engine cluster beneath
it has an actual selected-floor sample at −584.79 mm. Its terrain solve
moves it 712.048 mm. The pair has at most 57.85 µm of depth before this
226.52 µs step and at most 41.54 µm at the same final poses with just the
ground translation undone. The translation adds 366.65 kJ of effective
potential and 300.42 J of rotating-frame kinetic energy. It produces
643.789–644.698 mm of overlap. The pair solve closes at 94.13 m/s with
a 3.147 MN·s normal push. The reported 406.36 MJ is the solver's loss
allocation. The subsequent position pass moves the two centres by a
combined 171.14 mm, removing 6.903 kJ of potential and adding 23.89 J of
kinetic energy. It leaves 564.866–566.485 mm of overlap after the cut.
No unfiltered journal was saved on the cluster. This is a new failure on
the changed path, separate from the two frozen dry false positives.

The test has other limits. The 50 mm travel guard is also applied to
height below the reference sphere, which excludes some real crossings
inside bowls. The check of the hull's support stamp runs after the solver
takes the stamp, so it cannot protect prior support. A 32-angle search
can miss narrow contacts. A change to the material surface, the available
contacts or the fracture geometry requires fresh checks before accepting
either displacement. These failures rule out treating a tighter height
bound alone as a local repair.

### Adjacent birth on the first dry trial

[The 9/31 trace](results/birth.csv) follows material instances 13 and 14.
At 1.032079543 s the attached J-2 and ring on 9 overlap by 0.676 mm.
While still attached, the next accepted step reaches 152.589–152.591 mm
at 1.033936329 s. The joint between slots 6 and 7 has fully failed.
At the cut the broad 1.6891 m half-length cylinder becomes a collar
and five exposed bells. The old ring becomes 31/0. Deflection poses
match exactly and mass changes from 164,190.31 kg to 159,835.31 plus
4,355 kg with equal fuel, oxidizer and local totals. The bell at 9/14
inherits 132.881–132.882 mm. Its zero-time normal impulse is 88,258 N·s
at 31.625 m/s closure. Neither centre moves in this separation pass.

The next accepted advance takes 4.774 ms and adds about 427 mm of depth
before the position solver acts. There is no logged ground translation
above 1 mm on either body in that interval. At 560.149–560.152 mm,
closure is 64.391 m/s and the normal impulse is 188,394 N·s. The 100 mm
position pass leaves 460.149–460.152 mm and removes 4.12 J of rotating
kinetic energy and 0.046 J of potential at unchanged inertial speeds
and spins. The next two publications give 216.05–216.31 mm, then at
least 249.97 mm of clearance, using 32-sided lower bounds. This locates
the inherited overlap and the first increase above the brief cap.
It does not isolate the pair scheduler's decision for that advance.

### Buried and late controls

[The independent 27 controls](results/buried.csv) reconstruct the full
TER7 journal from `a3dbd209` and the impact-only substrate on the same
9 × 64 wall grid. At tick 53 the selected arm is 548 mm above the
substrate and 860 mm above the full surface while another point is
2.855 m inside both. At tick 58 the chosen arm is 3.283/3.293 m inside,
and the same wall sample is 3.475/3.492 m inside. After the 1.154 m
shift it is still 2.346/2.359 m inside. Placement adds 262.964 kJ of
potential and 3.48 J of kinetic energy. The response removes another
21.426 kJ, leaving a net input of 241.542 kJ. Neither fixture supports
a rule that discards every contact with a clear tangent pole.

At the independent `e2bc690b` low-speed fixture, tick 2679 changes from
a separating point at −25.882 mm with no applied correction to a closing
point at −30.395 mm. That point is actually 826.502 mm clear of both
beds. Elsewhere the wall reaches −225.08 mm on the full surface and
−216.56 mm on the substrate, at different azimuths. The 30.395 mm lift
adds 13,792.43 J of potential and loses 210.59 J of kinetic energy. The
edited wall still penetrates 196.50 mm. The next pair start is on tick
2681. The exact bed samples, grid, pair impulses, starts, limits and
states for each fresh replay match the [restored controls](results/checked.csv)
at one and four workers. [The work balance](results/cycles.csv) over
2675–2686 retains eight starts and +2,066.04 J net, including +33,900.93 J
at ground, −41,114.27 J from coupled kicks and +9,280.56 J in separation.
This low-energy support case bypasses both high-energy experiments.

### Clocks, limits and work

[The early runs](results/early.csv) cover 181 ordinary parked requests
per arm at each speed. Depth columns give the maximum reported near-pair
depth at internal accepted steps, cuts and publication in the indicated
tick. A zero means no positive logged depth at that phase. There is no
continuous bound. Original deep tick-zero geometry persists, including
652.67 mm internal depth on dry 250. No clock reversal, unequal accepted
body epoch or limit stop was observed.

[The longer dry runs](results/series.csv) use 7,200 actual game ticks at
1× per case. Common adds 1/60 s to the previous target, refilling a shortened
call to that exact target. It runs 7,200 targets at 500 and 1,800 at 250
and fly. Late starts count ticks 600 onward.

| Dry 500 | Total starts | Late starts | Parked at end | Casts |
|---|---:|---:|---:|---:|
| Game, control | 799 | 13 | 33/33 | 15,317 |
| Game, first | 750 | 12 | 34/34 | 14,924 |
| Game, second | 770 | 71 | 33/33 | 18,238 |
| Common, control | 5,006 | 4,136 | 29/31 | 30,759 |
| Common, first | 847 | 0 | 32/32 | 16,677 |
| Common, second | 748 | 1 | 32/32 | 28,967 |

The second trial first differs at game tick 26 and common tick 30.
At 250 m/s, event order, impulses, losses, times and solver counts agree.
State digests first differ at tick 88, twice on the game clock for both
trials and on two and eleven common calls respectively. Fly agrees on every
call and event. Both trials park all debris on the game clock. The changed
500 trajectories prevent interpreting the lower common start count as a
fix for rocking.

[Work counters](results/work.csv) include discarded trials and retries.
The second dry trial at 500 visits 234,685 cells with one worker and
239,165 with four. These counters omit the cost of searching edits inside
each box. No cells or ring probes ran at 250. [Pinned observers and checks](results/verified.csv)
show matching output across worker counts on 31 paired runs and 120 frozen
streams per trial. Each dry observer passes 58 focused tests at each worker
count. Cases include 8 km/s ground and pair arrivals, opposed flight,
the 5 mm miss, dry and flooded surfaces, rocking, stack rest, snapshots
and warp. The ignored case is an export helper. This is an untimed subset.
No full mission or workspace run used these rejected candidates.

### Replay the independent checks

After extracting the reduced controls at the top of this file, run
the following without Cargo. [The compact poses](results/poses.json.gz)
contain the selected records for stock, combined dry and both pilots.
The original 27 data come from the separate study.

```sh
python3 -B "$r/local.py"
git show a3dbd209:benchmarks/encounters/cut-depth/results/poses.json.gz > "$d/inputs/cut-poses.json.gz"
python3 -B "$r/burial.py" "$d/inputs/cut-poses.json.gz"
cmp "$d/report/buried.csv" "$r/results/buried.csv"
```

To recreate the full measurements, first complete the first-trial commands
above. Then run these once in the same task directory. Binary hashes
identify the original builds and may vary on rebuild. Speculative work
counts can vary while accepted records match.

```sh
bash "$r/build.sh" stock stock2 cells
bash "$r/build.sh" dry dry5 cells
python3 -B "$r/matrix.py" stock2 refined
python3 -B "$r/matrix.py" dry5 refined
python3 -B "$r/matrix.py" dry5 late
python3 -B "$r/results.py"
python3 -B "$r/shifts.py"
python3 -B "$r/local.py" extract
python3 -B "$r/verify.py"
for f in birth cluster shifts series early; do
    cmp "$d/report/$f.csv" "$r/results/$f.csv"
done
for arm in dry4 dry5; do
    cmp "$d/$arm/frozen/cycles.csv" "$r/results/cycles.csv"
    cmp "$d/$arm/frozen/checked.csv" "$r/results/checked.csv"
done
```
