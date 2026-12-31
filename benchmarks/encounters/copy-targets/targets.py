"""Reduce only saved, matched counts. No game process, timer or external packages."""
import csv
from collections import Counter, defaultdict
from hashlib import sha256
import lzma
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
STATE = "tick call start request end trials refinements casts batches candidates starts edits state".split()
METRICS = ("trials", "casts", "visits", "avoid")
QUERY = ("visits", "dense_visits", "avoid")
EDIT = "edit_requested edit_alloc edit_grow cut_bytes id_bytes bounds_bytes".split()
VARIABLE = "grow_moved step_requested step_alloc step_grow".split()
ARMS = ("stock", "pages")
FIELDS = [arm + "_" + key for arm in ARMS for key in EDIT + VARIABLE]
SCENARIOS = [s + "-" + c for s in ("natural", "common") for c in ("500", "250", "fly")]
WORKERS = ("1", "4")


def save(path, records):
    with path.open("x", newline="") as f:
        out = csv.DictWriter(f, fieldnames=list(records[0]), lineterminator="\n")
        out.writeheader()
        out.writerows(records)


def state_hash(rows):
    return sha256("".join(",".join(r[k] for k in STATE) + "\n" for r in rows).encode()).hexdigest()


def collapse(rows):
    """Within an individual scenario only. Keep cuts and queries on retries."""
    data = {}
    previous = None
    for r in rows:
        tick = int(r["tick"])
        if previous:
            assert r["start"] == previous["end"]
            if tick == int(previous["tick"]):
                assert r["request"] == previous["request"]
                assert float(previous["end"]) < float(previous["request"])
        if tick not in data:
            assert tick == len(data)
            data[tick] = Counter()
        else:
            assert tick == len(data) - 1
        group = data[tick]
        assert int(r["call"]) == group["calls"]
        assert float(r["start"]) < float(r["end"]) <= float(r["request"])
        group["calls"] += 1
        for k in ("trials", "casts", *QUERY, *FIELDS):
            value = int(r[k])
            assert value >= 0
            group[k] += value
        previous = r
    for group in data.values():
        for arm in ARMS:
            prefix = arm + "_"
            group[prefix + "requests"] = group[prefix + "edit_alloc"] + group[prefix + "edit_grow"]
            group[prefix + "index_bytes"] = group[prefix + "id_bytes"] + group[prefix + "bounds_bytes"]
        group["saved"] = group["stock_edit_requested"] - group["pages_edit_requested"]
        group["request_delta"] = group["stock_requests"] - group["pages_requests"]
    return data


def windows(case):
    result = {"all": (0, 1800), "first181": (0, 181), "opening": (0, 60),
              "middle": (60, 600), "late": (600, 1800)}
    if case.endswith("-fly"):
        result.update(clean=(0, 600), first1200=(0, 1200))
    return result


def ranked(data, ids, key):
    order = sorted(ids, key=lambda i: (-data[i][key], i))
    n = (len(ids) + 99) // 100
    cutoff = data[order[n - 1]][key]
    ties = {i for i in ids if data[i][key] == cutoff}
    return order[:n], ties, cutoff


def sensitivity(data, chosen, ties):
    fixed = sum(data[i]["saved"] for i in set(chosen) - ties)
    slots = len(ties.intersection(chosen))
    assert slots > 0
    pool = sorted(data[i]["saved"] for i in ties)
    return fixed + sum(pool[:slots]), fixed + sum(pool[-slots:])


def totals(data, ids):
    result = Counter(dict.fromkeys(next(iter(data.values())), 0))
    for i in ids:
        result.update(data[i])
    return dict(targets=len(ids), fewer=sum(data[i]["saved"] > 0 for i in ids),
                more=sum(data[i]["saved"] < 0 for i in ids), **result)


def fraction(a, b):
    return f"{a}/{b}" if b else ""


