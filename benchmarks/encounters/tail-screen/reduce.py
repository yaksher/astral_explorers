"""Reduce exact epochs and observed worker groups, without a cost clock."""
from collections import Counter, defaultdict
from dataclasses import dataclass
from hashlib import sha256
import csv
import gzip
import math
from pathlib import Path
import struct
import sys

from capture import CASES, D

MEASURES = ('segments', 'solves', 'touches', 'wear', 'marks')


def bits(value):
    return int.from_bytes(struct.pack('>d', float(value)), 'big')


@dataclass
class Job:
    slot: int
    target: int
    end: int
    all: list
    tail: list
    lane: str = 'serial'
    extra: bool = False

    @classmethod
    def parse(cls, line):
        tag, *data = line.split()
        assert tag == 'J' and len(data) == 13
        slot, target, end, *v = map(int, data)
        assert end <= target and all(0 <= a <= b for a, b in zip(v[5:], v[:5]))
        assert v[5] in (0, 1) and (not v[5] or target == end)
        return cls(slot, target, end, v[:5], v[5:])


def pool(args, lines):
    """Reconstruct the serial frontier and distinguish jobs past the stop."""
    newest, count, stop, workers = map(int, args)
    jobs = []
    for n in range(workers):
        tag, length = next(lines).split()
        assert tag == 'W' and int(length) > 0
        for _ in range(int(length)):
            job = Job.parse(next(lines))
            job.lane = 'last' if n + 1 == workers else 'other'
            jobs.append(job)
    jobs.sort(key=lambda j: j.slot, reverse=bool(newest))
    order = list(range(count))[::(-1 if newest else 1)]
    assert [j.slot for j in jobs] == order[:len(jobs)]
    assert next((j.slot for j in jobs if j.end < j.target), -1) == stop
    assert stop != -1 or len(jobs) == count
    if stop != -1:
        for j in jobs[order.index(stop)+1:]:
            j.extra = True
    return jobs


def add(counter, name, job, values):
    for key, value in zip(MEASURES, values):
        counter[name + key] += value
        counter[job.lane + '_' + name + key] += value
        if job.lane != 'other':
            counter['path_' + name + key] += value


def shadow_clock(batch, jobs):
    """Substitute completion tokens for terminal endpoints and reselect the stop."""
    end, until, multi, newest, count, *_ = batch
    assert multi and end == until
    clock = end
    order = list(range(count))[::(-1 if newest else 1)]
    # Past-stop claims were restored. A tight refine_ground call is
    # outside this queue and has no slot.
    roster = [j for j in jobs if j.slot >= 0 and not j.extra]
    for pos, j in enumerate(roster):
        assert j.slot == order[pos] and j.target == clock
        result = clock if j.tail[0] else j.end
        assert result == j.end
        if result < clock:
            clock = result
            if newest:
                assert pos + 1 == len(roster)
                return clock
    assert len(roster) == count
    return clock


def classify(c, batch, jobs, kind):
    """The early strategy needs one resume pass. A staged strategy needs up to two."""
    end, until, multi, _, count, *flags = batch
    paired = flags[0] if flags else ''
    assert len(paired) == count
    c['batches'] += 1
    # Include the solo fly case for direct earlier stops only. The solo probe
    # has two passes. Its serial indices are not assigned in this diagnostic.
    if end != until:
        assert not multi
        return
    early = kind in ('inner', 'floor')
    late = kind in ('sweep', 'prefix', 'zero')
    parallel = any(j.lane != 'serial' for j in jobs)
    active = [j for j in jobs if j.tail[0] and j.target == end]
    if multi:
        # Isolated ground refinement calls have a strictly smaller target.
        assert all(0 <= j.slot < count for j in active)
    if not active:
        return
    c['saved_contexts'] += len(active)
    unpaired = 0
    for j in active:
        if multi and paired[j.slot] == '0':
            unpaired += 1
            add(c, 'unpaired_', j, j.tail)
            if late:
                add(c, 'late_', j, j.tail)
        add(c, 'eligible_', j, j.tail)
        if early:
            add(c, 'early_', j, j.tail)
            if j.extra:
                c['speculative'] += 1
    if early:
        return
    # Estimate nonempty passes with compacted lists. Count a new join
    # only when the original batch was parallel and there are 2+ tails.
    for name, group in [('simple', [len(active)]),
                        ('staged', [len(active)-unpaired, 0 if late else unpaired])]:
        for n in group:
            if n:
                c[name + '_passes'] += 1
                c[name + '_joins'] += int(parallel and n > 1)
                c[name + '_resumed'] += n


