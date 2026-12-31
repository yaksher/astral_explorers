"""Deterministic deadline, FIFO, latest-view and feedback model. All times are ns."""
from bisect import bisect_left, bisect_right
from typing import NamedTuple

from controls import require

MS = 1_000_000
SECOND = 1000 * MS


def offset(n, hz=60):
    return (n * SECOND + hz // 2) // hz


HALF, PERIOD = offset(1, 120), offset(1)
CHEAP, LATE = 3 * MS, 20 * MS


def after_tick(epoch, tick, lag, published, stop, trial, cause="ordinary"):
    following = epoch + offset(tick + 1)
    if lag > 100 * MS:
        return published, 1, "lag"
    if not stop or published < following:
        return epoch, tick + 1, "keep"
    if trial and cause == "ordinary" and published - (epoch + offset(tick)) < 100 * MS:
        # Rebase just once. Preserve the stock deadline spacing after tick 1.
        return published - (PERIOD - HALF), 1, "half"
    return published, 1, "full"


def idle_command(clock, command, at):
    """No running tick. Only a transition back to running establishes a new epoch."""
    if clock in ("terminal", "retire"):
        return clock
    if command in ("terminal", "retire"):
        return command
    if command in ("pause", "suspend"):
        return None
    if command == "step":
        require(clock is None, "inspection requires pause")
    elif command == "resume" and clock is None:
        return at, 1
    return clock


class Tick(NamedTuple):
    step: int
    due: int
    start: int
    end: int
    rule: str


def schedule(calls, costs, trial, *, wake=None, causes=None):
    epoch, tick, ready = 0, 1, 0
    result = []
    for call, cost in zip(calls, costs, strict=True):
        due = epoch + offset(tick)
        start = max(ready, due + (wake or {}).get(call.step, 0))
        ready = start + cost
        cause = (causes or {}).get(call.step, "ordinary")
        epoch, tick, rule = after_tick(epoch, tick, start - due, ready, call.stop,
                                       trial, cause)
        result.append(Tick(call.step, due, start, ready, rule))
    return result


def patterns(calls):
    # Freeze costs by call index, never by arrival, marker age, or an observed process time.
    stops = [c.step for c in calls if c.stop]
    pair_steps = []
    for s in stops:
        if s + 1 in stops and s not in pair_steps:
            pair_steps.extend([s, s + 1])
        if len(pair_steps) == 6:
            break
    require(len(pair_steps) == 6, "three disjoint stop pairs required")
    for name, selected in [("flat", []), ("single", stops[:1]), ("cluster", pair_steps),
                           ("all", stops)]:
        yield name, [LATE if c.step in selected else CHEAP for c in calls]


class Packet(NamedTuple):
    time: int
    kind: int  # 0 tick, 1 command publication
    step: int
    ack: int   # Last FIFO sequence processed. Observer label only.


class Stream(NamedTuple):
    packets: list[Packet]
    sent: list[int]
    dispatch: list[int]
    targets: list[int]
    publications: list[int]
    queued: int
    max_batch: int


def fifo(ticks, arrivals=(), input_first=True):
    """Zero-cost probes. Blocked producers are outside the model, reject overflow."""
    starts = [t.start for t in ticks]
    sent = list(arrivals)
    require(sent == sorted(sent), "FIFO must be ordered")
    batches = {}
    queued = 0
    for arrival in sent:
        # At a simultaneous wake, either the command wins or the timeout wins.
        i = (bisect_left if input_first else bisect_right)(starts, arrival) - 1
        dispatch = max(arrival, ticks[i].end) if i >= 0 else arrival
        queued += dispatch != arrival
        batches[dispatch] = batches.get(dispatch, 0) + 1
    biggest = max(batches.values(), default=0)
    require(biggest <= 128, "would need to model blocking send")
    packets = []
    ack = 0
    times, targets, publications = [], [], []
    j = 0
    for dispatch, count in batches.items():
        # Tick publication precedes draining inputs queued during that tick.
        while j < len(ticks) and ticks[j].end <= dispatch:
            packets.append(Packet(ticks[j].end, 0, ticks[j].step, ack))
            j += 1
        ack += count
        times.extend([dispatch] * count)
        targets.extend([j + 1] * count)
        if j < len(ticks) and dispatch == ticks[j].start:
            publications.extend([ticks[j].end] * count)
        else:
            # Commands processed in an idle interval get a same-step publication.
            packets.append(Packet(dispatch, 1, j, ack))
            publications.extend([dispatch] * count)
    packets.extend(Packet(t.end, 0, t.step, ack) for t in ticks[j:])
    return Stream(packets, sent, times, targets, publications, queued, biggest)


def probes(ticks):
    # Identical absolute wall times in both arms, including exact stock deadlines.
    return sorted(t for i in range(1, len(ticks)) for t in (offset(i), offset(i) + 9 * MS))


class View(NamedTuple):
    steps: list[int]
    changed: list[int]
    overwrites: int
    repeats: int
    ack_times: list[int]
    horizons: tuple[int, ...]
    drain: int


def read(stream, hz, phase, order, horizons=()):
    """Order 0 before all equal writes, 1 after tick only, 2 after all equal writes."""
    packets = stream.packets
    ack_times = []
    changes, steps = [0], [0]
    j = overwritten = repeats = 0
    k = int(phase == 0)
    while j < len(packets):
        t = phase + offset(k, hz)
        k += 1
        prev = j
        while j < len(packets):
            p = packets[j]
            if p.time > t or (p.time == t and p.kind >= order):
                break
            j += 1
        if j == prev:
            repeats += 1
            continue
        overwritten += j - prev - 1
        latest = packets[j - 1]
        ack_times.extend([t] * (latest.ack - len(ack_times)))
        if latest.step == steps[-1]:
            repeats += 1
        else:
            steps.append(latest.step)
            changes.append(t)
    require(steps[-1] == packets[-1].step and len(ack_times) == len(stream.sent), "failed to drain")
    return View(steps, changes, overwritten, repeats, ack_times,
                tuple(steps[bisect_right(changes, h) - 1] for h in horizons), t)


class Feedback(NamedTuple):
    skipped: set[int]
    absent: set[str]
    deferred: set[int]
    unknown: set[int]


def feedback(calls, seen):
    """Exact skipped packets and first appearances. Bound root IDs with uncertain eviction."""
    skipped, deferred, unknown = set(), set(), set()
    absent = {c.feedback for c in calls} - {calls[i - 1].feedback for i in seen[1:]}
    for prev, step in zip(seen, seen[1:]):
        if step == prev + 1:
            continue
        current = calls[step - 1]
        for s in range(prev + 1, step):
            first = calls[s - 1]
            # All first records lie in their corresponding simulation interval.
            # At most 13 calls including the first span < 220 ms (shortest TTL).
            # IDs are monotone here. Before ID 97 there is no capacity eviction.
            # With no new IDs after first retention, there is also no new pressure.
            carry = step - s < 13 and (current.latest <= 96 or current.latest == first.latest)
            for event in first.new:
                skipped.add(event)
                if carry or event == current.latest:
                    deferred.add(event)
                else:
                    unknown.add(event)
    return Feedback(skipped, absent, deferred, unknown)
