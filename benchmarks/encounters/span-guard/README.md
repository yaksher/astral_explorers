# Bounding a deferred contact on the accelerated sweep

**20-span-guard** · Private experiment for tasks 20, 21 and 23. Source
`83a422ca`, stock model 459. Its game sources match `c522446d`. No patch
is applied to the playable source, recordings or compiled app.

**Rejected.** With the guard enabled throughout, both parked Saturn V
runs hit the 32-retry limit in the first request. All three high-speed
small-craft runs stopped on a later opening contact. Restricting the
trial to three known 500 m/s encounters exposed two more problems.
Shorter trials could switch to a uniform sweep, and a fresh projected
crossing could land far inside the other tank. A bound on a proposed
curved deferral does not constrain either of those accepted motions.
Keep the game unchanged. No timing, model or recording change.

## What happened to bodies 27 and 29

The [first unproved slide](results/first.csv) in the stock 500 m/s
replay began at 0.895800362 s in request 53. The proof reached
1.146879 ms of the 1.223337 ms proposal. Its final depth bracket
49.743–52.066 mm straddles the 50.050 mm limit. The **next** slide
exceeded it even at the lower bound of 53.861 mm. These two proposals
precede the three selected [stock intervals](results/witnesses.csv).
Each focused replay preserved the entire stock path to its own
activation time, including the exact TER7 journal. Replaying from a
suspended session gave identical CSV and journal bytes with one and
four workers.

| Request and selected start | Stock advance | Focused pilot up to the stock endpoint |
|---|---|---|
| 53 at 0.899534400 s | Unsupported slide, normal dot 0.998218. About 50 µm became 381.733–382.061 mm in 5.843 ms. | Eight advances. Largest measured boundary depth 45.866–49.112 mm. The original endpoint was reached with about 50 µm remaining. Request 54 stopped at 0.912686996 s. |
| 56 at 0.941628743 s | Loaded, prior and supported. Inherited 1.302114 m grew to 1.557721–1.558049 m. | After four halvings the projected, supported **uniform** hit at 369.557 µs reached 1.352207–1.352462 m. This violates zero growth even before the next displacement. The run stopped at 0.947037381 s, short of the original endpoint. |
| 58 at 0.981911702 s | Opening at 12.027 m/s, ending at 15.296 m/s. Ground moved 27 by 1.154095 m. Depth rose from 2.022 mm to 1.078666–1.079069 m. | The first half cleared. A later curved projected hit predicted zero at 6.786 µs of 173.611 µs. From at least 44.358 mm of clearance the new positions gave 1.088540–1.092447 m of overlap without pair impulse. |

The [independent bounds](results/geometry.csv) use a 96-sided inscribed
hull for the positive lower bound and full solid projections for the
upper bound, via the archived `impact-depth/hull.py`. Negative upper
values certify clearance. Only accepted boundaries are observed here.
The largest observed depth in a stock time window is not a bound on
any unexamined interior motion. In request 58 body 27's y coordinate
increased by 1.143014 m across the fresh hit. No attempt was made to
replace the ground projection. Relative to that actual peak at
0.985557382 s, the first committed boundaries at or after one and two
1/60 s intervals had at least 260.625 and 854.888 mm of clearance.
This recovery does not excuse exceeding the 300 mm cap. The other
two runs stopped before those checks. [Recovery](results/recovery.csv)
also reports samples relative to the common **stock** target. Empty
times mark unreached targets. `outside-band` means the support query
found no pair within 120 µm. Each `seq` in the pilot resets per request.

Pair impulses and position correction are different operations.
At the original 56 endpoint the normal impulse was 235,234.791 N s,
with 4.042192 MJ of loss. The position pass removed just 93.645 mm
and returned 217.522 kJ according to the archived work ledger. In
the pilot, sequence 7 applied 232,248.893 N s and lost 4.215378 MJ.
After correction 1.253940–1.254195 m remained. By sequence 44 the
depth was down to 92.870–93.031 mm. The next projected motion reached
1.122896–1.123071 m with zero normal impulse. No correction energy
is inferred from the new displacement. The work ledger columns in
`witnesses.csv` refer only to stock.

