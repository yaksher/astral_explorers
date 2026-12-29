"""Reader for a future observer export. Old clocks are never visibility evidence."""
import csv
import json
import sys
from collections import Counter, defaultdict, namedtuple
from itertools import chain
from pathlib import Path

from generate import BASE, HERE, LEDGER, PLAN, digest, need, pins
sys.path.insert(0, str(HERE.parent/'cancel'))
from cancel import FOCUS, Probe, restore
from reader import ROWS, ancestry, attempts, group, index, published

V = namedtuple('V', 'tick trial batch slot entries zero at token seen')
K = namedtuple('K', 'tick trial batch cleaned')


def decode(stream, stamp):
    rows, tokens, left = defaultdict(list), {}, {}
    for line_no, line in enumerate(stream, 1):
        code, *fields = line.rstrip('\n').split(',')
        values = [int(s) for s in fields]
        need(all(0 <= v < (1 << 64) for v in values), 'invalid unsigned field')
        if code == 'Z':
            need(values == [1, int(stamp), len(rows['B']), line_no-1] and not stream.read(),
                 'invalid end of stream')
            return rows, tokens, left
        if code == 'H':
            key = values[2], values[3]
            need(key not in tokens, 'duplicated publication')
            tokens[key] = values.pop()
        if code == 'Q':
            need(values[2] not in left, 'duplicated join')
            left[values[2]] = values.pop()
        cls = {'V': V, 'K': K}.get(code, ROWS.get(code))
        need(cls and len(values) == len(cls._fields), 'invalid row')
        rows[code].append(cls(*values))
    raise ValueError('missing footer')


def inspect(p, records, tokens, left, stamp):
    c = Counter(probes=1)
    markers = [r for r in records if isinstance(r, K)]
    seen = index((r for r in records if isinstance(r, V)), lambda v: v.slot)
    times = [p.b.begin, p.e.finish]
    for j in p.jobs.values():
        times.extend([j.begin, j.end])
        if p.pool:
            times.append(j.claim)
    need(all(bool(t) == stamp for t in times), 'mixed clock modes')
    if not p.pool:
        need(not (markers or seen or tokens) and left is None, 'poll outside Newest')
        return c
    if stamp:
        p.verify_fifo()
    else:
        p.stock()
    need(len(markers) == 1 and p.join <= markers[0].cleaned <= p.e.finish and
         left == p.unseen and seen.keys() == p.jobs.keys(), 'incomplete pool')
    need(all(r[:3] == p.b[:3] for r in [*markers, *seen.values()]), 'foreign scope')
    need(tokens.keys() == p.signals.keys(), 'missing report')
    reports = sorted((r for r in p.records if type(r).__name__ == 'H'), key=lambda h: tokens[h.slot])
    best, previous, notices = -1, 0, {}
    for seq, h in enumerate(reports, 1):
        best = max(h.slot, best)
        word = (p.b.batch << 32) | (seq << 16) | (best+1)
        need(0 < p.b.batch < 2**32 and seq < 65536 and best < 65535 and
             h.first == (seq == 1) and tokens[h.slot] == word and previous <= h.when,
             'wrong publication order or maximum')
        notices[word] = h
        previous = h.when
    eligible = {}
    for i, v in seen.items():
        j = p.jobs[i]
        need(v.entries == j.segments and v.zero <= min(j.replans, max(0, v.entries-1)),
             'segment gap or zero-time continuation missing')
        # The watch latches even on a clock tie. It counts later entries but
        # never reads NOTICE again, regardless of eligibility for credit.
        polls = max(0, (v.at or v.entries)-1)
        c['boundaries'] += max(0, v.entries-1)
        role = ('complete' if p.stop is None else 'required' if i > p.stop else
                'winner' if i == p.stop else 'restored')
        c[role+'_polls'] += polls
        c['polls'] += polls
        c['zero'] += v.zero
        if not v.at:
            need(not v.seen and not v.token, 'partial observation')
            continue
        need(2 <= v.at <= v.entries and v.token in notices and (v.token & 65535) > i+1,
             'wrong generation, entry or priority')
        h = notices[v.token]
        need(j.begin <= v.seen <= j.end and h.when <= v.seen and
             p.lanes[j.worker][-1] == i and role == 'restored', 'invalid observation')
        c['visible'] += 1
        if stamp and (v.seen == h.when or v.seen in (j.begin, j.end)):
            c['ties'] += 1
            continue
        eligible[i] = h.slot
    need(c['polls'] == sum(c[k+'_polls'] for k in ('complete','required','winner','restored'))
         and c['polls'] <= c['boundaries'], 'poll accounting')
    # A disappearing publication cannot authorize credit. Keep all original H
    # endpoints even if the reporter itself observed a cancellation opportunity.
    dropped = {}
    for i in [*(h.slot for h in reports), *(i for i in seen if i not in tokens)]:
        if i in eligible:
            if eligible[i] in dropped:
                c['dependent'] += 1
            else:
                dropped[i] = seen[i].seen
    live = [h for h in reports if h.slot not in dropped]
    restore(p, dropped, live)
    c.update(pool=1, jobs=len(seen), reports=len(reports), extra=len(p.expected.restored),
             unclaimed=p.unseen, contested=int(bool(reports) and p.first.slot != p.stop),
             suppressed=len(reports)-len(live), dropped=len(dropped))
    if stamp:
        old = max(j.end for j in p.jobs.values())
        new = max(dropped.get(i, j.end) for i, j in p.jobs.items())
        held = max([new, *p.signals.values()])
        exposure = min(old-new, p.end-held)
        worker = sum(p.jobs[i].end-t for i, t in dropped.items())
        need(0 <= exposure <= worker and held+p.tail+p.post <= p.e.finish, 'invalid credit')
        c.update(worker_ns=worker, elapsed_ns=exposure, last_job_gap_ns=p.join-old,
                 tail_ns=p.tail, cleanup_ns=markers[0].cleaned-p.join,
                 return_ns=p.e.finish-markers[0].cleaned, affected=int(exposure > 0))
    return c


