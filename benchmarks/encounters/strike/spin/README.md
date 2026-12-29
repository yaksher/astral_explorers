# Dry lunar turns after an oblique impact

**23-strike-spin** compares the small dry hulls left spinning after a strike, including the active ship. The baseline is `745014cfc0dc218d7e23eb528278aedfe56a8138` with models 451/452. This comparison uses the existing common clock and four-worker headless release builds. [Reproduction](reproduce.md) gives the export, command, worker-count and replay controls. [Clearance proof](proof.md) gives the geometric scope and the conditions that force a full solve.

## Why look at terrain

The [earlier study](../../high-speed/turn/) traced 46,501 turn-limited movements in the oblique case. None had the symmetric inertia required for analytic free spin. The new [stock counts](counts.csv) include repeated work before a trial is accepted or discarded. The distinction matters. The moving ship alone made 10,432 and 14,489 near-ground sweeps on the last two oblique calls. Debris added 4,313 and 5,350. None of those 34,584 attempts needed an interior terrain probe. On tick 3 the active ship incurred 145,943 fresh lunar surface evaluations and the debris another 27,263. These count cache misses in the unedited terrain sampler. A site can be sampled more than once.

The trial keeps every turn. Both ends of an eligible short sweep must be clear above the tilted surface, including enough margin for the original solver's full-interval envelope. A thread-local previous normal check on the unedited part of the Moon bounds the possible tilt over the next 25 cm. The current height, geometry and edit selection must still pass. The solver independently checks the position used for contact after the advance. Edited terrain under torn hardware always keeps the normal contact response. No impulse, conic sample, attitude advance or radial event is coalesced.

## Interpretation

All durations here measure the physics step including worker waits. They exclude drawing, presentation, app startup and step-output serialization. A single interrupted call can reach less than 1/60 s. Compare equal publication histories, including the time reached. The release example prints elapsed milliseconds for the Saturn V calls and the stock smaller-case driver prints nanoseconds. All tables convert to milliseconds. `500`, `250` and `fly` mean two Saturn Vs at 500 and 250 m/s and the single-stack control. They are independent stress checks, with no lunar branch to accelerate.