def analyze(data, case, workers, phase, limits, tables):
    lo, hi = limits
    ids = set(range(lo, hi))
    meta = dict(workers=workers, scenario=case, phase=phase)
    baseline = totals(data, ids)
    case_saved = sum(r["saved"] for r in data.values())
    tables["phases"].append(dict(**meta, **baseline, case_saved=case_saved))
    top = {}
    inclusive = set()
    for metric in METRICS:
        chosen, ties, cutoff = ranked(data, ids, metric)
        top[metric] = set(chosen)
        plus = set(chosen) | ties
        # Zero-value ties don't identify busy work.
        inclusive.update(i for i in plus if data[i][metric] > 0)
        a, b = totals(data, chosen), totals(data, plus)
        low, high = sensitivity(data, chosen, ties)
        tables["ranks"].append(dict(**meta, metric=metric, n=len(ids), k=len(chosen),
            ticks=" ".join(map(str, chosen)), cutoff=cutoff, tied=len(ties),
            tied_chosen=len(ties & set(chosen)), inclusive=len(plus), saved=a["saved"],
            tie_min=low, tie_max=high,
            of_group=fraction(a["saved"], a["stock_edit_requested"]),
            of_group_step=fraction(a["saved"], a["stock_step_requested"]),
            of_phase=fraction(a["saved"], baseline["saved"]),
            of_case=fraction(a["saved"], case_saved),
            rest=baseline["saved"] - a["saved"], inclusive_saved=b["saved"],
            inclusive_of_phase=fraction(b["saved"], baseline["saved"]),
            inclusive_rest=baseline["saved"] - b["saved"]))
        for name, members in (("top", chosen), ("rest", ids - set(chosen)), ("tied", ties),
                              ("inclusive", plus), ("below", ids - plus)):
            tables["groups"].append(dict(**meta, metric=metric, group=name, **totals(data, members)))
    for name, members in (
        ("outside", ids - inclusive),
        ("outside_dense", {i for i in ids - inclusive if data[i]["dense_visits"]}),
        ("no_cast", {i for i in ids if not data[i]["casts"]}),
        ("no_dense", {i for i in ids if not data[i]["dense_visits"]}),
        ("million", {i for i in ids if data[i]["avoid"] >= 1_000_000}),
        ("top5_avoid", sorted((i for i in ids if data[i]["avoid"]),
                              key=lambda i: (-data[i]["avoid"], i))[:5]),
    ):
        tables["groups"].append(dict(**meta, metric="other", group=name, **totals(data, members)))
    for key in ("visits", "avoid"):
        q = top[key]
        for k in ("trials", "casts"):
            common = top[k] & q
            tables["overlap"].append(dict(**meta, busy=k, query=key, k=len(q),
                common=len(common), ticks=" ".join(map(str, sorted(common))),
                positive=sum(data[i][k] > 0 and data[i][key] > 0 for i in common),
                common_saved=sum(data[i]["saved"] for i in common),
                query_saved=sum(data[i]["saved"] for i in q),
                busy_saved=sum(data[i]["saved"] for i in top[k]),
                busy_query_count=sum(data[i][key] for i in top[k]), all_query_count=baseline[key]))


def report(source, out):
    with lzma.open(source / "calls.csv.xz", "rt", newline="") as f:
        streams = defaultdict(list)
        for r in csv.DictReader(f, strict=True):
            streams[r["workers"], r["scenario"]].append(r)
    with (source / "streams.csv").open() as f:
        refs = {(r["workers"], r["scenario"]): r for r in csv.DictReader(f)}
    assert set(refs) == set(streams) == {(w, c) for w in WORKERS for c in SCENARIOS}
    tables = defaultdict(list)
    for (workers, case), rows in sorted(streams.items()):
        assert len(rows) == int(refs[workers, case]["calls"])
        assert state_hash(rows) == refs[workers, case]["state_work_time_sha256"]
        peer = streams["1", case]
        if workers == "4":
            for r, s in zip(rows, peer, strict=True):
                assert all(r[k] == s[k] for k in STATE + ["ter"] +
                           [arm + "_" + key for arm in ARMS for key in EDIT])
        data = collapse(rows)
        assert len(data) == 1800
        for i, group in data.items():
            tables["targets"].append(dict(workers=workers, scenario=case, tick=i, **group))
        for phase, limits in windows(case).items():
            analyze(data, case, workers, phase, limits, tables)
    out.mkdir()
    for name, records in tables.items():
        save(out / (name + ".csv"), records)


if __name__ == "__main__":
    if not __debug__:
        sys.exit("Run without -O so input checks remain enabled")
    report(HERE, Path(sys.argv[1]))