def parse(root):
    with (root / 'work.csv').open() as f:
        work = list(csv.DictReader(f))
    with (root / 'markers.csv').open() as f:
        marks = list(csv.DictReader(f))
    calls, phases = [], defaultdict(Counter)
    canonical = sha256()
    in_trial = waiting = False
    call = batch = None
    with gzip.open(root / 'log.gz', 'rt') as lines:
        for line in lines:
            tag, *data = line.split()
            if tag in ('T', 'A', 'B', 'E', 'D', 'R', 'U'):
                canonical.update(line.encode())
            if tag == 'T':
                tick, start = map(int, data)
                assert tick == len(calls) and call is None
                assert bits(marks[tick]['start_s']) == start
                call = Counter(casts=int(work[tick]['casts']))
            elif tag == 'U':
                end, trials = map(int, data)
                assert end == bits(marks[tick]['end_s']) and end > start
                assert not waiting and not in_trial and batch is None
                assert call['trials'] == trials == int(work[tick]['trials'])
                calls.append(call)
                call = None
            elif tag == 'A':
                assert not in_trial and not waiting
                began, proposal, roster = map(int, data)
                assert start <= began < proposal
                call['trials'] += 1
                in_trial = True
            elif tag == 'B' and in_trial:
                assert batch is None
                batch = [*map(int, data[:5]), *data[5:]]
                assert batch[4] == roster
                jobs = []
            elif tag in ('J', 'P'):
                group = [Job.parse(line)] if tag == 'J' else pool(data, lines)
                call['joins'] += int(tag == 'P')
                for j in group:
                    if not j.extra:
                        canonical.update(str((j.slot, j.target, j.end, j.all, j.tail)).encode())
                    add(call, '', j, j.all)
                    add(call, 'terminal_', j, j.tail)
                if batch is not None:
                    jobs.extend(group)
            elif tag == 'D' or (tag == 'E' and in_trial):
                assert batch is not None
                kind = 'inner' if tag == 'E' else data[0]
                if kind == 'inner':
                    assert began < int(data[0]) < batch[0]
                else:
                    assert int(data[1]) == batch[0]
                    if kind in ('floor', 'sweep', 'prefix'):
                        assert began < int(data[2]) < batch[0]
                    elif kind == 'zero':
                        assert int(data[2]) == began
                    else:
                        assert kind == 'full'
                    in_trial = False
                    waiting = kind == 'prefix'
                    if waiting:
                        requested = int(data[2])
                if batch[2]:
                    clock = shadow_clock(batch, jobs)
                    if kind == 'inner':
                        assert int(data[0]) == clock
                    elif kind == 'floor':
                        assert batch[3] and int(data[2]) == clock
                    else:
                        assert clock == batch[0]
                counts = Counter()
                classify(counts, batch, jobs, kind)
                phases[kind].update(counts)
                call.update(counts)
                call[kind] += 1
                batch = None
            elif tag == 'R':
                assert waiting and began <= int(data[0]) <= requested
                waiting = False
            elif tag == 'SIZE':
                assert data == ['2088', '184']
            else:
                assert tag in ('B', 'E', 'parked', 'fly'), tag
    assert call is None and len(calls) == len(work) == len(marks)
    return calls, phases, canonical.hexdigest()


def save(path, rows):
    with path.open('x') as f:
        w = csv.DictWriter(f, fieldnames=rows[0].keys(), lineterminator='\n')
        w.writeheader()
        w.writerows(rows)


