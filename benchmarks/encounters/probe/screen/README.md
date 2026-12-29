# Could delaying complete fragment jobs shorten a rejected sweep?

**23-probe-screen · Keep the existing solver.** Replaying the four-worker queue gives 6.39–7.38% on parked 500 tick 32, relative to a **lower bound** on the duration of that tick. Running the original queue on every possible simultaneous ground refinement keeps even the favorable unseen-job scenario below 10% in all three captures. The unrestricted case remains unresolved. The most favorable result in one capture depends on unmeasured work and exceeds the threshold by only 7.87 µs. No production predicate, schedule change or speedup measurement follows.

These are offline calculations from the [fragment ledger](../ledger/README.md). The release, mission, orbital model, fixed scenes and [8 km/s controls](../../strike/combined/README.md) are unchanged.

## How much time is represented?

The ledger has no whole-step clock. For each tick take the first probe start through the final probe return. This includes intervening ordinary work, hidden retries, serial probes, workers, their join, restoration and the final return. Setup before the first timestamp, subsequent work and ticks without probes retain their unknown original costs. For a case sum the observed spans without including inter-tick gaps. Every percentage uses a numerator and denominator from the **same** capture. A positive fraction is an upper estimate of that modeled change relative to the whole tick. A fraction above 10% cannot establish a win.

First combined trace, diagnostic milliseconds. Each row sums horizontally to the span apart from rounding. The join interval starts at probe entry. Post-join includes the solver's restoration, stop selection and return. The final job-to-join tail is already inside the join interval.

| Case and tick | Intervening | Serial probes | Through join | Post-join | Span floor |
|---|---:|---:|---:|---:|---:|
| 500, all | 200.096 | 3.891 | 188.762 | 2.598 | 395.347 |
| 500, 32 | 11.362 | 0 | 11.987 | 0.197 | 23.546 |
| 500, 33 | 7.565 | 0 | 8.814 | 0.165 | 16.545 |
| 250, all | 69.894 | 1.821 | 75.845 | 0.905 | 148.466 |
| 250, 101 | 1.757 | 0 | 2.076 | 0.028 | 3.861 |
| 250, 102 | 1.569 | 0 | 1.980 | 0.030 | 3.580 |
| Fly 120, all | 113.335 | 175.218 | 0 | 0 | 288.553 |

250 tick 45 had 57 trials and fly tick 760 had 108. Neither tick had a floor probe. Their modeled cost stays exactly the original cost, with **zero** possible savings here. Empty spans and percentages supply no estimate of their latency. All one-ship and out-of-pool calls also keep their full observed costs.

## Oracle and independent limits

First let a hypothetical oracle erase any frame-free, one-part job known to have reached its exact requested endpoint on a discarded probe. It gets perfect hindsight at no cost. It even allows ground contact or other changes that did not shorten the call. Many of these jobs could be unsafe to delay. Retain every interrupted job, including lower-priority interruptions.

* **Fixed claims.** Compress each recorded worker lane by the erased calls' execution durations. Keep every measured gap, launch, report lag, join tail and finalization interval. Use the latest remaining lane endpoint or stop report. First remove only complete candidates of higher priority than the selected stop. Then include complete candidates below it. Only the additional change in the maximum earns credit for the latter. No new work is assigned to a lane in this thought experiment.
* **Independent bounds.** For retained job durations `d`, service must take at least `max(max(d), ceil(sum(d)/4))` ns on four lanes with the same observed service times. Subtract this floor from the measured interval between first claim and last completion or report, only in batches with candidates. This generously allows all interior gaps and imbalance to disappear. The fixed-set cap keeps all noncandidates. A looser cap also drops every job below the selected stop, even interrupted claims, and therefore cannot be used as a queue implementation. Holding all work outside this interval fixed isolates the mechanism.

Tick 32 in ms. The first four numeric columns concern only the 97 floor rejections. The last two include the **three separate earlier returns**. Successful batches have no erased-work credit in these columns.

