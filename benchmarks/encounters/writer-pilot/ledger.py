"""Audit the frozen reducer outputs without invoking the writer or changing the sample."""
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "writer-drift"))
from reduce import LIMIT, offset, quantile, save
from series import plan
from verify import read, require

PARTS = ("startup", "tick", "clone", "swap", "cadence", "reset_wait", "other", "reader")


def account(run, writes):
    """Split drift at final delivery. The swap may race the reader by a few ns."""
    first, last = writes[0], writes[-1]
    anchor = int(first["epoch"])
    shift = int(last["shift"])
    published = int(last["published"])
    residual = published - anchor - offset(int(last["steps"])) - shift
    delivery = int(run["final"]) - published
    loss = int(run["sim_loss"])
    require(int(last["read"]) == int(run["final"]), "last generation unseen")
    require(int(run["drift"]) == anchor + shift + residual + delivery + loss,
            "drift does not reconcile")
    return dict(resume=anchor, shift=shift, residual=residual, delivery=delivery, loss=loss)


def audit(folder, run):
    writes = read(folder / "writes.csv")
    ticks = [w for w in writes if w["kind"] == "tick"]
    service = sum(int(w["finish"]) - int(w["start"]) for w in ticks)
    require(service >= int(run["service"]), "outer service shorter than inner")
    gaps = read(folder / "gaps.csv")
    tails = [g for g in gaps if int(g["gap"]) > LIMIT]
    require(len(tails) == int(run["tail"]), "tail mismatch")
    require(sum(int(g["gap"]) for g in gaps) == int(run["final"]), "elapsed time")
    for g in gaps:
        require(sum(int(g[k]) for k in PARTS) == int(g["gap"]), "time partition")
    resets = [w for w in ticks if w["reset"] != "none"]
    stages = dict(
        writer_tick=service,
        publish=sum(int(w["exchange"]) - int(w["publish"]) for w in writes),
        exchange=sum(int(w["published"]) - int(w["exchange"]) for w in writes),
        start_lag_max=max(int(w["start_lag"]) for w in ticks),
        resets=len(resets),
        reset_shift=sum(int(w["new_shift"]) for w in resets),
        overwrites=sum(int(w["overwritten"]) for w in writes),
    )
    require(sum(not w["read"] for w in writes) == stages["overwrites"], "generation loss")
    require(abs(stages["reset_shift"] - int(run["shift"])) <= len(writes), "reset displacement")
    return dict(**account(run, writes), **stages,
                **{"tail_" + key: sum(int(g[key]) for g in tails) for key in PARTS})


def check_events(folder, raw, control):
    original = read(control / "events.csv")
    retained = read(folder / "events.csv")
    observed = read(raw / "events.csv")
    require([{k: e[k] for k in original[0]} for e in retained] == original,
            "unexpected reference feedback")
    actual = {e["id"]: (e["slot"], e["time"]) for e in observed}
    require(len(actual) == len(observed) and actual ==
            {e["id"]: (e["slot"], e["time"]) for e in retained if e["slot"]},
            "feedback ID, observation slot or exact event time differs")
    # Did a cue appear at its first possible advanced read?
    views = [r for r in read(folder / "reads.csv") if r["kind"] == "advance"]
    i = late = 0
    for event in retained:
        while int(views[i]["steps"]) < int(event["steps"]):
            i += 1
        if event["slot"]:
            require(int(event["slot"]) >= int(views[i]["slot"]), "premature event")
            late += event["slot"] != views[i]["slot"]
    ages = [int(e["age_sim"]) for e in retained if e["slot"]]
    return dict(seen=len(ages), delayed=late, age_sim_p95=quantile(ages, 95),
                age_sim_max=quantile(ages, 100))


def export(report, raw, controls, out):
    totals, events, tails = [], [], []
    for index, (expected, run) in enumerate(zip(plan(), read(report / "runs.csv"), strict=True)):
        key = f"{index:02}"
        require(index == int(run["index"]) and run["case"] == expected["case"]
                and run["arm"] == expected["arm"] and int(run["quarter"]) == expected["phase"]
                and int(run["block"]) == expected["block"], "wrong order")
        case = run["case"]
        control = controls / (case + "-4")
        fields = dict(index=index, case=case, arm=run["arm"])
        values = check_events(report / key, raw / key, control)
        require(values["seen"] + int(run["unseen"]) == int(run["events"]), "feedback loss")
        events.append(dict(**fields, **values))
        if run["arm"] != "natural":
            totals.append(dict(**fields, **audit(report / key, run)))
            for g in read(report / key / "gaps.csv"):
                if int(g["gap"]) > LIMIT:
                    tails.append(dict(**fields, **g))
    out.mkdir()
    save(out / "delivery.csv", totals)
    save(out / "feedback.csv", events)
    save(out / "tails.csv", tails)


if __name__ == "__main__":
    export(*map(Path, sys.argv[1:]))
