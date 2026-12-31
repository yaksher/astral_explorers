"""Reconcile every observed attempt and measure reach on the unmodified path."""
from collections import Counter
import csv
from pathlib import Path
from types import SimpleNamespace as Row
import sys

from run import CASES


def parse(root, case):
    with (root / (case + '-work.csv')).open() as f:
        work = list(csv.DictReader(f))
    ticks = []
    group = []
    prev = a = cap = shortened = None
    tick = None
    direct = root.parent.name == 'chord'
    for line in (root / (case + '.log')).read_text().splitlines():
        tag, *x = line.split()
        if tag == 'T':
            assert tick is None and int(x[0]) == len(ticks)
            n = len(ticks)
            tick = Row(n=n, start=float(x[1]), start_jobs=int(x[2]), start_segments=int(x[3]),
                       work=work[n], trials=[], spans=[], events=[], changes=[], caps_applied=[])
            if n:
                assert tick.start == ticks[-1].end
            cursor = tick.start
            ticks.append(tick)
            prev = a = None
            group = []
        elif tick is None:
            continue  # Deck setup or the driver's final clock-disabled summary.
        elif tag == 'U':
            tick.end, tick.state = float(x[0]), x[1]
            assert tick.start < tick.end <= tick.start + 1/60 + 1e-9 and x[2] == 'false'
            assert cursor <= tick.end
            tick.jobs = int(x[3]) - tick.start_jobs
            tick.segments = int(x[4]) - tick.start_segments
            assert len(tick.trials) == int(tick.work['trials']), (case, n, len(tick.trials), tick.work)
            assert not group and cap is None and shortened is None and all(b.kind for b in tick.trials)
            assert sum(b.jobs for b in tick.trials) <= tick.jobs
            assert sum(b.segments for b in tick.trials) <= tick.segments
            before_hits = int(ticks[-2].work['hits']) if n else 0
            assert int(tick.work['hits']) == before_hits + len(tick.events)
            assert all(tick.start <= t <= tick.end for t, _ in tick.events)
            assert all(a[0] <= b[0] for a, b in zip(tick.events, tick.events[1:]))
            tick = None
        elif tag == 'H':
            tick.events.append((float(x[0]), line))
        elif tag in ('P', 'C', 'S', 'X'):
            if tag == 'P':
                companions = int(x[4])
            if tag == 'X':
                assert x[0] == 'true'
            assert not group, (case, n, tag)
            prev = None
        elif tag == 'L':
            assert direct and prev and prev.cap and not group and shortened is None
            start, original, shortened = map(float, x)
            assert start == prev.end and original > shortened == start + prev.cap[2]
            tick.caps_applied.append((start, original, shortened))
        elif tag == 'A':
            a = Row(tick=n, start=float(x[0]), proposal=float(x[1]), limit=float(x[2]),
                    count=int(x[3]), hits=int(x[4]), pairs=int(x[5]), rev=int(x[6]),
                    j=int(x[7]), s=int(x[8]), kind=None, early=0, ground=False, speed=None)
            assert cursor <= a.start < a.proposal
            cursor = a.start
            a.direct = shortened is not None
            if shortened is not None:
                assert shortened == a.proposal
                shortened = None
            if group:
                assert group[-1].start == a.start
                assert group[-1].kind in ('floor', 'ground', 'sweep', 'roster', 'rebound')
            elif prev:
                assert prev.end == a.start
                prev.next = a
            group.append(a)
            tick.trials.append(a)
        elif tag == 'E':
            a.early += 1
        elif tag == 'W':
            a.speed = float(x[1])
        elif tag == 'B':
            a.trial = float(x[0])
            a.jobs = int(x[1]) - a.j
            a.segments = int(x[2]) - a.s
        elif tag == 'G':
            a.ground = True
        elif tag == 'R':
            a.kind = 'ground' if a.ground else x[0]
            a.retry = float(x[1])
            if a.kind == 'floor':
                assert a.retry > 0 and a.start + a.retry < a.trial
        elif tag in ('F', 'D'):
            a.kind = 'full' if tag == 'F' else 'prefix'
        elif tag == 'Z':
            a.kind = 'zero'
            group = []
            prev = None
        elif tag == 'K':
            assert cap is None
            cap = tuple(map(float, x))
            tick.changes.append(cap)
        elif tag == 'N':
            if group and not group[-1].kind:
                group[-1].kind = 'other'
            span = Row(tick=n, end=float(x[0]), limit=float(x[1]), tiny=x[2] == 'true',
                       short=x[3] == 'true', grow=x[4] == 'true', pairs=int(x[5]),
                       count=int(x[6]), hits=int(x[7]), rev=int(x[8]), attempts=group,
                       next=None, companions=companions, prev=prev)
            if group:
                first = group[0]
                span.dt = span.end - first.start
                span.floor = [b for b in group if b.kind == 'floor']
                span.stable = (first.count, first.hits, first.rev) == (span.count, span.hits, span.rev)
                assert span.dt >= 0
            else:
                span.dt = 0
                span.floor = []
                span.stable = False
            assert cursor <= span.end
            cursor = span.end
            span.cap = cap
            if cap is not None:
                assert eligible(span) and eligible(prev)
                assert cap == (span.end, span.dt * 4, new_limit(span))
                assert span.limit == cap[1 if direct else 2] and cap[2] < cap[1]
                cap = None
            tick.spans.append(span)
            prev = span
            group = []
        else:
            raise ValueError(line)
    assert tick is None and len(ticks) == len(work) == int(CASES[case][2])
    return ticks