def columns(c, names):
    return {key: c[key] for key in names}


def group(calls, metric):
    if metric == 'all':
        return list(range(len(calls)))
    if metric.isdigit():
        return [int(metric)]
    # A fixed ceiling of five percent, with earlier calls taking ties.
    return sorted(range(len(calls)), key=lambda i: (-calls[i][metric], i))[:math.ceil(len(calls)/20)]


def reduce(out):
    totals, by_phase, ticks, pins, lanes = [], [], [], [], []
    for case, length in CASES.items():
        for label in ('w1', 'w4', 'w4b', 'w4c'):
            workers = int(label[1])
            root = D / label / case
            calls, phases, ledger = parse(root)
            assert len(calls) == length
            assert bool(sum(c['joins'] for c in calls)) == (workers == 4)
            if workers == 1:
                reference = ledger
                selected = calls
            else:
                assert reference == ledger, (case, workers)
            meta = dict(case=case, capture=label)
            def digest(name):
                return sha256((root / name).read_bytes()).hexdigest()
            with gzip.open(root / 'log.gz') as log:
                pins.append(dict(**meta, chronology=ledger, work_csv=digest('work.csv'),
                    markers_csv=digest('markers.csv'), **{'0_ter': digest('0.ter')},
                    log=sha256(log.read()).hexdigest(), final_ter=digest(f'{length-1}.ter')))
            for kind in sorted(phases):
                c = phases[kind]
                by_phase.append(dict(**meta, phase=kind, batches=c['batches'], exact=c['eligible_segments'],
                    unpaired=c['unpaired_segments'], path=c['path_eligible_segments'],
                    path_unpaired=c['path_unpaired_segments'], speculative=c['speculative']))
            for i, c in enumerate(calls):
                ticks.append(dict(**meta, tick=i, **columns(c, ['trials', 'casts', 'floor', 'inner',
                    'prefix', 'zero', 'segments', 'early_segments', 'late_segments', 'path_segments',
                    'path_early_segments', 'path_late_segments', 'path_touches', 'path_early_touches',
                    'path_late_touches', 'saved_contexts', 'staged_passes', 'staged_joins'])))
            groups = ['all', 'trials', 'casts', 'segments', '0']
            groups += {'500': ['31', '32'], '250': ['40', '45'], 'fly': ['633', '760']}[case]
            for g in groups:
                ids = group(selected, g)
                c = Counter()
                for i in ids:
                    c.update(calls[i])
                assert c['simple_resumed'] + c['early_segments'] == c['saved_contexts']
                assert c['staged_resumed'] + c['late_segments'] == c['simple_resumed']
                context = columns(c, ['trials', 'casts', 'serial_segments', 'last_segments', 'joins', 'saved_contexts',
                    'simple_passes', 'simple_joins', 'simple_resumed', 'staged_passes', 'staged_joins', 'staged_resumed'])
                counts = columns(c, [p+s+m for p in ('', 'path_')
                    for s in ('', 'terminal_', 'early_', 'late_') for m in MEASURES])
                totals.append(dict(**meta, group=g, calls=len(ids), **context, **counts))
                keys = [s + m for s in ('', 'terminal_', 'early_', 'late_') for m in MEASURES]
                for key in keys:
                    assert c['path_' + key] == c['serial_' + key] + c['last_' + key]
                    assert c[key] == c['path_' + key] + c['other_' + key]
                for lane in ('serial', 'last', 'other'):
                    if c[lane + '_segments']:
                        lanes.append(dict(**meta, group=g, lane=lane,
                                          **{k: c[lane + '_' + k] for k in keys}))
    out.mkdir()
    for name, rows in [('totals', totals), ('phases', by_phase), ('calls', ticks),
                       ('pins', pins), ('lanes', lanes)]:
        save(out / (name+'.csv'), rows)


if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError('Assertions are required')
    reduce(Path(sys.argv[1]))