The [adoption criteria](../../../../design/validation.md#when-to-adopt-a-faster-path) ask for at least 30 paired blocks and 10,000 warm frames per core workload. In the 60-pair confirmation the two-Saturn inputs and fly each supply at least 10,000 measured calls per arm including tick zero. The short strikes supply 180–300. A four-call strike's nearest-rank p95 and p99 both equal its peak. The paired intervals describe repeatability of that exact burst on this host. They cannot establish a population tail for other impact angles or a rendered frame budget. No quiet-slot measurements below include instrumentation or the separate wall prototype.

## Guarded confirmation

The comparison on Dec 29 used the 14-core Apple M3 Max host (Mac15,11, 36 GiB), macOS 27.2.1 build 26B131, Rust 1.101.0 on arm64 with LLVM 23.1.8 and Python 3.15.2. The two live CPU samples before launch were 91.58% and 92.49% idle. Load was 2.20/3.08/4.00. No competing project build or simulation was visible. Background applications remained active. There was no core pinning.

From 06:29:30 to 06:32:15 UTC, eight full unscored warmups and 480 scored processes completed without a timeout or a dropped pair. The four [release identities](final/identity.csv) matched before and after. The [archive](final/raw.zip) records call rows, order and reference trajectories. The baseline was `745014cf`. Only the guarded spin change `da99c757` was applied in the timed candidate.

The main benefit was avoiding two of three calls over 33.33 ms on **every** oblique strike. The remaining expensive step was tick 1. All three still exceeded 16.67 ms. The ridge case had one late call in the whole candidate sample. Both full Saturn V collisions retained their timing profile. In particular the 500 m/s case still took more than 16.67 ms at tick 32 in all 60 runs.

### End-to-end costs

All entries pair baseline → spin. The first four measures are medians of 60 per-process statistics in ms. Maximum is the single slowest call. The last two columns count late calls over all scored processes.

| Case | Total | p95 | p99 | Peak | Maximum | >16.67 ms | >33.33 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| 500 | 447.591 → 447.869 | 6.815 → 6.839 | 15.348 → 15.324 | 22.913 → 22.909 | 26.252 → 24.169 | 60 → 60 | 0 → 0 |
| 250 | 239.415 → 239.120 | 3.411 → 3.408 | 6.863 → 6.889 | 7.655 → 7.651 | 8.235 → 8.040 | 0 → 0 | 0 → 0 |
| Fly | 428.520 → 428.077 | 1.273 → 1.265 | 2.109 → 2.111 | 9.674 → 9.689 | 10.058 → 10.277 | 0 → 0 | 0 → 0 |
| Oblique | 149.838 → 98.943 | 58.249 → 41.173 | 58.249 → 41.173 | 58.249 → 41.173 | 60.383 → 42.686 | 180 → 180 | 180 → 60 |
| Ridge | 44.505 → 35.771 | 19.225 → 15.824 | 19.225 → 15.824 | 19.225 → 15.824 | 19.875 → 16.695 | 120 → 1 | 0 → 0 |
| Normal | 12.670 → 13.103 | 4.954 → 5.084 | 4.954 → 5.084 | 4.954 → 5.084 | 5.207 → 5.355 | 0 → 0 | 0 → 0 |

[Every scene](final/summary.csv) includes the frequency of the worst tick. [Pooled distributions](final/pooled.csv) count 10,860 calls per Saturn V pair speed per arm, 72,000 for fly, 240 each for oblique, ridge and normal. Pooling oblique gives p95 58.540 → 41.313 ms and p99 59.963 → 42.162 ms. None of the eight small space encounters, Earth controls or low-speed ground cases exceeded 16.67 ms.

### Paired changes and uncertainty

Positive means faster. Each cell gives the median percentage saved across pairs and its 95% interval from 10,000 whole-pair bootstrap samples. The last column gives median p95 savings for the 30 baseline-first and 30 spin-first pairs, in that order. The [full effects](final/effects.csv) include both order groups for every measure.

| Case | Total saved | p95 saved | p99 saved | p95 by order |
|---|---:|---:|---:|---:|
| 500 | −0.06 [−0.27, 0.22] | −0.18 [−0.76, 0.47] | 0.21 [−0.11, 0.41] | −0.13 / −0.41 |
| 250 | 0.02 [−0.09, 0.12] | 0.13 [−0.61, 0.59] | −0.39 [−0.74, 0.13] | −0.38 / 0.46 |
| Fly | 0.11 [−0.11, 0.27] | 0.48 [0.07, 0.74] | 0.00 [−0.95, 0.50] | 0.66 / 0.24 |
| Oblique | 33.97 [33.84, 34.05] | 29.28 [29.09, 29.46] | 29.28 [29.09, 29.46] | 29.28 / 29.30 |
| Ridge | 19.64 [19.32, 19.83] | 17.79 [17.60, 18.03] | 17.79 [17.60, 18.03] | 17.66 / 18.01 |
| Normal | −3.34 [−4.02, −2.52] | −2.28 [−3.24, −1.65] | −2.28 [−3.24, −1.65] | −2.28 / −2.22 |

### Where calls were late

The [per-tick distributions and misses](final/deadlines.csv) include all positions that missed either deadline in either build and the following fixed checks. Times below are median ms.

* At 500 the worst tick was always 32 (22.913 → 22.909). Tick 33 stayed below 16.67 ms (15.348 → 15.324). At 250 the worst was always tick 0 (7.655 → 7.651). Tick 45 took 6.863 → 6.889, tick 101 took 3.920 → 3.910 and tick 102 took 3.618 → 3.614. Fly tick 760 took 9.672 → 9.688 and was slowest 56 → 57 times. All remaining fly peaks were at tick 633.
* On oblique, tick 0 rose from 2.721 to 2.885. Tick 1 changed little (41.244 → 41.173). Ticks 2 and 3 fell from 47.606 to 25.942 and from 58.249 to 28.951. The worst tick moved from 3 to 1 in every pair.
* Ridge tick 0 cost 0.157 → 0.156 and tick 1 cost 6.653 → 6.978. Tick 2 improved from 18.454 to 15.824 and accounted for the one remaining late call. Tick 3 improved from 19.225 to 12.793. The worst tick moved from 3 to 2 every time.

**Decision.** Submit for combined verification as a targeted reduction in the two lunar bursts. Each clears 10% for the measured p95, in both orders. The per-case p99 intervals exclude a regression over 5% on these inputs. There is a cost on normal ground with no successful shortcuts. The clear pair's peak also rose slightly (16.58 to 16.92 µs), with an order-sensitive total. The short runs fall well below the normal 10,000-frame target, and the long Earth cases do not demonstrate a general gain. Require a combined check including the distant and wall changes before adoption.

## Which attempts qualified

The stock measurements count near sweeps and the original immediate-clear predicate above 1 cm. The [one-worker shadow](checks/shadow-1.counts) recomputes the skipped work on a copy. The [four-worker check](checks/shadow-4.counts) makes the same comparisons. Only compare the qualification counts across those runs. The observer's repeated work changes cache and function counts.

| Ground case | Owner | Near sweeps | Stock direct | Interior probes | Proven sweeps | Empty responses |
|---|---|---:|---:|---:|---:|---:|
| Oblique | Pilot | 33,360 | 33,276 | 218 | 26,194 | 26,195 |
| Oblique | Debris | 14,296 | 14,193 | 178 | 10,122 | 10,122 |
| Ridge | Pilot | 4,944 | 4,762 | 624 | 1,704 | 1,707 |
| Ridge | Debris | 15,515 | 15,515 | 0 | 11,429 | 11,429 |
| Normal | Pilot | 1,117 | 770 | 149 | 0 | 0 |
| Normal | Debris | 2,666 | 2,604 | 259 | 0 | 0 |

A response may be empty even after a full sweep. In total the shadow checked 49,449 full sweeps and 49,453 empty responses. The tilt test accepted 143,903 checks using a prior direction and 4,575 after measuring a fresh normal. These count each endpoint and response independently, including bounds later rejected by the envelope. The original envelope requested zero interior samples in the proven sweeps. Every measured gap dominated the lower bound and every copied solve left the same state. All 71,963 [lunar contact-entry rows](checks/shadow-sums.txt) matched per arm, in sequence for one worker and by sorted multiset for four. This includes speculative work. The slow, clear and Earth cases did not take the shortcut.

## First pilot

The [earlier patch](pilot/arm.patch) lacked the explicit edited-wall fallback and returned no endpoint on clear sweeps. It remained separate. Twelve balanced pairs on Dec 29, 06:01:33–06:02:08 UTC, gave a median oblique peak of 58.256 → 41.618 ms. Over 48 calls per arm, counts above 33.33 ms fell from 36 to 12. Ridge's median peak fell from 19.260 to 16.267 ms. Saturn V p95 changed by less than 0.5% in either direction. The [effect intervals](pilot/effects.csv), [case table](pilot/summary.csv), [pooled calls](pilot/pooled.csv) and [raw clocks](pilot/raw.zip) apply only to this pilot. Its two live preflight samples showed 91.70% and 84.10% idle, ending at load 2.63/4.47/4.44. The host still ran background applications, including Conductor at 60.9% of one CPU in the last sample.

## Controls on motion and wall contact

* The ordinary and instrumented stock exports agreed on the 1,562 Saturn V and 31 ground state digests. The fresh release comparisons at 1, 2, 4 and 5 workers matched all 1,633 publications and nonclock fields at each worker count. A publication digest uses serialized ships including debris, [transient contacts and damage](../../../../examples/common/crash_trace.rs) and encoded terrain. A 64-bit digest can collide. The extended eight ground trajectories were also compared **byte for byte** as serialized `Run` states. All [147 states](checks/states.sha) stayed equal across both builds, worker counts and continuous versus restored-before-every-step motion.
* Thirty-eight focused tests passed on `da99c757`, including the guided lunar landing, full ground controls, independent landing rings, water entry, supporting contact, single-sample edit crossings, crater and trough boundaries, restored motion and replay. The [test command](tests.sh) keeps one thread and a private Cargo target.
* [The separate wall response](checks/bed/control-1.csv) on `114f2fb7` changes only normal-strike publications 1–3 in these 71 smaller-case rows. Spin on top leaves every wall-only publication unchanged, including work counts. It also preserves all [147 live and restored ground states](checks/bed/states.sha). The [composed shadow](checks/bed/shadow-sums.txt) matched 71,806 contact attempts and all [five successful wall probes](checks/bed/stock-1.walls) per arm at 1/2/4/5 workers. The probes occurred at 5.804240 ms twice, 6.260320 ms once and 35.831459 ms twice. These include repeated proposals, not five distinct accepted hits. Arms and correction vectors agreed bitwise. No successful directional witness reached an empty shortcut.
* This validates the existing sweep and specific companion test. It does not establish clearance of every possible off-center rim, address other terrain-edit penetration, or certify unsampled intervals against different physical geometry. The [previous penetration limitations](../../high-speed/README.md#terrain-and-slow-approaches) remain relevant.

## Distant approach follow-up

The timed code can ask for the exact height before testing the maximum terrain shell. A one-part pod in a circular 100 km lunar orbit, with SAS off, and the same isolated hardware integrated as a free fragment each made 600 unnecessary height requests in 600 ordinary steps. The guided mission entered lunar checks 102,801 times for the pilot and 38,951 times for debris. None qualified for the extra probe. The counts include speculative work. They measure requests, with no inference about cache misses or elapsed time.

The [separate guard](checks/orbit.csv) in `969b1b7d` restores the exact comparison `altitude - max_relief > range` before asking for the floor. It removes all 600 distant reads in each controlled path. It leaves the test at and below the boundary to the same terrain sample. The later change was outside both timed arms. Its effect on elapsed cost must be verified in the combined build.

The [separate release identities](checks/range-identity.csv) identify the two new untimed executables. Their base hashes are the same as in the confirmation. With the distance test in place, all 39 focused tests passed, including the exact outer shell and the adjacent binary64 values on each side. The 1,633 per-worker publication and work records matched the original stock reference. The wall build repeated the smaller 71-publication check against the wall-only reference. In both configurations all 147 serialized states matched before and after restoring at each tick, for 1, 2, 4 and 5 workers.

The builds emitted the existing `fetch_update` deprecation in `src/craft/graph.rs`. This slice leaves that code alone. During the first composed restore check, a script edit interrupted the checksum footer after all 64 case results were written. Rechecking each directory against the one-worker wall reference, recreating the manifest and separately checking the raw bytes all succeeded. The follow-up used the corrected script end to end.

[Release cross-checks](checks/release.csv) record each independent shadow comparison. With the guard the one-worker sequence and the 2/4/5-worker sorted poses remained identical to stock in each terrain configuration. All five wall witnesses retained the same responses. The additional cutoff changed neither the 49,449 sweep nor the 49,453 empty-response decisions in these cases. The 60-pair estimates apply only to the earlier guarded build.