def eligible(s):
    return bool(s and s.companions and s.count >= 16 and s.stable and s.dt > 0
                and s.floor and s.attempts[-1].kind == 'full'
                and not any(a.early for a in s.attempts)
                and all(a.kind == 'floor' and a.speed >= 10 for a in s.attempts[:-1]))


def new_limit(s):
    dt = 1 / 60
    return max(s.dt * 2, min(dt / 12, max(dt / 96, s.attempts[-1].limit / 4)))


def reach(rows):
    any_floor = [s for t in rows for s in t.spans if s.floor and s.dt > 0]
    two = [s for s in any_floor if s.prev and s.prev.floor and s.prev.dt > 0]
    stable = [s for s in two if s.stable and s.prev.stable]
    visible = [s for s in stable if s.next]
    proposed = [s for s in visible if s.next.proposal > s.end + 2 * s.dt]
    long = [s for s in proposed if s.next.trial > s.end + 2 * s.dt]
    again = [s for s in long if s.next.kind == 'floor']
    hits_first = [s for s in again if s.next.retry <= 2 * s.dt]
    eligible_long = [s for s in long if eligible(s) and eligible(s.prev)
                     and s.dt < 1 / 60 / 8 and not (s.tiny and s.short)
                     and s.limit == 4 * s.dt and s.next.trial > s.end + new_limit(s)]
    return dict(floor_spans=len(any_floor), consecutive=len(two), stable=len(stable),
                next_trial=len(visible), proposal_over_2x=len(proposed), actual_over_2x=len(long),
                floor_again=len(again), retry_within_2x=len(hits_first),
                full=sum(s.next.kind == 'full' for s in long),
                prefix=sum(s.next.kind == 'prefix' for s in long),
                eligible_over_cap=len(eligible_long),
                eligible_floor=sum(s.next.kind == 'floor' for s in eligible_long),
                eligible_within_cap=sum(s.next.kind == 'floor' and s.next.retry <= new_limit(s)
                                        for s in eligible_long))


