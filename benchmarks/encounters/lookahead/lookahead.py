"""One writer, one optional private successor. Units of 1/120 ns as in slices/cadence.py."""
from bisect import bisect_left, bisect_right
from itertools import accumulate
from typing import NamedTuple

from prices import check

NS = 120
MS = NS * 1_000_000
P = 2_000_000_000
FEES = {"immediate": 0, "ideal": 0, "free": 0, "charged": MS//4, "high": MS}


def commands(case, count, profile):
    # No costs are consulted. The fly fixture still applies pitch at call 120.
    sent = [120*P] if case == "fly" else []
    for i in range(1, count):
        if profile == "sparse":
            if i % 7 == 0:
                sent.append(i*P - NS)
            if i % 11 == 0 and i < count - 1:
                sent.append(i*P + NS)
        elif profile == "active":
            sent.append(i*P - P//2)
        elif profile == "last":
            sent.append(i*P - NS)
        else:
            check(profile == "quiet", profile)
    return sorted(sent)


def choose(policy, last, slack, queued):
    # Only previous committed work, currently available slack and known FIFO state.
    if not last or queued or slack <= 0 or policy == "immediate":
        return False
    return policy == "ideal" or (slack >= MS and (len(last) > 1 or sum(last) >= 4*MS))


class Result(NamedTuple):
    end: int
    unblock: int
    rule: str
    waste: int = 0
    carried: int = 0
    overhead: int = 0
    seal: int = 0


def attempt(start, due, parts, policy, edge=None):
    """edge, if present, is the first input invalidating this attempt by due."""
    fee = FEES[policy]
    work = sum(parts)
    finish = start + fee + work
    if edge is None:
        # The ideal lower bound allows a tie. A real held result still needs promotion.
        promote = NS if finish <= due and policy != "ideal" else 0
        seal = due
        if finish > due and policy != "ideal":
            seal = next(b for b in accumulate(parts, initial=start + fee) if b >= due)
        return Result(max(finish, due) + promote, start, "held" if finish <= due else "carry",
                      carried=max(0, finish - due), overhead=fee + promote, seal=seal)
    check(start < edge <= due, "not an invalidating edge")
    if policy == "ideal":
        joined = edge
    else:
        # Joined checkpoint, full polls, then FIFO wake while holding a ready result.
        joined = next((b for b in accumulate(parts, initial=start + fee) if b >= edge), edge)
    wasted = min(joined, finish) - (start + fee)
    unblock = joined + fee
    return Result(max(due, unblock) + work, unblock, "discard", waste=wasted,
                  overhead=fee*2, seal=max(due, unblock))


class Run(NamedTuple):
    ends: list[int]
    targets: list[int]
    dispatch: list[int]
    public: list[int]
    stats: dict


def run(ticks, policy, sent, *, epoch=0, ready=0, last=None):
    check(sent == sorted(sent) and (not sent or sent[0] >= 0), "out of order")
    ends, targets, dispatch, public = [], [], [], []
    stats = dict(held=0, carry=0, discard=0, carried=0, waste=0, overhead=0, split=0)
    price = count = 0
    for i, parts in enumerate(ticks):
        due = epoch + i * P
        cut = max(ready, due)
        # Freeze the timestamped prefix even if an indivisible poll returns past due.
        end = bisect_right(sent, cut)
        queued = count < len(sent) and sent[count] <= ready
        if choose(policy, last, due - ready, queued):
            result = attempt(ready, due, parts, policy, sent[count] if count < end else None)
            stats[result.rule] += 1
            stats["waste"] += result.waste
            stats["overhead"] += result.overhead
            stats["carried"] += result.carried
            stats["split"] += bisect_right(sent, result.seal) - end
        else:
            result = Result(cut + sum(parts), ready, "ordinary")
        check(result.end >= due and result.end > ready, "early or reversed publication")
        for at in sent[count:end]:
            dispatch.append(max(at, result.unblock))
            targets.append(i)
            public.append(result.end)
        ready, count, last = result.end, end, parts
        price += sum(parts)
        ends.append(ready)
    check(count == len(sent) and dispatch == sorted(dispatch), "unfinished FIFO")
    # Simultaneous arrivals enqueue before dispatch at that instant.
    peak = max((j + 1 - bisect_left(dispatch, t) for j, t in enumerate(sent)), default=0)
    check(peak <= 128, "requires blocking sender")
    stats.update(useful=price, total=price + stats["waste"] + stats["overhead"], queue=peak)
    return Run(ends, targets, dispatch, public, stats)


class Reads(NamedTuple):
    gap: int
    repeats: int
    missed: int
    lag: int
    drain: int


def read(ends, phase=0, write_first=True):
    # At positive read times observe the freshest complete packet. The initial
    # generation is held at t=0. Use common slot indices to compare max gaps.
    find = bisect_right if write_first else bisect_left
    first = phase or P
    n = len(ends)
    k = seen = last = gap = repeats = peak = 0
    while seen != n:
        t = first + k*P
        k += 1
        latest = find(ends, t)
        peak = max(peak, min(n, (t + P - 1)//P) - latest)
        if latest != seen:
            gap = max(gap, k-last)
            last = k
        else:
            repeats += 1
        seen = latest
    return Reads(gap, repeats, n - (k-repeats), peak, t - n*P)


def phase_rows(ends):
    for p in [*(k*P//12 for k in range(12)), NS, P-NS]:
        for first in (True, False):
            yield read(ends, p, first)
