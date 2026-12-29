"""Offline replay of immutable Newest batches. Never execute the simulator."""
import argparse
import csv
import json
import shutil
import subprocess
import sys
from collections import Counter, defaultdict
from itertools import chain
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'screen'))
from replay import Probe, disposition
from verify import RUNTIME, LEDGER, inputs, need, digest
from reader import LABELS, ancestry, attempts, group, published, read

BASE = '7bf5060d14cb3b40180cf3e3128e68395a02a728'
PLAN = '8e0f3779e8c70cd84f759f0d987e2c5cf6c56597e25b6b7c59029441b1ecc325'
FOCUS = {'500': (32, 33), '250': (0, 45, 47, 101, 102, 169), 'fly': ()}
MODELS = ('instant', 'equal', 'lag500', 'lag2000', 'front', 'back', 'stale')
POISON = object()


def boundary(j, k, model):
    """Entry after k complete segments. One extra weight at the chosen edge."""
    n = j.segments
    need(0 < k < n, 'not an additional segment')
    return j.begin + (j.end - j.begin) * (k + (model == 'front')) // (n + (model in ('front', 'back')))


def discard(j, reports, model, order='Newest'):
    # reports in publication order, scoped to a single capture.
    if order != 'Newest' or not j.claim or j.phase or model == 'stale':
        return None
    lag = {'lag500': 500, 'lag2000': 2000}.get(model, 0)
    for h in reports:
        if h[:3] != j[:3] or h.slot <= j.slot:
            continue
        t = h.when + lag
        if t >= j.end:
            return None
        if model == 'instant':
            return max(t, j.begin), 0, h.slot
        for k in range(1, j.segments):
            poll = boundary(j, k, model)
            if t < poll < j.end:
                return poll, k, h.slot
        return None  # no later publication can give an earlier poll
    return None


def restore(p, dropped, live, omit=None):
    """Populate scratch, reduce reports, restore the speculative range, then read."""
    need((live[0] if live else None) == p.first, 'queue closure changed')
    stop = max((h.slot for h in live), default=None)
    need({h.slot for h in live} == p.signals.keys() - dropped.keys(), 'lost or false report')
    out = disposition(p.b, p.slots, p.jobs, stop, p.order)
    need(out == p.expected, 'changed serial result')
    source = [p.slots[i] for i in range(p.b.n)]
    scratch = source.copy()
    for i in p.order:
        scratch[i] = POISON if i in dropped else p.jobs[i]
    for i in out.restored:
        if i != omit:
            scratch[i] = source[i]
    # Independent serial walk up to AND including the first interruption.
    expected = source.copy()
    for i in reversed(range(p.b.n)):
        expected[i] = p.jobs[i]
        if i in p.signals:
            break
    need(scratch == expected and POISON not in scratch, 'corrupt pre-reader roster')
    return stop


def simulate(p, model):
    need(p.pool and p.b.first > 1 and model in MODELS, 'wrong pass or model')
    reports = [r for r in p.records if type(r).__name__ == 'H']
    reports.sort(key=lambda h: (h.when, not h.first))
    live, dropped = [], {}
    # Process each publication against the prefix that still exists. A suppressed
    # report can never authorize another discard. Equal-stamp jobs already ended.
    for h in reports:
        cut = discard(p.jobs[h.slot], live, model)
        if cut:
            dropped[h.slot] = cut
        else:
            live.append(h)
    for i in p.order:
        if i not in p.signals:
            cut = discard(p.jobs[i], live, model)
            if cut:
                dropped[i] = cut
    restore(p, dropped, live)
    saved = {}
    for i, (when, k, by) in dropped.items():
        j = p.jobs[i]
        need(i in p.expected.restored and i < by and by not in dropped, 'invalid cancellation')
        need(p.lanes[j.worker][-1] == i and j.claim <= j.begin <= when < j.end,
             'would change a claim or start')
        need(p.signals[by] <= when and (model == 'instant' or
             (p.signals[by] < when and 0 < k < j.segments)), 'future or terminal poll')
        saved[i] = j.end - when
    # Hold all start stamps, including the original silent lanes and gaps.
    # Even discarded reporters pay H-J overhead. Keep suppressed endpoints too
    # in a second, more conservative calculation.
    end = max(p.signals.get(i, j.end) - saved.get(i, 0) for i, j in p.jobs.items())
    held = max([end, *p.signals.values()])
    elapsed = p.join - (end + p.tail)
    need(0 <= p.end - held <= elapsed <= sum(saved.values()), 'bad join')
    need(p.e.finish - (end + p.tail + p.post) == elapsed, 'lost return gap')
    return dropped, live, elapsed, p.end - held, sum(saved.values())