| Capture | Higher priority | Additional older | Gross rejected | Other retained service floor | Fixed-set cap | Looser cap |
|---|---:|---:|---:|---:|---:|---:|
| Trace 1 | 1.179 | 1.175 | 2.354 | 3.097 | 3.574 | 4.118 |
| Trace 2 | 1.072 | 1.078 | 2.150 | 3.080 | 3.422 | 3.993 |
| Work | 1.081 | 1.086 | 2.167 | 3.084 | 3.537 | 4.070 |

In trace 1 the 97 rejections had 946 prior completions, 97 selected interruptions, 545 restored claims and 988 unclaimed slots. The oracle erased 624 prior and 405 older calls. Even that gross rejected figure was 2,353,827 ns against a 2,354,620.8 ns threshold. The three earlier returns add 128,084 ns under lane compression. Charging the slower successful batches from the fill replay below costs another 283,004 ns, leaving 2,198,907 ns. That combination is a sensitivity calculation. The independent caps show why the lane calculation cannot exclude every possible rebalancing.

## Queue replay

The [arithmetic replay](replay.py) uses each measured job's duration, claim-to-start lag and report delay. It starts each observed worker at its first claim and reuses the worker's measured gaps between calls in sequence. For an unobserved next claim, the first gap is bounded below by the measured cutoff (first report or last claim), followed by the median observed gap in that batch, or zero when absent. Ties preserve measured rank. An alternative uses four immediately available lanes, zero gaps and pure service on both sides of the comparison.

Workers draw uncertain jobs in original newest-first order. The oracle places the eligible jobs at the end in their original relative order. A free lane can start these delayed calls while the final uncertain jobs are running. The first report closes dispatch. All in-flight work finishes and the **highest-priority interruption** wins regardless of report order. On a completed probe, including one whose outer sweep later retries, every job must complete. The final join waits for the slowest lane. Unchanged work carries through, with no credit for less restoration.

The [fill replay](policies.csv) first holds the measured universe of jobs fixed. A positive delta means a shorter modeled interval. Tick 32 in ms follows.

| Capture | Span floor | Rejections | Earlier returns | Completed probes | Net | Net / floor | Instant unseen stop | Preserve refinement, instant stop |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Trace 1 | 23.546 | +1.862 | +0.150 | −0.274 | +1.738 | 7.38% | 10.0334% | 9.7365% |
| Trace 2 | 25.280 | +1.825 | +0.136 | −0.271 | +1.690 | 6.68% | 8.8400% | 8.5862% |
| Work | 27.388 | +1.867 | +0.154 | −0.270 | +1.751 | 6.39% | 8.7049% | 8.4690% |

The first trace's 79 completed probes ran all 2,095 jobs including 1,542 delayed calls. They cost 283,004 ns in added delay and recovered 8,830 ns from favorable packing on other completions. At 2,362,489 ns the instant-stop scenario has 7,868.2 ns of headroom. Removing that 8,830 ns favorable credit, adding 7,869 ns in costs, or finding more than 78,682 ns of unchanged tick work outside the span eliminates the sole crossing.

| Case | Fill, % of span floor across captures | Instant unseen stop, % | Open rejected batches |
|---|---:|---:|---:|
| Parked 500, all | 3.15–3.28 | 5.24–5.53 | 619–632 of 877 parallel |
| 500, 32 | 6.39–7.38 | 8.70–10.03 | 63–68 of 97 |
| 500, 33 | 4.60–6.42 | 10.22–13.56 | 42–47 of 78 |
| Parked 250, all | 1.66–1.75 | 4.21–4.47 | 323–326 of 368 parallel |
| 250, 101 | 0.85–1.71 | 12.42–14.85 | 22 of 22 |
| 250, 102 | 2.05–2.74 | 13.51–14.73 | 21 of 21 |
| Fly 120, all | 0 | 0 | No worker probes |

