"""Reduce the archived headless prices. See PLAN.md for preselected cases."""
import csv
from collections import defaultdict
from hashlib import sha256
from io import StringIO
from itertools import accumulate
from pathlib import Path
from statistics import median
import sys

from prices import ROOT, check, prices
from lookahead import FEES, MS, NS, P, attempt, choose, commands, phase_rows, read, run

STRESS = {"500": 30, "250": 43, "fly": 758}


def delta(a, b):
    return max((y - x for x, y in zip(a, b, strict=True)), default=0)


def record(case, block, load, profile, policy, sent, ticks, ref, base_views):
    trial = run(ticks, policy, sent)
    if case == "fly":
        check(trial.targets[sent.index(120*P)] == 120, "lost pitch boundary")
    views = list(phase_rows(trial.ends))
    aligned = views[0]
    check(len(views) == 28 and aligned == read(trial.ends), "phase coverage")
    d = [e - i*P for i, e in enumerate(trial.ends)]
    gaps = [b.gap - a.gap for a, b in zip(base_views, views)]
    misses = [b.missed - a.missed for a, b in zip(base_views, views)]
    return dict(case=case, block=block, load=load, inputs=profile, policy=policy,
                **trial.stats, due_tail=max(d), late=sum(x > P for x in d),
                debt=aligned.lag, repeats=aligned.repeats, unread=aligned.missed,
                gap=aligned.gap, publish_gap=max(y-x for x, y in zip([0]+trial.ends, trial.ends)),
                last=trial.ends[-1], drain=aligned.drain,
                worse_gap=sum(t > 0 for t in gaps), better_gap=sum(t < 0 for t in gaps),
                worse_unread=sum(t > 0 for t in misses), better_unread=sum(t < 0 for t in misses),
                inputs_n=len(sent), target_changes=sum(a != b for a, b in zip(ref.targets, trial.targets)),
                dispatch=delta(sent, trial.dispatch), public=delta(sent, trial.public),
                dispatch_delta=delta(ref.dispatch, trial.dispatch), public_delta=delta(ref.public, trial.public))


