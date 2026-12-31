"""Reduce joined control, allocation, disposition and capacity observations."""
import csv
from collections import Counter, defaultdict
from hashlib import sha256
import lzma
from pathlib import Path
import sys

if not __debug__:
    sys.exit("Use ordinary Python with assertions enabled.")

HERE = Path(__file__).resolve().parent
REF = HERE.parent / "copy-targets"
CASES = ("natural-500", "common-500", "natural-250", "common-250")
FLY = ("natural-fly", "common-fly")
ALL = CASES + FLY
WORKERS = ("1", "4")
KEYS = "tick call start request end trials refinements casts batches candidates starts edits state ter".split()
AMOUNTS = "alloc grow bytes growth_bytes moved at_end freed copies prior copied".split()
EXPECTED = [{0,31,32,39}, {31,32,33}, {0,1,64}, {0,1,65,80}]
SPECIAL = {"500": (0,31,32,39), "250": (0,1,64,65,80)}


def rows(path):
    with (lzma.open(path, "rt") if path.suffix == ".xz" else path.open()) as f:
        yield from csv.DictReader(f, strict=True)


def save(path, data):
    with path.open("x", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=data[0], lineterminator="\n")
        writer.writeheader()
        writer.writerows(data)


def selections(case, workers, records):
    if case in FLY:
        assert set(int(r["tick"]) for r in records) == set(range(1200))
        return {"all":set(range(1200)), "no_edits":set(range(600))}
    log = [r for r in rows(REF/"ranks.csv") if r["workers"] == workers and
           r["scenario"] == case and r["phase"] == "first181"]
    result = {"all": set(range(181))}
    for key in ("trials", "casts"):
        ref, = [r for r in log if r["metric"] == key]
        scores = Counter()
        for r in records:
            scores[int(r["tick"])] += int(r[key])
        assert sorted(scores) == list(range(181))
        top = sorted(scores, key=lambda i: (-scores[i], i))[:2]
        assert list(map(int, ref["ticks"].split())) == top and scores[top[-1]] > 0
        result[key] = set(top)
        result[key+"+ties"] = {i for i in scores if scores[i] >= scores[top[-1]]}
    result["peak"] = result["trials"] | result["casts"]
    result["inclusive"] = result["trials+ties"] | result["casts+ties"]
    assert result["peak"] == EXPECTED[CASES.index(case)] == result["inclusive"]
    result["rest"] = result["all"] - result["peak"]
    result.update({str(i):{i} for i in SPECIAL[case.split("-")[1]]})
    return result


def add(target, r):
    for k in AMOUNTS:
        target[k] += int(r[k])
    target["max_block"] = max(target["max_block"],int(r["max_block"]))
    target["largest"] = max(target["largest"],int(r["largest"]))
    target["requests"] = target["alloc"] + target["grow"]
    return target


def ref_data():
    assert sha256((REF/"calls.csv.xz").read_bytes()).hexdigest() == "382f2703bdb541e1afe4268ec468f9a1b81cfafd3223e0069071e24b2f5ec6c7"
    data = defaultdict(list)
    for r in rows(REF/"calls.csv.xz"):
        if r["scenario"] in ALL and int(r["tick"]) < (1200 if r["scenario"] in FLY else 181):
            data[r["workers"], r["scenario"]].append(r)
    return data


def check(records, reference):
    for a,b in zip(records,reference,strict=True):
        for k in KEYS:
            assert a[k] == b[k], (k,a,b)


def field(r):
    return r["site"] if r["line"] == "0" else r["site"] + "#" + r["line"]


