# Copy fragments when a worker claims a job

Keep [this second trial](claim.patch) offline. At 500 m/s its median p95 improvement was 2.11% across paired runs. Tick 32 still missed 60 Hz in every run. At 250 m/s p95 improved 3.21%, with no consistent improvement on the worst tick. Neither effect meets the 10% [validation target](../../../../../design/validation.md). This was a 12-pair pilot. Neither this nor the [checkpoint trial](../README.md) qualified for integration.

## When copying is safe in this experiment

The [first shadow](../shadow.csv) found little benefit from holding deep copies of completed steps on short retries. This arm changes **where** the existing copies are made. It stores no additional snapshots or load state and repeats the full calculation from the original epoch. Even on a rejected sweep, later readers may inspect simultaneous onsets on another fragment. The whole roster must therefore be valid before returning from the probe.

* `Workspace::motion_snapshot` remains unchanged. The new branch requires prior refinement, a crashed pilot without guidance or a target, no supports or dock links, no EVA, warp or reservation, a warm trial with the same fragment count, an active pool and no passive suffix. The last companion must exist and fail the quiet-vacuum test. With these conditions stock would copy all companions and debris. The branch copies the pilot and companions first and removes all old slots from the private world while the pilot advances.
* `Flight::advance_forces` uses the initial debris count to detect a **change** in count. A crashed pilot skips guidance and aim. The opening source count comes from the pilot's own routing in `combustion.rs::open_releases`. A new pilot release clears the manifold and appends components. If any appeared, restore all old slots first, append the new releases in original order, and continue with the ordinary path. No eligible trial in this pilot changed the fragment count. This release fallback is based on the code path, without a natural exercise of that branch here.
* `advance_companions` operates on each ship's own state. It only uses the shared participants and end time. The next checks use roster length and `has_docks`, which visits ships only. A companion shortening the horizon, zero elapsed time, a changed roster or a link forces a fully populated roster before ordinary `advance_debris`. An internal retry fully clones the authoritative world, clears the delayed-copy flag and reruns the pilot. A zero-time companion transition restores the authoritative world before folding in the changed ship.
* Otherwise, each worker copies the current immutable source into its disjoint slot, then runs the unchanged `step_piece` to the original requested end. The participant index includes **all** starting companions. A participant with a new onset still rejects the sweep. Any other shorter stop still requests the earlier fleet replay. The existing lock claims newest first and chooses the highest stopping index after all jobs finish. If it is `i`, restore **all** of `0..i` from the source, including extra speculative claims and never-claimed slots. Slots `i..` are already valid. A complete batch has copied every slot before `finish_pieces` can synchronize docks or collect releases.
* No result survives the trial. A future reader of old debris in pilot or companion advancement would invalidate the invariant. This adds maintenance risk for a small improvement. No sleep, source, trajectory, terrain, orbital, model or collision-rule changes are included.

## Untimed checks

The [comparison export](probe.py) reverses the scratch slots and poisons positions and times, then compares every activated trial with a fresh full copy of the same world. It checks the requested endpoint after pilot and companion shortening, refinement count, error and exact shorter time, serialized flight and the fragment earthwork records excluded from serialization. Each of the 362 resulting tick digests also matched stock. The [audit](dual.csv) found 3,497 matches, including 1,180 rejected floor sweeps and 14 internal shorter retries. The first column of counts, `fresh`, counts ordinary snapshot paths.

| Speed | Tick | Activated / trials | Floor rejects | Shorter fleet retries | Copies in workers | Unvisited slots restored | Extra claims restored |
|---|---:|---:|---:|---:|---:|---:|---:|
| 500 | 32 | 175 / 177 | 97 | 3 | 3,589 | 1,055 | 504 |
| 500 | 33 | 146 / 147 | 78 | 0 | 3,195 | 747 | 359 |
| 250 | 45 | 0 / 57 | 0 | 0 | 0 | 0 | 0 |
| 250 | 101 | 43 / 44 | 22 | 0 | 690 | 385 | 50 |
| 250 | 102 | 39 / 40 | 21 | 0 | 647 | 328 | 68 |

The last three columns vary with scheduling. For example, at 500 tick 32 workers handled 3,589 of 4,644 initial piece copies. The main task still had to copy 1,055 untouched slots and redo 504 extra claims. These are counts of fragment copies regardless of size. They do not measure worker time.

