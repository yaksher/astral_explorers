"""Symbolic fixtures only. No simulation, observer streams, or clock data."""
from dataclasses import dataclass, replace
from struct import pack
from schema import require


@dataclass(frozen=True)
class Fragment:
    slot: int
    time: float
    onset: float
    targets: tuple = (0.0,)
    marks: tuple = (('Crater', 0.0), ('Trough', 1.0))


def same(a, b):
    require(type(a) is type(b), 'type')
    if isinstance(a, float):
        require(pack('>d', a) == pack('>d', b), 'bits')
    elif isinstance(a, Fragment):
        require(tuple(vars(a)) == tuple(vars(b)), 'fields')
        same(tuple(vars(a).values()), tuple(vars(b).values()))
    elif isinstance(a, tuple):
        require(len(a) == len(b), 'length')
        for x, y in zip(a, b):
            same(x, y)
    elif isinstance(a, (int, str, bool, type(None))):
        require(a == b, 'value')
    else:
        raise ValueError('unknown value')


def owners(roots, keys):
    # Different allocations in each replay. Equal contents do not identify
    # an owner. Compare the partition of strong and weak edges in visit order.
    labels = {}
    edges = []
    for obj in (*roots, *keys):
        edges.append((labels.setdefault(id(obj), len(labels)), tuple(obj)))
    require(len(labels) == len({id(a) for a in roots}), 'external live owner')
    return tuple(edges)


START, END = 10., 11.
WORLD, PRIVATE = 2, 1  # companions, excluding the pilot
INITIAL = tuple(Fragment(i, START, START) for i in range(6))
RETRY = 10.9999995
PAIRS = ((0, 1), (2, 4), (7, 8))
# One job finishes, allowing a fifth claim. Lower report 3 arrives before
# eventual winner 4. A real later report from 2 survives in the ordinary run.
EVENTS = (('claim', 5), ('claim', 4), ('claim', 3), ('claim', 2),
          ('end', 5), ('claim', 1), ('end', 3), ('report', 3),
          ('mark', 2, 2, 3), ('end', 4), ('report', 4),
          ('mark', 1, 3, 4), ('end', 1), ('end', 2), ('report', 2), ('join',))
FULL = tuple(e for i in reversed(range(6)) for e in [('claim', i), ('end', i)]) + (('join',),)


def check_isolation(left, right):
    # Each sequence contains source and trial in one replay, including duplicates.
    require(not set(map(id, left)).intersection(map(id, right)), 'shared latch')
    same(owners(left, ()), owners(right, ()))


def inputs(mode):
    ordinary = tuple(replace(d, time=END, targets=(0.25,)) for d in INITIAL)
    paired = {4, 7}
    if mode != 'full':
        jobs = list(ordinary)
        jobs[4] = replace(jobs[4], time=RETRY, onset=RETRY if mode != 'old' else START)
        jobs[3] = replace(jobs[3], time=10.1)
        jobs[2] = replace(jobs[2], time=10.2)
        ordinary = tuple(jobs)
    if mode == 'unpaired':
        paired.remove(7)
    return ordinary, paired


def serial(ordinary, paired):
    # Independent of the event order, reports, restore indices and observations.
    roster = list(INITIAL)
    for i in reversed(range(len(roster))):
        d = ordinary[i]
        roster[i] = d
        if d.time < END:
            result = (('Err', d.time-START) if WORLD+1+i in paired and d.onset > START
                      else ('Ok', d.time))
            return tuple(roster), i, result
    return tuple(roster), None, ('Ok', None)


def checked(events, ordinary, paired, *, omit=None, promote=False):
    expected, winner, decision = serial(ordinary, paired)
    actual, shadow = list(INITIAL), list(INITIAL)
    running, done, reports, invalid = set(), set(), set(), set()
    next_slot = len(INITIAL)-1
    joined = False
    # These are symbolic ordinary prefix snapshots. 2 re-enters at the same time.
    boundary = {(2, 2): replace(INITIAL[2], targets=(0.5,)),
                (1, 3): replace(INITIAL[1], time=10.8, targets=(0.7,))}
    for op, *args in events:
        require(not joined, 'late event')
        if op == 'claim':
            i, = args
            require(not reports and i == next_slot and i >= 0 and len(running)<4, 'claim')
            next_slot -= 1
            running.add(i)
        elif op == 'mark':
            i, iteration, higher = args
            require(i in running and i not in invalid and iteration >= 2 and reports
                    and max(reports) == higher and higher > i, 'marker')
            require((i, iteration) in boundary, 'wrong prefix')
            shadow[i] = boundary[i, iteration]
            invalid.add(i)
        elif op == 'end':
            i, = args
            require(i in running, 'end')
            running.remove(i)
            done.add(i)
            actual[i] = ordinary[i]
            if i not in invalid:
                shadow[i] = ordinary[i]
        elif op == 'report':
            i, = args
            require(i in done and i not in reports and ordinary[i].time < END, 'report')
            reports.add(i)
        elif op == 'join':
            require(not args and not running and {i for i in done if ordinary[i].time < END}
                    == reports, 'outstanding')
            joined = True
        else:
            raise ValueError(op)
    require(joined and (reports or next_slot == -1), 'join or incomplete full roster')
    same(max(reports, default=None), winner)
    scratch_reports = reports - invalid
    if promote:
        scratch_reports |= invalid
    require(not scratch_reports.intersection(invalid), 'partial used')
    same(max(scratch_reports, default=None), winner)
    for i in done:
        if winner is not None and i < winner and i != omit:
            actual[i] = shadow[i] = INITIAL[i]
            invalid.discard(i)
    require(not invalid, 'partial left')
    same(tuple(actual), expected)
    same(tuple(shadow), expected)
    return expected, winner, decision


def refine(roster, duration, pairs=PAIRS, next_onsets=(RETRY-1e-7, START)):
    t = START + duration
    trace = []
    if not START < t < END or END-t > 1e-6:
        return (), duration
    for row, pair in enumerate(pairs):
        for side, body in enumerate(pair):
            trace.append(('visit', row, side, body))
            if body <= WORLD:
                continue
            slot = body - WORLD - 1
            sample = roster[slot]
            trace.append(('read', slot, PRIVATE+1+slot, INITIAL[slot], sample, sample.onset))
            if sample.onset != t:
                continue
            for n in range(12):
                trace.append(('clone', n, INITIAL[slot], t))
                d = replace(INITIAL[slot], time=t, onset=next_onsets[n])
                again = START < d.onset < t and t - d.onset <= 1e-6
                trace.append(('step', n, d, d.onset, again))
                if not again:
                    break
                t = d.onset
            return tuple(trace), t-START
    return tuple(trace), t-START