def totals(rows):
    trials = [a for tick in rows for a in tick.trials]
    kinds = Counter(a.kind for a in trials)
    groups = {'full': {'full'}, 'floor': {'floor'}, 'other_reject': {'ground', 'sweep', 'rebound', 'roster'},
              'replay_or_zero': {'prefix', 'zero', 'other'}}
    result = dict(trials=len(trials), caps=sum(len(t.changes) for t in rows),
                  caps_with_next=sum(s.cap is not None and s.next is not None for t in rows for s in t.spans),
                  direct_cuts=sum(len(t.caps_applied) for t in rows),
                  direct_floor=sum(a.direct and a.kind == 'floor' for a in trials),
                  direct_full=sum(a.direct and a.kind == 'full' for a in trials),
                  direct_prefix=sum(a.direct and a.kind == 'prefix' for a in trials),
                  accepted=sum(s.dt > 0 for t in rows for s in t.spans),
                  early=sum(a.early for a in trials))
    for kind in ('full', 'prefix', 'zero', 'other', 'floor', 'ground', 'sweep', 'rebound', 'roster'):
        result[kind] = kinds[kind]
    for key in ('jobs', 'segments'):
        result[key] = sum(getattr(t, key) for t in rows)
        remaining = result[key]
        for group, classes in groups.items():
            count = sum(getattr(a, key) for a in trials if a.kind in classes)
            result[group + '_' + key] = count
            remaining -= count
        result['outside_' + key] = remaining
    for key in ('refinements', 'casts', 'coupled_steps', 'batches'):
        result[key] = sum(int(t.work[key]) for t in rows)
    ordered = sorted(len(t.trials) for t in rows)
    for k in (95, 99):
        result[f'p{k}_trials'] = ordered[(k * len(rows) - 1) // 100]
    result['peak_trials'] = ordered[-1]
    result['peak_tick'] = max(rows, key=lambda t: len(t.trials)).n
    result['starts'] = sum(len(t.events) for t in rows)
    for key in ('debris', 'edits', 'hits', 'parts_lost', 'status'):
        result[key] = rows[-1].work[key]
    result['end_s'] = rows[-1].end
    return result


def save(out, name, rows):
    with (out / name).open('w', newline='') as file:
        writer = csv.DictWriter(file, fieldnames=rows[0], lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


KEY = {'500': [30, 31, 32, 33, 101, 105], '250': [45, 47, 61, 66, 101, 102, 118], 'fly': [760], '160': [100]}


def windows(case, ticks):
    yield 'all', ticks
    for n in KEY[case]:
        yield n, [ticks[n]]


def witnesses(arm, case, ticks):
    # First nominal changes in the two primary cases. Preserve the next
    # two attempts even when the actual trial clock did not change.
    for n, epoch in {'500': [(30, 0.5109243753686219)], '250': [(61, 1.0369882135174717)]}.get(case, []):
        starts = ticks[n].trials
        i = next(i for i, a in enumerate(starts) if a.start == epoch)
        for offset, a in enumerate(starts[i:i+2]):
            yield dict(arm=arm, case=case, tick=n, offset=offset, start_s=a.start, limit_s=a.limit,
                       proposal_s=a.proposal, trial_s=a.trial, pairs=a.pairs, result=a.kind)


def summarize(base, out, arms):
    out.mkdir()
    work, observed, example = [], [], []
    for arm in arms:
        for workers in ['1', '4']:
            root = base / arm / workers
            for case in CASES:
                ticks = parse(root, case)
                if workers == '1':
                    example.extend(witnesses(arm, case, ticks))
                for n, rows in windows(case, ticks):
                    work.append(dict(arm=arm, workers=workers, case=case, tick=n, **totals(rows)))
                    if arm == 'stock' and workers == '4':
                        observed.append(dict(case=case, tick=n, **reach(rows)))
                for kind in (['work', 'trace', 'markers'] if arm != 'stock' else ['work', 'trace']):
                    name = f'{case}-{kind}.csv'
                    assert (root / name).read_bytes() == (base / arm / '1' / name).read_bytes()
    save(out, 'work.csv', work)
    save(out, 'first.csv', example)
    if observed:
        save(out, 'reach.csv', observed)


if __name__ == '__main__':
    summarize(Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3:])