**Sensitivity.** On tick 32, simultaneous availability and no worker gaps gave 5.78–7.04% after subtracting the same simplified stock replay. A stricter hindsight mask, excluding support links, marked hazards, new onsets, ground boundaries, engine replans, explicit exits and possible refinements, gave 4.32–5.74%. Neither mask is a physical certificate. A barrier before all delayed work penalized completed probes in the first 250 capture by a net 3.912 ms and left only 1.02–1.18% over the 250 case with costless unknowns. A hypothetical 250 ns charge per modeled launch brought 250 tick 101 in trace 2 to −0.21%. It is a sensitivity input, never a measured duration of an unseen call. These ranges describe three captures of one workload and do not constitute confidence intervals.

## Missing observations and correctness obligations

**Newly available work.** The fixed replay marks the first free worker after the known uncertain prefix runs out, before assigning any delayed job. If an older slot was never claimed and this point precedes closure, its eligibility, interruption and duration are unknown. The [exposure counts](exposure.csv) distinguish these slots from claims completed and restored. Ties are flagged and allowed to claim. In trace 1 at 500 tick 32 there were 64 open rejections and two open earlier returns. The next slot in 44 of the 64 rejected batches was never measured in **any** repetition. Other captures are used for coverage only. Their service times are never substituted.

* Closure can be as early as that first free worker or as late as the known first report, assuming the known work retains its durations. In those 64 rejections the summed interval widths were 858,181 ns. This is uncertainty in the closure instant, not wall time saved. The favorable scenario makes the next unseen slot interrupt immediately, cancels delayed launches and still waits for every known job in flight. At the opposite extreme an unseen long call can extend the join beyond any measured value. There is no finite adverse bound from these data.
* The unseen suffix starts **below the lowest originally claimed slot**. Before this point every recorded interruption is already in flight. Thus an immediate new report cannot outrank the selected stop. The replay inserts the next unseen index and verifies the same selected index, disposition and exact time. It restores the newly claimed slot before surviving older claims in ascending physical order. A hypothetical unseen **higher** index invalidates that proof and is rejected by a negative test.
* In the 64 open rejections, immediate closure leaves 144 slots to restore, 171 fewer overall than the corresponding original restoration lists, but one batch now needs an extra slot. The 114,247 ns measured between join and return in these batches include restoration and other work. No separate cost per clone can be extracted. The model retains that entire duration and credits no time for fewer copies. Extra work could consume the small margin.
* A delayed job above the winner that did not run is a missing private result. The ordinary fill replay omits 370 such jobs in rejected probes and 30 in earlier returns on trace 1 tick 32. The earlier return restarts from the source. For a rejection inside the one-microsecond refinement band, [the caller](../../../../src/intercraft.rs) searches paired onsets for equality with the requested epoch, then clones the original piece before re-integrating. All nine potentially read omissions in the fixed replay belonged to probe 1075. Their source and measured onsets were all negative infinity. In the instant case there were ten possible reads. The equality test was unchanged in hindsight, as verified over all captures. The dedicated `refine` variant leaves all five possible refinement batches at original order and cost.
* If all prior results had to be present, the four-lane service floor for the union of retained and required jobs exceeds the instant replay's schedule by at least 450,722 ns across that tick's stopped batches. This is conditional on the measured service times. Requiring just the possible refinement reads proves **zero** added wall time by that check. Even the nine missing calls' 61,292 worker-ns could fit under other work. No invented copy or missing-job duration is needed for either statement.

**Decision.** The unrestricted gate is unresolved because the only crossing relies on open claims and an incomplete step denominator. The refinement-preserving replay fails the 10% screen in every capture. Neither result justifies a runtime change. An actual proof must exclude every intervening onset, interruption or relevant state change for the whole horizon, including later force and rotation changes, terrain edits, releases, material state, surfaces and buildings. It must preserve participant identity, error and stop order, exact intermediate epochs, required caller-visible results and restoration of lower-priority claims. No such proof is available here.