def probes(path, controls):
    rows = group(read(path), lambda r: type(r).__name__)
    cuts = ancestry(rows)
    published(rows, controls, cuts)
    attempts(rows, controls)
    groups = group(chain.from_iterable(rows[k] for k in 'SEJHQI'), lambda r: r.batch)
    need(set(groups) == {b.batch for b in rows['B']}, 'orphan probe record')
    previous = 0
    for b in sorted(rows['B'], key=lambda r: r.batch):
        p = Probe(b, groups[b.batch], cuts)
        need(b.begin >= previous, 'overlapping probes')
        previous = p.e.finish
        if p.pool:
            p.verify_fifo()
        yield p


def chronological(p, dropped, live, elapsed):
    """Independent equal-cost check. Poll events run before tied publications."""
    events = [(t, 1, i, 0) for i, t in p.signals.items()]
    for i, j in p.jobs.items():
        for k in range(1, j.segments):
            stamp = ((j.segments-k)*j.begin + k*j.end) // j.segments
            events.append((stamp, 0, i, k))
    winner = -1
    ends = {i: j.end for i, j in p.jobs.items()}
    cuts, reports = {}, set()
    for t, signal, i, k in sorted(events):
        if i in cuts:
            continue
        if signal:
            winner = max(winner, i)
            reports.add(i)
        elif i < winner and t < ends[i]:
            cuts[i] = (t, k)
            ends[i] = t
    need(cuts == {i: cut[:2] for i, cut in dropped.items()} and
         reports == {h.slot for h in live}, 'event stream disagreement')
    last = max(ends.values())
    for i, when in p.signals.items():
        last = max(last, ends[i] + (when-p.jobs[i].end))
    need(p.join-last-p.tail == elapsed, 'chronological join mismatch')
    # Extra sensitivity preserving the gap after last J independently of H.
    return min(elapsed, max(j.end for j in p.jobs.values()) - max(ends.values()))


def measure(p, show):
    c = Counter(probes=1, scope_ns=p.span)
    if not p.pool:
        c.update(serial=1, serial_jobs=len(p.jobs))
        return c
    n = {i: max(0, j.segments - 1) for i, j in p.jobs.items()}
    polls = sum(n.values())
    c.update(pool=1, jobs=len(n), untouched=p.unseen, restored=len(p.expected.restored),
             reports=len(p.signals), polls=polls, tail_ns=p.tail, post_ns=p.post,
             terminal=sum(j.segments <= 1 for j in p.jobs.values()))
    c[['complete', 'earlier', 'reject'][p.e.kind]] += 1
    if not p.first:
        c['complete_polls'] = polls
    else:
        c.update(required_polls=sum(n[i] for i in p.jobs if i > p.stop),
                 winner_polls=n[p.stop], restored_polls=sum(n[i] for i in p.expected.restored),
                 contested=int(p.first.slot != p.stop), refine=int(p.must_refine))
    for model in MODELS:
        dropped, live, elapsed, held, work = simulate(p, model)
        if model == 'instant':
            ceiling = elapsed
        need(elapsed <= ceiling, 'continuous ceiling exceeded')
        c[model + '_ns'] = elapsed
        c[model + '_jobs'] = len(dropped)
        c[model + '_worker_ns'] = work
        if model == 'equal':
            c['last_job_ns'] = chronological(p, dropped, live, elapsed)
            reached = polls - sum(n[i] - k for i, (_, k, _) in dropped.items())
            c.update(held_ns=held, reached=reached, affected=int(bool(dropped)),
                     joined=int(elapsed > 0), suppressed=len(p.signals)-len(live),
                     refine_drops=len(dropped) if p.must_refine else 0,
                     earlier_ns=elapsed if p.e.kind == 1 else 0,
                     reject_ns=elapsed if p.e.kind == 2 else 0,
                     later_trigger=sum(by != p.first.slot for _, _, by in dropped.values()))
            if show and (dropped or (p.first and p.first.slot != p.stop)):
                show(p, dropped, live, elapsed, work)
    need(not c['stale_jobs'] and c['equal_ns'] == c['earlier_ns'] + c['reject_ns'],
         'stale or control effect')
    return c