## Progress, controls and solver work

[Counts](results/summary.csv) include all trials, even discarded ones.
The stock columns cover the same number of **requests**. A limited
request ends early, so those comparisons do not cover equal durations.
`checks`, `planes` and `unproven` include inactive observations during
the stock prefix. A plane count represents one query time, testing both
directions. Only `retries` counts additional guard requests, including
any recasts to earlier positive arrivals.

| Full pilot | First unproved deferral | Outcome | Trials, stock → pilot | Casts, stock → pilot |
|---|---|---|---:|---:|
| Parked 500 m/s | 2/3 sliding at 0.019381684 s, 15.446 → 49.017 mm | 32 retries, stopped at 0.021489236 s | 48 → 56 | 1,240 → 1,362 |
| Parked 250 m/s | 3/4 loaded at 0.022307802 s, 31.494 → 49.885 mm | 32 retries, stopped at 0.025503027 s | 32 → 63 | 732 → 995 |
| Fly | 1/5 sliding on request 633 | 1,200 requests completed, 1,976 retries | 4,317 → 6,930 | 29,564 → 66,209 |

The [powered flush controls](results/powered.csv) use `BaDa` or `Ga`
against `~FF03a`, after one warmup step. Initial relative speed is
0 or −0.05 m/s. The latter produces a time-zero impact followed by
the loaded path. The 5.843 ms stock peaks agree with `ddd4bc10`.
Across the first request and three more ordinary requests the pilot
reached 97.343 µm for BaDa and **146.878 µm for Ga**. The Ga peak
used the uniform branch and exceeded the 120 µm band even though
publication stayed near 50 µm. There were 54–56 added trials per
four-request run. No tolerance was increased for these cases.

All 64 analytic prefixes gave the expected decision. Twenty failed
the bound, including the 200 µm interior return despite zero endpoint
depth. The other 44 passed. The fixtures in [checks.rs](checks.rs)
compare the prescribed quadratic and quartic against 65 points each,
with both body orders, both prior states and four horizons. A separate
test counts two gear stops on static shapes. Two existing moving-link
tests and the turning-cap test passed. In both disjoint pair orders,
with and without prior load, the 0.25-horizon arrival was preserved.
The 0.8 case first advanced to 0.5 of the horizon. This checks the
first safe prefix only.

The closed-cylinder and 5 mm miss test passed. Two stock fast-pair
tests failed their progress assertions, in `src/intercraft/fast_pair.rs`
at lines 126 and 155. In separate replays the first hits at 8 km/s
(150 and 126.57 m gaps) and 16 km/s (150 m gap) matched stock through
the preceding request. Pair 0/2 then inherited 155.886–160.179 mm
of overlap. All three proposed endpoints were shallower. The fixed
roundoff reserve at the already saturated left endpoint precluded a
certificate even as the step shrank. After eight distinct halvings
at the same committed state each run stopped without advancing that
request. None reached the two-tick recovery check. The pilot stops
there. Repeating the same guard with more halvings would not remove
the left-end obstruction.

## Trial rule

[The overlay](guard.patch) instruments only the two acceleration-aware
deferrals in `swing::Pair`. The aligned prior-load path and the sliding
path both check the prefix ending at `min(until, dt)`, even for a proposed
clear result because another pair is earlier. Fresh positive-time hits
keep the existing cast. Uniform sweeps, the post-solve zero-time support
fallback, material response, terrain and impulse law stay unchanged.

[The check](proof.rs) evaluates the original curve with `Pair::at`. For
each smooth section it first tries the initial unit normal. It also tries
a linearly turning plane with unit end normals n and m, obtained from
the two face normals at the trial ends. Project both convex shapes again
at each query. For every material-point difference d, the curvature of
its projection is bounded by A + 2 |m−n| V / h, using the sweep's existing
relative acceleration A and speed V over duration h. For the fixed plane
the second term vanishes. The minimum length of the interpolated normal
is √((1+n·m)/2). Multiply the permitted depth by that length and reserve
0.5 nm for roundoff. Both adjusted gaps must be positive and
`encounter::chord_span` must certify the whole section. This bound applies
to all material points even when the support vertex changes.