def history(path, stamp, controls, common):
    with path.open() as stream:
        rows, tokens, left = decode(stream, stamp)
    cuts = ancestry(rows)
    published(rows, controls, cuts)
    attempts(rows, controls)
    groups = group(chain.from_iterable(rows[k] for k in 'SEJHQIVK'), lambda r: r.batch)
    need(set(groups) == {b.batch for b in rows['B']}, 'orphan records')
    identity = {k: sorted(rows[k]) for k in 'CMWPTDRXI'}
    identity['probe'] = []
    totals, census = defaultdict(Counter), []
    last = 0
    for b in sorted(rows['B'], key=lambda b: b.batch):
        records = groups[b.batch]
        p = Probe(b, records, cuts)
        need(0 <= b.tick < len(controls) and b.begin >= last, 'overlapping scopes')
        last = p.e.finish
        tk = {i: tokens[b.batch, i] for i in p.signals}
        totals[b.tick].update(inspect(p, records, tk, left.get(b.batch), stamp))
        if p.pool:
            census.append((b.tick, b.target, b.n, p.stop if p.stop is not None else -1))
        identity['probe'].append((b[:-1], p.e[:-1], sorted(p.slots.values())))
        zero = {r.slot:r.zero for r in records if isinstance(r,V)}
        for i, j in p.jobs.items():
            val = (j[:6], j[10:], zero.get(i))
            need(common.setdefault((b.batch, i), val) == val, 'changed common job')
    return identity, totals, census


def census_counts(path, expected):
    totals = defaultdict(Counter)
    with path.open() as stream:
        rows = list(csv.reader(stream))
    need(len(rows) == len(expected), 'census coverage')
    for row, (tick, target, n, winner) in zip(rows, expected):
        t, size, untouched, stop = map(int, row)
        need((t, size, stop) == (target, n, winner) and 0 <= untouched <= max(0, stop),
             'census changed outcome')
        totals[tick]['extra'] += max(0, stop-untouched)
    return totals