def summarize(path, controls, case, label, events):
    ticks = defaultdict(Counter)
    def details(p, dropped, live, elapsed, work):
        events.writerow([case, label, p.b.tick, p.b.trial, p.b.batch, p.e.kind, p.e.value,
                         p.first.slot, p.stop, p.unseen, p.tail, elapsed, work,
                         ' '.join(str(h.slot) for h in live),
                         ' '.join(f'{i}/{p.jobs[i].tag}/{by}/{k}/{p.jobs[i].segments}/{p.jobs[i].end-t}'
                                  for i, (t, k, by) in sorted(dropped.items()))])
    for p in probes(path, controls):
        t = p.b.tick
        need(0 <= t < len(controls), 'invalid tick')
        ticks[t].update(measure(p, details if t in FOCUS[case] else None))
    history = Counter()
    for c in ticks.values():
        history.update(c)
    for tick in ('all', *FOCUS[case]):
        c = history if tick == 'all' else ticks[tick]
        need(c['polls'] == sum(c[k + '_polls'] for k in ('required', 'complete', 'winner', 'restored')),
             'poll accounting')
        need(c['pool'] + c['serial'] == c['probes'], 'probe accounting')
        c['break_even_ns'] = round(c['equal_ns'] / c['polls'], 3) if c['polls'] else ''
        yield [case, label, tick, len(controls) if tick == 'all' else 1], c


def run(root, out):
    need(digest(HERE/'plan.md') == PLAN, 'changed screen rules')
    subprocess.run(['git', 'diff', '--exit-code', RUNTIME, BASE, '--', 'src/debris_parallel.rs',
                    'src/debris.rs', 'src/intercraft.rs', 'examples/saturn_crash.rs'], check=True)
    need(inputs(root, RUNTIME) == json.loads((LEDGER/'combined/inputs.json').read_text()),
         'unrecognized recording')
    with (root/'controls.csv').open() as stream:
        controls = group(csv.DictReader(stream), lambda r: r['case'])
    need(shutil.disk_usage(out.parent).free >= 1024**3 + 40*1024**2, 'insufficient free disk')
    out.mkdir()
    rows = []
    with (out/'events.csv').open('x') as stream:
        events = csv.writer(stream, lineterminator='\n')
        events.writerow('case capture tick trial batch kind value_bits first stop untouched tail_ns '
                        'elapsed_ns worker_ns retained_slots cuts'.split())
        for case in FOCUS:
            ref = controls[case]
            need([int(r['tick']) for r in ref] == list(range(1200 if case == 'fly' else 181)),
                 'incomplete control')
            for label in LABELS:
                rows.extend(summarize(root/f'{label}-{case}.raw', ref, case, label, events))
    columns = ('probes pool serial serial_jobs complete earlier reject refine contested jobs '
               'terminal reports restored untouched polls complete_polls required_polls winner_polls '
               'restored_polls reached break_even_ns affected joined suppressed later_trigger '
               'refine_drops scope_ns tail_ns post_ns held_ns last_job_ns earlier_ns reject_ns').split()
    for m in MODELS:
        columns.extend([m + '_jobs', m + '_ns', m + '_worker_ns'])
    with (out/'summary.csv').open('x') as stream:
        w = csv.writer(stream, lineterminator='\n')
        w.writerow(['case', 'capture', 'tick', 'ticks', *columns])
        for key, c in rows:
            w.writerow(key + [c[k] for k in columns])
    need(sum(path.stat().st_size for path in out.iterdir()) < 40 * 1024**2, 'output quota')


if __name__ == '__main__':
    args = argparse.ArgumentParser()
    args.add_argument('root', type=Path)
    args.add_argument('out', type=Path)
    opts = args.parse_args()
    run(opts.root, opts.out)
