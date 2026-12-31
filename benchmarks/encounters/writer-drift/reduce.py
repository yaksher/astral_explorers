"""Match mailbox swaps to reads and reconstruct stock deadline accounting in ns."""
from collections import Counter
import csv
import math
from verify import read, require

SECOND = 1_000_000_000
LIMIT = 33_330_000


def offset(n):
    return (SECOND * n + 30) // 60


def number(row):
    return {k: (float(v) if k in ("sim_s", "time", "event_s") else int(v)) for k, v in row.items()}


def table(path):
    return [number(row) for row in read(path)]


def save(path, rows):
    if rows:
        with path.open("x") as f:
            w = csv.DictWriter(f, fieldnames=list(rows[0]), lineterminator="\n")
            w.writeheader()
            w.writerows(rows)


def reason(start, due, published, next_due, stop):
    lag = start - due > 100_000_000
    late = stop and published >= next_due
    return "both" if lag and late else "lag" if lag else "stop" if late else "none"


def match(writes, reads):
    # A producer taking a READY pointer overwrote exactly the preceding
    # publication. A producer taking an untagged pointer did not. Flush by
    # stopping only after the final frame is acquired.
    require(not writes[0]["overwritten"], "mailbox was initially ready")
    survivors = [w for w, nxt in zip(writes, writes[1:]) if not nxt["overwritten"]]
    survivors.append(writes[-1])
    hits = [r for r in reads if r["hit"]]
    require(len(survivors) == len(hits), "unmatched publication count")
    for w, r in zip(survivors, hits):
        require(w["exchange"] <= r["consumed"] and all(w[k] == r[k] for k in ("steps", "sim_s", "hits")),
                "delivered state or swap order differs")
        w["read"] = r["consumed"]
        r["gen"] = w["gen"]
    current = 0
    for r in reads:
        current = r.setdefault("gen", current)
        if current < len(writes):
            require(writes[current]["published"] >= r["begin"], "missed ready value")


def deadlines(writes, inputs, reference):
    """Audit every epoch update. Return disjoint wall intervals for gap attribution."""
    spans = []
    def add(a, b, key):
        require(a <= b, f"backwards {key}")
        if a < b:
            spans.append((a, b, key))
    w = writes[0]
    require(w["steps"] == 0 and w["tick"] == 1 and w["commands"] >= 1, "missing resume")
    epoch = anchor = cursor = w["epoch"]
    tick = 1
    steps = commands = 0
    wait = "cadence"
    for i, w in enumerate(writes):
        require(w["gen"] == i+1 and w["old_tick"] == tick, "clock index")
        require(commands <= w["commands"] <= len(inputs), "FIFO counter")
        for edge in inputs[commands:w["commands"]]:
            require(edge["sent"] <= edge["dispatch"] <= (w["start"] or w["publish"]),
                    "input chronology")
            require(not i or edge["dispatch"] >= cursor, "dispatch before previous publish")
            edge["gen"] = w["gen"]
        commands = w["commands"]
        due = epoch + offset(tick)
        require(w["due"] == (due if i else 0), "computed deadline mismatch")
        begin = w["start"] or w["publish"]
        boundary = min(begin, max(cursor, due))
        add(cursor, boundary, wait)
        add(boundary, begin, "other")
        w["reset"] = "none"
        w["start_lag"] = w["start"] - due if w["start"] else ""
        w["kind"] = "resume" if not i else "command"
        if w["start"]:
            w["kind"] = "tick"
            steps += 1
            require(w["start"] >= due and w["stop"] == reference[steps]["stop"], "stop mismatch")
            add(w["start"], w["finish"], "tick")
            add(w["finish"], w["publish"], "other")
            w["reset"] = reason(begin, due, w["published"], epoch + offset(tick+1), w["stop"])
            tick += 1
            wait = "cadence"
            if w["reset"] != "none":
                epoch, tick = w["published"], 1
                wait = "reset_wait"
        else:
            require(not w["finish"] and not w["stop"], "unexpected tick on unchanged step")
            if i and w["commands"] == writes[i-1]["commands"]:
                w["kind"] = "no_command"
        require((w["tick"], w["epoch"], w["steps"]) == (tick, epoch, steps), "after_tick mismatch")
        require(all(w[k] == reference[steps][k] for k in ("sim_s", "hits")), "writer state")
        add(w["publish"], w["exchange"], "clone")
        add(w["exchange"], w["published"], "swap")
        cursor = w["published"]
        w["shift"] = epoch + offset(tick) - anchor - offset(steps + 1)
        w["new_shift"] = w["shift"] - writes[i-1]["shift"] if i else 0
        w["wall_debt"] = cursor - anchor - offset(steps)
        w["sim_loss"] = offset(steps) - round((w["sim_s"] - reference[0]["sim_s"]) * SECOND)
        w["drift"] = w["wall_debt"] + w["sim_loss"]
    require(steps == len(reference)-1 and commands == len(inputs), "incomplete ledger")
    return spans