## Replay checks and reproduction

The [source check](identity.json) compares `25136534195e54fc415ea2ce9c08ab4260d4bd85` against `e7f8db9b8484ef589b5aadcede4f24b84f5c3475`. Only three test files behind `#[cfg(test)]` differ in the ledger input set. All other 1,404 entries match. The original private exports, clean and observer executable hashes, controls and nine raw files are pinned to the [accepted manifest](../ledger/combined/inputs.json) and collector `caa3acec2ea97612b95a3fdeedf69f41c23acd6f`. No release step clock or unrelated phase total enters this calculation.

The retained captures cover 181 ticks each for parked 500 and 250, plus fly 120 through 1,200 ticks, four workers, two trace processes and one work process each. The original FIFO replay matches worker, claim, start, end, first report, selected index, return time, restored range, unclaimed range, join and finalization for all 12,195 parallel probes among 22,335 total probes. Every modeled queue checks selection and relative versus absolute time, preserves all uncertain priorities, restores only executed lower claims in order, and tracks skipped work separately. The first-report-wins mutation fails in all [181 contested probes](contested.csv), including 93 rejections and 12 earlier returns at 500 and 76 rejections at 250. Combined tick 32 has 8, 6 and 7 contested rejections out of 97, distinct from seven in the first pre-integration trace.

The [original test](../ledger/base/contest.raw) has slot 8 report first, 10 win and 9 finish last in trial 174 probe 177. Its return is an earlier **absolute** time. The [combined rows](combined.raw) include probe 1106 where 11 reported first and 21 won with a rejection **duration**. The slice retains construction and mask records through tick 32 and the complete `B S J H Q I E` records of probes 1012, 1018, 1035, 1075, 1092 and 1106 from combined `trace1-500.raw`.

The lighter [join-only census](../ledger/base/census.csv) on the earlier control found 534–549 restored jobs across tick 32's rejections. The combined detailed captures have 543–556. For 250 ticks 101 and 102 the corresponding ranges are 65–69 versus 66–68 and 74–81 versus 75–81. These are descriptive counts across input and logging conditions, not a per-slot match or a clock comparison.

From this branch's repository root, use Python 3.10+ and the existing read-only capture root. No build or simulation is involved. Standalone tests use just the two checked-in raw slices.

```sh
set -eu
d=benchmarks/encounters/probe
s="$d/screen"
root=/private/tmp/astral-23-probe-ledger-745014cf-267/target/combined
python3 -B -m unittest discover -s "$s" -v
python3 -B -m unittest discover -s "$d/ledger" -v
mkdir -p target
out=$(mktemp -d "$PWD/target/screen.XXXXXX")
python3 -B "$s/verify.py" "$root"
python3 -B "$d/ledger/reduce.py" "$root/run" 25136534195e54fc415ea2ce9c08ab4260d4bd85 "$out/checks"
for file in logical trials coverage; do
    cmp "$out/checks/$file.csv" "$d/ledger/combined/$file.csv"
done
python3 -B "$s/screen.py" "$root" "$out/replayed"
for file in identity.json observed.csv policies.csv claims.csv contested.csv exposure.csv; do
    cmp "$out/replayed/$file" "$s/$file"
done
```

Keep the original source and capture root above and `/private/tmp/astral-23-probe-screen-e7f8db9b-267/target/screen/{rechecked,checked}` with the complete per-batch results. [Observed costs](observed.csv) are broken down by return type. `all` in the result column means the whole roster reached the endpoint. [Policies](policies.csv) include signed deltas and unchanged costs. [Claims](claims.csv) records which outcomes are still missing. `service` subtracts the paired simplified FIFO with its bias listed separately. `lane_less_debit_ns` is the fixed-lane gross oracle less slower successful probes under each model. `instant_extra_restored` is the signed change in the number of restored slots in open batches. A zero count for a probe-free tick indicates no covered work.