def boundary_sweep(case, block, load, ticks, quiet):
    # One independent injection from each clean charged attempt. Keep the same prefix.
    fee = FEES["charged"]
    probes = before = after = slip = worst_wait = worst_waste = 0
    selected = 0
    for i in range(1, len(ticks)):
        if case == "fly" and i == 120:
            continue
        start, due, parts = quiet.ends[i-1], i*P, ticks[i]
        if not choose("charged", ticks[i-1], due-start, False):
            continue
        selected += 1
        base = attempt(start, due, parts, "charged")
        bounds = list(accumulate(parts, initial=start+fee))
        check(base.end == quiet.ends[i], "bad prefix")
        for at in sorted({x+d for x in bounds+[due] for d in (-NS, 0, NS)}):
            probes += 1
            # Add one-ns drain calls through the first deadline strictly after
            # the probe, even for a poll extending across multiple periods.
            suffix = [[NS]] * (1 + max(0, at-due)//P)
            local = run([parts, *suffix], "charged", [at], epoch=due, ready=start, last=ticks[i-1])
            if at > due:
                after += 1
                check(local.targets[0] > 0 and local.ends[0] == base.end, "early admission")
                continue
            before += 1
            result = attempt(start, due, parts, "charged", at)
            joined = next((t for t in bounds if t >= at), at)
            expected = max(due, joined+fee) + sum(parts)
            check(result.end == expected and result.rule == "discard", "partial adoption")
            check(local.targets == [0] and local.ends[0] == expected, "lost pre-cut input")
            check(0 <= result.waste <= sum(parts), "unbounded duplicate")
            worst_wait = max(worst_wait, result.unblock - at)
            worst_waste = max(worst_waste, result.waste)
            slip += result.end > due + sum(parts)
    return dict(case=case, block=block, load=load, attempts=selected, probes=probes,
                discarded=before, after_cut=after, delayed=slip,
                max_dispatch_delta=worst_wait, max_wasted_work=worst_waste)


def prior_table():
    with (ROOT.parent / "slices/schedule.csv").open() as f:
        return {(r["case"], int(r["block"]), r["arm"]): r
                for r in csv.DictReader(f) if r["grant_hz"] == "0"}


def verify_base(case, block, arm, ticks, data):
    base = run(ticks, "immediate", [])
    v = read(base.ends)
    expected = data[case, block, arm]
    fields = dict(polls=sum(map(len, ticks)), work_ms=round(sum(map(sum, ticks))/MS, 4),
                  tick_over_60=sum(sum(t) > P for t in ticks), repeats=v.repeats, skipped=v.missed,
                  peak_debt=v.lag, gap_ms=round(v.gap*P/MS, 4), drain_ms=round(v.drain/MS, 4))
    for k, value in fields.items():
        check(str(value) == expected[k], (case, block, arm, k, value, expected[k]))


def study():
    data = prior_table()
    details, probes = [], []
    for case, block, stock, sliced in prices():
        for arm, original in (("stock", stock), ("sliced", sliced)):
            verify_base(case, block, arm, [[NS*x for x in part] for part in original], data)
        for load in ("original", "cluster"):
            ticks = [[x*NS*(2 if load == "cluster" and 0 <= i-STRESS[case] < 6 else 1) for x in part]
                     for i, part in enumerate(sliced)]
            for profile in ("quiet", "sparse", "active", "last"):
                sent = commands(case, len(ticks), profile)
                ref = run(ticks, "immediate", sent)
                base_views = list(phase_rows(ref.ends))
                for policy in FEES:
                    details.append(record(case, block, load, profile, policy, sent, ticks, ref, base_views))
            quiet = run(ticks, "charged", commands(case, len(ticks), "quiet"))
            probes.append(boundary_sweep(case, block, load, ticks, quiet))
    return details, probes


def summary(rows):
    groups = defaultdict(list)
    for r in rows:
        groups[r["case"], r["load"], r["inputs"], r["policy"]].append(r)
    for (case, load, inputs, policy), group in groups.items():
        check(len(group) == 6, "incomplete block")
        row = dict(case=case, load=load, inputs=inputs, policy=policy)
        for k in ("useful", "total", "overhead", "waste", "carried", "due_tail", "publish_gap", "last"):
            row[k+"_med_ms"] = round(median(r[k] for r in group)/MS, 5)
        for k in ("held", "carry", "discard", "split", "late", "repeats", "unread", "worse_gap",
                  "better_gap", "worse_unread", "better_unread", "inputs_n", "target_changes"):
            row[k] = sum(r[k] for r in group)
        for k in ("gap", "debt", "queue"):
            row[k+"_max"] = max(r[k] for r in group)
        for k in ("dispatch", "public", "dispatch_delta", "public_delta", "drain"):
            row[k+"_max_ms"] = round(max(r[k] for r in group)/MS, 6)
        yield row


def verdict(rows):
    ref = {(r["case"], r["load"], r["inputs"], r["block"]): r
           for r in rows if r["policy"] == "immediate"}
    wins = risk = worse = 0
    for r in rows:
        if r["policy"] != "charged":
            continue
        stock = ref[r["case"], r["load"], r["inputs"], r["block"]]
        if r["inputs"] == "quiet" and r["load"] == "original":
            if r["case"] == "500":
                wins += r["gap"] < stock["gap"]
            else:
                worse += r["gap"] > stock["gap"]
        risk += any((r["worse_gap"], r["worse_unread"], r["target_changes"],
                     r["dispatch_delta"] > 0, r["public_delta"] > 0))
    return ("REJECT" if wins < 4 or risk or worse else "review"), wins, worse, risk


def encode(rows):
    f = StringIO()
    w = csv.DictWriter(f, fieldnames=rows[0], lineterminator="\n")
    w.writeheader()
    w.writerows(rows)
    return f.getvalue().encode()


if __name__ == "__main__":
    results, tests = study()
    print("decision, wins, other aligned regressions, failing rows", verdict(results))
    files = {"summary": list(summary(results)), "probes": tests, "blocks": results}
    if len(sys.argv) == 2:
        Path(sys.argv[1]).mkdir(parents=True)
    for name, table in files.items():
        data = encode(table)
        print(name, len(table), sha256(data).hexdigest())
        if len(sys.argv) == 2:
            (Path(sys.argv[1])/f"{name}.csv").write_bytes(data)
        elif name == "blocks":
            check(sha256(data).hexdigest() == "bfad15aaf763f30bcad936c05abb4b36c66b9771d4c8c213ebe4500ab27ad8d5", name)
        else:
            check((ROOT/f"{name}.csv").read_bytes() == data, name)