def breakdown(spans, a, b, release):
    # Clip to the exchange of the acquired generation. Work begun by
    # the producer on a newer frame cannot delay availability of this one.
    parts = {k: 0 for k in ["tick", "clone", "swap", "cadence", "reset_wait", "other", "reader"]}
    end = min(release, b)
    for start, stop, key in spans:
        parts[key] += max(0, min(stop, end) - max(start, a))
    parts["reader"] = b - end
    require(sum(parts.values()) == b - a, "gap attribution mismatch")
    return parts


def quantile(values, p):
    return sorted(values)[math.ceil(len(values) * p / 100) - 1] if values else ""


def reduce(path, control, out, case, arm, phase):
    reference = table(control / "check.csv")
    markers = read(control / "markers.csv")
    require((path / "digest").read_text().strip() == markers[-1]["state"], "authoritative final digest")
    reference.insert(0, dict(steps=0, sim_s=float(markers[0]["start_s"]), hits=0, event_id=0))
    writes = table(path / "writes.csv")
    reads = table(path / "reads.csv")
    inputs = table(path / "inputs.csv")
    require(bool(writes) == (arm != "natural"), "wrong observer arm")
    require([r["slot"] for r in inputs] == [-1] + ([i for i in
            (0, 4, 20, 31, 40, 60, 100, 140, 630, 633, 760, 900, 1122) if i < len(markers)]
            if arm == "input" else []), "command schedule")
    require(all(r["returned"] >= r["sent"] for r in inputs), "FIFO send")
    anchor = 0
    if writes:
        match(writes, reads)
        spans = deadlines(writes, inputs, reference)
        anchor = writes[0]["epoch"]
        for edge in inputs:
            original = writes[edge["gen"]-1]
            delivered = next(w for w in writes[edge["gen"]-1:] if "read" in w)
            edge["queue"] = edge["dispatch"] - edge["sent"]
            edge["ack_gen"] = delivered["gen"]
            edge["ack_age"] = delivered["read"] - edge["sent"]
            edge["available"] = original["published"] - edge["sent"]
        for w in writes:
            w.setdefault("read", "")
    gaps = []
    previous = dict(slot=-1, steps=0, finish=0, consumed=0, service=0)
    last = 0
    for r in reads:
        steps = r["steps"]
        require(previous["steps"] <= steps < len(reference) and r["slot"] > previous["slot"],
                "non-monotonic reader")
        require(r["due"] == (phase * SECOND + 120)//240 + offset(r["slot"]), "read deadline")
        require(previous["finish"] <= r["begin"] <= r["consumed"] <= r["finish"]
                and r["service"] >= previous["service"], "read chronology")
        require(all(r[k] == reference[steps][k] for k in ("sim_s", "hits"))
                and r["last_id"] == reference[steps]["event_id"], "published state")
        r["skipped_slots"] = r["slot"] - previous["slot"] - 1
        r["kind"] = "repeat"
        if r["hit"]:
            r["kind"] = "same_step"
        if steps == previous["steps"]:
            require(r["service"] == previous["service"], "service changed without a tick")
        if steps > previous["steps"]:
            require(r["hit"], "step changed without a swap")
            r["kind"] = "advance"
            gap = dict(slot=r["slot"], steps=steps, span=steps-previous["steps"],
                       gap=r["consumed"]-last, start=last, end=r["consumed"])
            if writes:
                gap["gen"] = r["gen"]
                gap.update(breakdown(spans, max(last, anchor), r["consumed"], writes[r["gen"]-1]["published"]))
                gap["startup"] = max(0, anchor - last)
            gaps.append(gap)
            last = r["consumed"]
        r["drift_from_send"] = r["consumed"] - round((r["sim_s"] - reference[0]["sim_s"]) * SECOND)
        previous = r
    require(previous["steps"] == len(markers), "wrong ending step")
    events = {r["id"]: r for r in table(control / "events.csv")}
    by_slot = {r["slot"]: r for r in reads}
    tick_writes = {w["steps"]: w for w in writes if w["start"]}
    for e in table(path / "events.csv"):
        event = events[e["id"]]
        r = by_slot[e["slot"]]
        require(event["time"] == e["time"] and event["steps"] <= r["steps"] and "slot" not in event,
                "unexpected feedback")
        event["slot"] = r["slot"]
        event["age_sim"] = round((r["sim_s"]-event["time"]) * SECOND)
        if writes:
            event["age_wall"] = r["consumed"] - tick_writes[event["steps"]]["finish"]
    for event in events.values():
        for key in ("slot", "age_sim", "age_wall"):
            event.setdefault(key, "")
    out.mkdir()
    save(out / "events.csv", list(events.values()))
    save(out / "inputs.csv", inputs)
    save(out / "reads.csv", reads)
    save(out / "writes.csv", writes)
    save(out / "gaps.csv", gaps)
    counts = Counter(w["reset"] for w in writes)
    kinds = Counter(r["kind"] for r in reads)
    series = [g["gap"] for g in gaps]
    summary = dict(case=case, arm=arm, quarter=phase, reads=len(reads), repeats=kinds["repeat"],
                   same_step=kinds["same_step"], advances=len(gaps), skipped_steps=len(markers)-len(gaps),
                   skipped_slots=sum(r["skipped_slots"] for r in reads), tail=sum(n > LIMIT for n in series),
                   service=previous["service"], final=previous["consumed"], drift=previous["drift_from_send"],
                   sim_loss=offset(len(markers)) - round((previous["sim_s"]-reference[0]["sim_s"])*SECOND),
                   events=len(events), unseen=sum(e["slot"] == "" for e in events.values()))
    detail = dict(overwrites=sum(w["overwritten"] for w in writes),
                  command_only=sum(w["kind"] == "command" for w in writes),
                  no_command=sum(w["kind"] == "no_command" for w in writes), resets_stop=counts["stop"],
                  resets_lag=counts["lag"], resets_both=counts["both"], shift=writes[-1]["shift"] if writes else 0)
    summary.update({k: v if writes else "" for k, v in detail.items()})
    for key, samples in [("gap", series), ("reader_delay", [r["begin"]-r["due"] for r in reads]),
                         ("event_age", [e["age_wall"] for e in events.values() if e["age_wall"] != ""]),
                         ("queue", [e["queue"] for e in inputs[1:] if "queue" in e]),
                         ("ack", [e["ack_age"] for e in inputs[1:] if "ack_age" in e]),
                         ("tick", [w["finish"]-w["start"] for w in tick_writes.values()])]:
        for p in (50, 95, 99, 100):
            summary[f"{key}_p{p}"] = quantile(samples, p)
    return summary