def groups(data, workers, case, records, reference, result, combined):
    check(records,reference)
    selected = selections(case, workers,records)
    step, edits = defaultdict(Counter), defaultdict(Counter)
    capacities = defaultdict(Counter)
    metrics = defaultdict(Counter)
    identities = {(r["tick"],r["call"]) for r in records}
    assert len(records) == len(identities)
    by_tick = {i:[name for name,ticks in selected.items() if i in ticks] for i in selected["all"]}
    for group in selected:
        add(metrics[group,"total","all"],Counter())
    attempts = defaultdict(Counter)
    for r in data["attempts"]:
        key = r["tick"],r["call"]
        role = r["kind"],r["status"]
        assert key in identities and role not in attempts[key] and int(r["n"]) > 0
        assert role[0] in {"1","2","4"} and role[1] in {"accepted","discarded"}
        attempts[key][role] = int(r["n"])
    seen = set()
    for r in data["sites"]:
        key = r["tick"],r["call"]
        assert key in identities and int(r["bytes"]) == int(r["at_end"]) + int(r["freed"])
        assert int(r["growth_bytes"]) <= int(r["bytes"])
        point = key, r["outer"],r["phase"],field(r),r["lane"],r["status"]
        assert point not in seen and int(r["moved"]) <= int(r["growth_bytes"])
        seen.add(point)
        assert r["lane"] in {"driver","untagged","interval","claim"}
        assert r["status"] in {"accepted","discarded","outside"}
        if workers == "1":
            assert r["lane"] != "claim"
        if r["site"].startswith("fragment."):
            assert int(r["copies"]) > 0
            assert int(r["grow"]) == 0
            assert int(r["copied"]) >= int(r["largest"])
            if r["site"] == "fragment.fit":
                assert r["copied"] == r["prior"]
            else:
                assert r["copied"] == r["bytes"]
        add(step[key],r)
        if r["phase"] == "terrain":
            add(edits[key],r)
        for group in by_tick[int(r["tick"])]:
            add(metrics[group,"site",field(r)],r)
            for k in ("outer","phase","status","lane"):
                add(metrics[group,k,r[k]],r)
            add(metrics[group,"total","all"],r)
            if group == "peak":
                add(combined[workers,field(r)],r)
    retained = defaultdict(int)
    endpoints = Counter()
    retained_keys = set()
    for r in data["retained"]:
        assert (r["tick"],r["call"]) in identities
        before,after,peak = (int(r[k]) for k in ("before","after","peak"))
        site = field(r)
        point = r["tick"],r["call"],site
        assert point not in retained_keys
        retained_keys.add(point)
        assert retained[site] == before and peak >= max(before,after)
        retained[site] = after
        endpoints[r["tick"],r["call"]] += after
        for group in by_tick[int(r["tick"])]:
            c = capacities[group,site]
            c["peak"] = max(c["peak"], peak)
            c["retained"] = max(c["retained"], after)
    for r, ref in zip(records,reference,strict=True):
        key = r["tick"],r["call"]
        a = attempts[key]
        accepted, discarded = a["1","accepted"], a["1","discarded"]
        replay = a["2","accepted"]
        assert accepted + discarded == int(r["trials"])
        assert a["4","accepted"] == accepted + replay
        assert a["4","discarded"] >= discarded
        assert (step[key]["requests"],step[key]["bytes"]) == (int(r["requests"]),int(r["bytes"]))
        assert (edits[key]["bytes"],edits[key]["alloc"],edits[key]["grow"]) == tuple(
            int(ref["stock_edit_"+k]) for k in ("requested","alloc","grow"))
        result["calls"].append(dict(workers=workers,case=case,**r,
            accepted=accepted,discarded=discarded,forward=replay,reset=a["4","discarded"]-discarded,
            live=endpoints[key],
            control_requests=int(ref["stock_step_alloc"])+int(ref["stock_step_grow"]),
            control_bytes=ref["stock_step_requested"],edit_bytes=edits[key]["bytes"]))
    for group in selected:
        for kind in ("site","outer","phase","status","lane"):
            rows = [c for (g,k,_),c in metrics.items() if g==group and k==kind]
            assert all(sum(c[s] for c in rows)==metrics[group,"total","all"][s] for s in AMOUNTS)
    for (group,dimension,key),c in sorted(metrics.items()):
        total = metrics[group,"total","all"]
        row = dict(workers=workers,case=case,group=group,dimension=dimension,key=key,
                   **c,all_requests=total["requests"],all_bytes=total["bytes"])
        if dimension == "site":
            capacity = capacities[group,key]
            row.update(peak=capacity["peak"],retained=capacity["retained"])
            result["sites"].append(row)
        else:
            result["account"].append(row)


def reduce(data, out):
    references = ref_data()
    result, combined = defaultdict(list), defaultdict(Counter)
    for workers in WORKERS:
        for case in ALL:
            by_case = {k:v[workers,case] for k,v in data.items()}
            groups(by_case,workers,case,by_case["calls"],references[workers,case],result,combined)
    for workers in WORKERS:
        selected = {site:c for (w,site),c in combined.items() if w == workers}
        for site,c in sorted(selected.items()):
            result["combined"].append(dict(workers=workers,site=site,**c,
                all_requests=sum(v["requests"] for v in selected.values()),
                all_bytes=sum(v["bytes"] for v in selected.values())))
    out.mkdir()
    for name, records in result.items():
        save(out/(name+".csv"),records)


def read_data(root, fly=None):
    data = {}
    for name in ("calls","sites","retained","attempts"):
        by_case = defaultdict(list)
        if (root/(name+".csv.xz")).is_file():
            for r in rows(root/(name+".csv.xz")):
                by_case[r.pop("workers"),r.pop("case")].append(r)
        else:
            for w in WORKERS:
                for case in ALL:
                    base = fly if case in FLY else root
                    by_case[w,case] = list(rows(base/w/case/(name+".csv")))
        assert set(by_case)=={(w,case) for w in WORKERS for case in ALL}
        data[name] = by_case
    return data


if __name__ == "__main__":
    reduce(read_data(Path(sys.argv[1]),Path(sys.argv[3]) if len(sys.argv)>3 else None),Path(sys.argv[2]))
