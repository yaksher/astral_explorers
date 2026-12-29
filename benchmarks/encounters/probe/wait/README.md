# Waiting for the previous floor winner · 23-probe-wait

**Stop.** Even removing every speculative claim below the actual winner on
the immediately shorter first probe falls short of 1 diagnostic ms in each
500/32 recording. Holding below the **previous** winner also adds modeled
delay at 250/101 and 250/102 in all three. Keep the current queue. These
are arithmetic differences on instrumented stock histories, conditional
on fixed endpoints. Other schedules could change the endpoints.

## Parked 500 m/s, tick 32

| Recording | All retries ceiling, ns | Same recorded inputs ceiling, ns | Successful first probe delay, ns | Interrupted probe delay, ns | Net exposure, ns |
|---|---:|---:|---:|---:|---:|
| trace1 | 721293 | 299541 | 376711 | 245792 | −622503 |
| trace2 | 703247 | 292165 | 364086 | 227541 | −591627 |
| work | 719459 | 298084 | 380496 | 247542 | −628038 |

All three confirm **35 repeated rejections in 97 shorter retries** from
the [earlier 451/452 shadow](../../strike/retry/README.md#what-repeats).
There were 177 outer trials, one without a probe. The 97 retries contained
100 floor probes. Their first probes returned 59 successes, three earlier
absolute times and 35 rejection durations. The three additional probes
belonged to the same outer trials as those earlier returns. None added
exposure even in an expanded ceiling. The older [group count](../../strike/retry/work.py)
checked terrain snapshot and absence of world supports. Matching its counts
on 453/454 does not recover those two tests from the ledger.

The paired mask differed on 55 retries. The remaining 42 include 29
successful first probes and 13 interrupted ones. The charged model earns
zero positive stop gain here. In trace1 batch 1092, for example, the
previous winner was slot 21. Slot 10 reported first but 11 won. The
hindsight ceiling of 75,167 ns requires dropping work below 11. A rule
waiting for 21 has to release the lower range when 21 completes normally.

## Separate histories and controls

[All 33 rows](summary.csv) preserve each recording. Positive means less
modeled elapsed work. Each cell below gives the favorable ceiling and
charged net in diagnostic nanoseconds. Full histories are sums across
their own ticks. No aggregation across captures.

| Case and tick | Eligible / retries | trace1 | trace2 | work |
|---|---:|---:|---:|---:|
| 500 all 181 | 348 / 881 | 1592128 / −3963590 | 1584621 / −4023799 | 1631418 / −4011114 |
| 500 33 | 40 / 78 | 185792 / −396044 | 215916 / −405959 | 200876 / −411752 |
| 250 all 181 | 161 / 370 | 122622 / −1343208 | 133707 / −1300343 | 135791 / −1366668 |
| 250 0 | 0 / 2 | 0 / 0 | 0 / 0 | 0 / 0 |
| 250 45 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| 250 47 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| 250 101 | 6 / 22 | 14208 / −56834 | 16208 / −51833 | 12083 / −55458 |
| 250 102 | 11 / 21 | 22291 / −137750 | 30417 / −110963 | 27458 / −131709 |
| 250 169 | 0 / 5 | 0 / 0 | 0 / 0 | 0 / 0 |
| Fly 120 all 1200 | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |

At 250, tick 0 has 43 serial probes and three trials without one. All 57
and 15 trials at 45 and 47 respectively have no floor probe. At 101 and
102 all six and eleven eligible calls respectively complete successfully,
so their delay alone fails the control gate. At 169 every retry changes
the mask. Fly has 3,263 solo probes, 1,121 trials without probes and no
parallel floor joins. No control receives credit for a missing probe.

## Single rule and limits

1. Walk consecutive T trials within a tick. A prior final E of kind 2
   must match its R rejection and shorter duration. Use only the next
   trial's first B, at the same start bits and strictly shorter actual
   floor target than that final B. Never skip a trial lacking a probe.
   Kind 1 is an absolute earlier time within advance_trial. It cannot arm
   the next trial. Keep the observed outer decisions and all X refinements.
2. **Favorable screen first.** Ignore changed eligibility. For every
   interrupted parallel first B keep the endpoints for all claims down to
   and including the actual winning slot. Erase the entire claimed range
   below it, even losing reports. Let L be the last J end or H report,
   and P the last such retained endpoint. Replace E.finish by
   P + (Q.joined − L) + (E.finish − Q.joined). Thus credit is L − P,
   preserving the whole observed join tail and postwork. Successful and
   serial probes earn zero. The CSV includes the separate sensitivity
   with every nested group too. Erased and losing counts are for first
   probes only. This hindsight maximum uses no worker-time sum.
3. **Observable subset.** Require prior D=4, both parallel Newest,
   matching original/private companion offsets, terrain revision and full
   ordered S fields (tag, birth, start, parts, flags, onset and paired
   policy), no recorded debris support link. Count mask, roster and other
   context mismatches separately. These are proxies. The ledger lacks
   terrain snapshot identity, full support graph, companion participant
   mask and complete source and scratch fields. No claim of proven live
   eligibility. The subset ceiling still uses hindsight.
4. **Charged sensitivity.** The only priority input is the previous
   final serial winner k. Preserve descending claims through k. A closure
   before reaching k or no lower recorded claim leaves the batch alone.
   If k itself reports, withhold all lower claims. Otherwise use its
   recorded J end as an optimistic release. Rigidly shift all lower claim,
   start, job end and report stamps by max(0, release − first lower claim).
   This preserves lower spacing, assignment and service. Drop unissued
   claims strictly after the first closure at or above k. At ties admit
   the claim first. Never cancel a started job or use a prior outcome for
   the new physics. Preserve the same tail and postwork as above.
5. Select the largest retained report and compare the serial result,
   duration or absolute time and pre-refinement slot projections. Restore
   only claimed extras. Unissued slots retain originals. Check against an
   independent descending walk to the first interruption. Higher jobs,
   superseding reports and the winning endpoint are never suppressed.
   A lower winner can move later with the shifted suffix. Net equals stop
   gain minus stop delay minus successful delay. No new wakeup or guard
   charge. Release visibility, actual dispatch and free lane reuse are
   unknown. A delayed first report with unclaimed slots can expose more
   work (unknown_suffix, 9/8/9 batches at 500/32). No extrapolation for
   that work. Even omitting all interrupted-probe delays leaves both 250
   focus failures intact. These checks cannot prove private game equality.

## Reproduce

Run at this checkout with the unmodified [combined manifest](../ledger/combined/inputs.json)
and files in /private/tmp/astral-23-probe-ledger-745014cf-267/target/combined/run.
Input manifest SHA-256 is `200211e4d98d27881f9f3c4056d7c1109e2636c1bb7229b688fbbec0aed5c842`.
Only offline reads and stdout are needed.

```sh
d=benchmarks/encounters/probe/wait
python3 -B "$d/wait.py" | cmp - "$d/summary.csv"
python3 -B "$d/check.py"
```

[Reducer](wait.py) checks the recorded source, binary and hook manifests,
nine histories, control rows, ancestry, trial order, X and public rosters,
batch and report consistency, original FIFO replay and each
[logical traversal hash](../ledger/combined/logical.csv). Relevant modules
and fixture match between 25136534 and fe44308c. [Checks](check.py)
independently recover the three ceilings using recorded I rows and
exercise contested reports, previous-only priority, changed masks,
missing trials, probes, reports and jobs, invalid prefixes, success delay,
both return conventions and closed claims. Deterministic CSV SHA-256
`9582419553e8f4e5b9b6bba8412033a0c06a8c99c75b03acf72778d6b47c3d4c`.
No simulator execution, timing, candidate or runtime change.