An [adversarial test](every.py) places the stopping impact at each of 16 indices, including ties, and adds a fully clear batch. The serialized flight, earthworks and exact return value matched serial in 306 comparisons. This includes 288 stops and 18 completions, with and without participant status, three repetitions at 2, 4 and 5 workers. The same 15 focused tests and guided lunar landing as the checkpoint arm passed. The explicit capture driver remained ignored.

## Release results

The [compiler, timing and fixture procedure](../README.md#reproduction) is shared with the checkpoint pilot. This series reused the stock binaries from the first pilot after reverifying their hashes. This pilot reran all cases in a separate balanced series. The candidate was built from a separate export and fresh target. The [executable hashes](identity.csv) differ, and the changed [floor worker routine](jobs.csv) measures 796 bytes versus 736 in stock. The release exports match outside the intended edits to `src/debris.rs`, `src/debris_parallel.rs` and `src/intercraft.rs`. All 1,562 primary and 91 supplemental states and nonclock records matched between arms at 1, 2, 4 and 5 workers.

The Dec 29 host check at 06:12:42–46 UTC observed 91–94% CPU idle, one-minute load 4.07 and no competing project work. The 104 processes ran 06:13:00–36 UTC. Eight warm-ups were excluded. Time columns show medians across runs except for the single worst call. The final column counts individual calls exceeding the thresholds across all measured runs.

| Case | Total ms | p95 ms | p99 ms | Peak ms | Worst ms | >16.67 / >33.33 ms |
|---|---:|---:|---:|---:|---:|---:|
| 500 stock | 447.043 | 6.770 | 15.080 | 22.647 | 23.731 | 12 / 0 |
| 500 claim | 437.303 | 6.637 | 14.669 | 22.202 | 25.028 | 13 / 0 |
| 250 stock | 237.992 | 3.371 | 6.834 | 7.659 | 8.034 | 0 / 0 |
| 250 claim | 235.128 | 3.264 | 6.903 | 7.687 | 8.099 | 0 / 0 |
| Fly stock | 436.229 | 1.321 | 2.212 | 9.760 | 10.306 | 0 / 0 |
| Fly claim | 435.279 | 1.314 | 2.177 | 9.696 | 10.162 | 0 / 0 |

At 500 m/s, 12 of 2,172 calls exceeded 16.67 ms on stock and 13 of 2,172 on claim. Both had misses in 12 of 12 runs. Claim also missed at tick 33 in block 11. Neither arm exceeded 33.33 ms. At 250 and fly, zero of 2,172 and 14,400 calls per arm missed, each with zero of 12 runs. Oblique ground exceeded both thresholds on 36 of 48 calls on each arm, in 12 of 12 runs. Ground ridge exceeded 16.67 ms on 24 of 48 calls in 12 of 12 runs but never exceeded 33.33 ms.

* 500 total changed −1.669%, p95 −2.110% [−2.381, −1.003], tick 32 −2.101% [−2.899, −0.905] and tick 33 −2.979%.
* 250 total changed −1.259%, p95 −3.212% [−4.150, −1.884], tick 45 +1.616% [−0.440, +2.459], tick 101 −1.616% and tick 102 −2.659%. The candidate did no delayed copies at tick 45.
* Fly total changed −0.703%, p95 −0.621%, tick 760 −0.089% [−0.706, +1.070].

See [blocks](blocks.csv), [summary](summary.csv) and [paired effects](effect.csv). Intervals use the same 10,000 paired resamples as the checkpoint pilot. To rerun the reduction alone, unpack [all release rows](rows.tar.xz) into an unused directory and run `python3 -B ../analyze.py UNPACKED OUTPUT` here.

## Reproduction

From the repository root with a fresh output directory, run in order.

```sh
d="$PWD/benchmarks/encounters/strike/retry"
o="$PWD/target/claim-repeat"
mkdir "$o"
bash "$d/build.sh" "$o/stock"
bash "$d/build.sh" "$o/claim" "$d/claim/claim.patch"
RETRY_THREADS=1,2,4,5 python3 -B "$d/bench.py" check "$o" series stock claim
python3 -B "$d/verify.py" "$o"
bash "$d/claim/compare.sh" "$o/dual"
bash "$d/claim/every.sh" "$o/dual"
python3 -B "$d/claim/check.py" "$o"
```

Use the [focused commands](../README.md#reproduction) on an isolated patched source. Run the release comparison below **only** during a separate reserved window after all checks pass and the host is clear.

```sh
python3 -B "$d/bench.py" time "$o" series stock claim
python3 -B "$d/analyze.py" "$o/series" "$o/review"
```