Split at each gear obstruction before using smooth curvature. At most
four additional local bisections are available for a pair. No sample by
itself certifies an interval. A failed proof can mean a conservative
bound as well as a real excursion. This bounds the modelled sweep only.
A discrete ground translation or an earlier reintegrated trajectory
needs its own check.

The ordinary allowance is 50 µm growth up to 120 µm total. Only two
already overlapping damaged tanks qualify for 50 mm growth up to 100 mm
total. The pilot requires more than 3 m/s of final inward point speed
or average growth in measured endpoint depth. This is a screening
choice. Spin alone never qualifies. For inherited overlap at or above
the applicable cap the allowed growth is zero. The positive margin
requirement can defeat that proof immediately at the left endpoint.
No correction is counted as clearance on the preceding motion.

An unproven deferral returns a distinct error before the projected
`Unresolved(0)` fallback. Search the remaining shapes for a simultaneous
arrival. Otherwise discard trial rows and ask for half the interval
or an earlier binding limit, whichever is shorter. Reintegrate from the
unchanged committed state. A proved deferral interrupted by an earlier
positive hit also requires a new sweep to that earlier epoch. Every
additional request counts against eight retries per epoch and 32 per
game request. An unrepresentable shortening or exhausted budget stops
the experiment with the solver limit flag. No extra impulse is applied
on a rejected trial. The diagnostic checks the original serialized
world, terrain and trace digest on re-entry and requires strictly
decreasing positive trial durations.

## Reproduce

From the repository root on the project Mac, choose an unused output
name. The build script enforces the shared target, takes the project
lock, touches the private sources, checks fresh compiler artifacts and
pins the test executable before unlocking. All commands use isolated
state. There is no performance measurement.

```sh
common_dir="$(git rev-parse --path-format=absolute --git-common-dir)" || exit 1
unset CARGO_BUILD_TARGET_DIR CARGO_BUILD_BUILD_DIR
export CARGO_TARGET_DIR="$(dirname "$common_dir")/target"
tool=benchmarks/encounters/span-guard
python3 -B "$tool/run.py" build check
for phase in controls fast shadow focus trial save; do
    python3 -B "$tool/matrix.py" check "$phase" 1 4 || exit 1
done
python3 -B "$tool/verify.py" check reduction
diff -ru "$tool/results" dist/20-span-guard/check/reduction
python3 -B "$tool/geometry.py"
```

The verification uses the committed terrain journals, poses and contact
tables from `a3dbd209` via `git show`. One- and four-worker comparisons
cover all CSV and journal bytes. A separate pass round-trips a suspended
Session immediately before each selected request. The Saturn driver uses
the same seating step, 1/60 s requests and early returns as
`examples/saturn_crash.rs`. The fly control steers on request 120.
The observer runs the proposed proof without changing decisions in
`shadow`, then either enables it throughout in `trial` or activates it
at the recorded start epoch in each of three independent runs. Those
three runs contain all prior stock history. They cannot be joined to
make a single repaired trajectory.

`matrix.py` requires the two named Rust failures and reports rejection.
It launches each independent replay in a new process and stops that
replay on the first solver limit. `geometry.py` can also run alone on
[the compact solids and trial records](results/poses.json.gz) with
the pinned Git object for `73b15770`. All other comparisons require
the full exports. The original worktree keeps both private test pins,
compiler records and raw data under `dist/20-span-guard/`. The final
`audit` pin starts with `dad58fc8`. The initial `measured` pin
`1d15e896` lacked the extra shape and path observers. Its first
generic unrecorded snapshot attempt failed the two-vessel roster
check. The final round trip uses a suspended Saturn strike session.
The common marker, work, retry, impulse, motion and proof logs match
across the two pins for the full parked and focused runs and the fly
pilot. The early one-worker stock fly run covered only 181 requests.
Use the `audit` runs for both full stock fly comparisons.
