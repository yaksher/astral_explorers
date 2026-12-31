"""Rebuild the tables and compare whole-step, matching and other requests."""
import argparse
from collections import Counter, defaultdict
from fractions import Fraction
from hashlib import sha256
from pathlib import Path

from analyze import ALL, CASES, HERE, WORKERS, check, read_data, reduce, rows, save, selections
from pack import TABLES, REVISION, digest

ARMS = ("stock", "trial")
HIT = "fragment.fit"


def observed_digest(records):
    # Rust emitted unquoted decimal and label fields. Reject any embedded delimiters.
    assert records
    hasher = sha256()
    for fields in [records[0].keys(), *(r.values() for r in records)]:
        assert all(not set(v).intersection(',\r\n"') for v in fields)
        hasher.update((",".join(fields)+"\n").encode())
    return hasher.hexdigest()


def validate(evidence, out):
    pins = {r["arm"]:r for r in rows(evidence/"pins.csv")}
    assert set(pins) - {"initial"} == {"stock", "trial", "tests"}
    for name, pin in pins.items():
        assert pin["revision"] == REVISION
        assert pin["patch"] == (digest(HERE/"reuse.patch") if name in ("trial","tests") else "")
    meta = list(rows(evidence/"manifest.csv"))
    manifest = {(r["arm"],r["workers"],r["case"]):r for r in meta}
    assert len(meta)==len(manifest)==len(ARMS)*len(WORKERS)*len(ALL)
    for arm in ARMS:
        data = read_data(evidence/arm)
        for name in TABLES:
            for (w,case), records in data[name].items():
                ref = manifest[arm,w,case]
                assert observed_digest(records)==ref[name], (arm,w,case,name)
                assert ref["final_ter"]==manifest["stock","1",case]["final_ter"]
                if name=="attempts":
                    assert ref[name]==manifest["stock","1",case][name]
                if name=="sites":
                    for r in records:
                        if r["site"]==HIT:
                            assert int(r["alloc"])==(int(r["copies"]) if arm=="stock" else 0)
                            assert int(r["bytes"])==(int(r["copied"]) if arm=="stock" else 0)
        reduce(data,out/arm)
        del data


def passes(groups, metric):
    return all(5*g["fit_"+metric]>=g[metric]>0 for g in groups)


def distribution(root):
    totals = defaultdict(Counter)
    for arm in ARMS:
        for r in rows(root/arm/"account.csv"):
            if r["group"]!="peak":
                continue
            total = totals[r["workers"],arm,r["dimension"],r["key"]]
            for k in ("requests","alloc","grow","bytes","growth_bytes","at_end","freed"):
                total[k]+=int(r[k])
    save(root/"distribution.csv",
         [dict(workers=w,arm=arm,dimension=axis,key=key,**total)
          for (w,arm,axis,key),total in sorted(totals.items())])


def alternatives(root):
    # For each other scope, compare its lower share across the two settings.
    totals = defaultdict(lambda:defaultdict(Counter))
    for r in rows(root/"stock"/"sites.csv"):
        if r["group"]=="peak" and r["key"]!=HIT:
            for case in (r["case"],"combined"):
                for k in ("requests","bytes"):
                    totals[case,k][r["key"]][r["workers"]] += int(r[k])
    return totals


def summaries(root):
    records = defaultdict(list)
    for r in rows(root/"calls.csv"):
        records[r["workers"],r["case"]].append(r)
    sites = defaultdict(dict)
    for r in rows(root/"sites.csv"):
        sites[r["workers"],r["case"],r["group"]][r["key"]] = r
    summary = {}
    for (w,case),calls in records.items():
        for group,ticks in selections(case,w,calls).items():
            selected = [r for r in calls if int(r["tick"]) in ticks]
            total = Counter({k:sum(int(r[k]) for r in selected) for k in
                              ("requests","bytes","accepted","discarded","forward","reset",
                               "edit_bytes","control_requests","control_bytes")})
            total.update(dict(calls=len(selected),targets=len(ticks),
                              live_max=max(int(r["live"]) for r in selected)))
            for site,s in sites[w,case,group].items():
                for k in ("alloc","grow","growth_bytes"):
                    total[k] += int(s[k])
                if site==HIT:
                    total["copies"] = int(s["copies"])
                    total["payload"] = int(s["copied"])
                    total["max_fit"] = int(s["largest"])
                if site.startswith("fragment.") or site=="clone.Debris.crush":
                    prefix = {HIT:"fit","clone.Debris.crush":"cold"}.get(site,"miss")
                    for k in ("requests","bytes"):
                        total[prefix+"_"+k] += int(s[k])
                        total["field_"+k] += int(s[k])
            assert total["requests"] == total["alloc"]+total["grow"]
            summary[w,case,group]=total
    for w in WORKERS:
        peaks=[summary[w,c,"peak"] for c in CASES]
        combined=sum(peaks,Counter())
        for k in ("max_fit","live_max"):
            combined[k]=max(c[k] for c in peaks)
        summary[w,"combined","peak"]=combined
    return records,summary


def compare(root):
    distribution(root)
    runners=alternatives(root)
    a,stock=summaries(root/"stock")
    b,trial=summaries(root/"trial")
    assert stock.keys()==trial.keys()
    coverage=[]
    for (w,case),calls in a.items():
        ref=b[w,case]
        check(calls,ref)
        check(calls,a["1",case])
        if w=="1":
            assert all(r["requests"]==r["control_requests"] and r["bytes"]==r["control_bytes"]
                       for r in calls)
        for k in ("accepted","discarded","forward","reset","edit_bytes"):
            assert [r[k] for r in calls]==[r[k] for r in ref]
        coverage.append(dict(workers=w,case=case,calls=len(calls),
            different_control_requests=sum(r["requests"]!=r["control_requests"] for r in calls),
            different_control_bytes=sum(r["bytes"]!=r["control_bytes"] for r in calls),
            higher_trial_requests=sum(int(y["requests"])>int(x["requests"]) for x,y in zip(calls,ref)),
            higher_trial_bytes=sum(int(y["bytes"])>int(x["bytes"]) for x,y in zip(calls,ref)),
            different_retained=sum(x["live"]!=y["live"] for x,y in zip(calls,ref)),
            max_events=max(int(r["events"]) for r in calls+ref)))
    save(root/"coverage.csv",coverage)
    screen=[]
    for case in (*CASES,"combined"):
        selected=[stock[w,case,"peak"] for w in WORKERS]
        for k in ("requests","bytes"):
            limit,other=max((min(Fraction(buckets[w],s[k]) for w,s in zip(WORKERS,selected)),name)
                            for name,buckets in runners[case,k].items())
            assert 5*limit<1
            screen.append(dict(case=case,measure=k,one=selected[0]["fit_"+k],one_total=selected[0][k],
                               four=selected[1]["fit_"+k],four_total=selected[1][k],
                               qualified=passes(selected,k),next_scope=other,
                               next_one=runners[case,k][other]["1"],next_four=runners[case,k][other]["4"]))
    assert any(r["qualified"] for r in screen if r["case"] in CASES)
    save(root/"screen.csv",screen)
    rows_out=[]
    for (w,case,group),x in stock.items():
        y=trial[w,case,group]
        row=dict(workers=w,case=case,group=group)
        for k in ("targets","calls","accepted","discarded","forward","reset","edit_bytes"):
            assert x[k]==y[k]
            row[k]=x[k]
        for name,metrics in (("stock",x),("trial",y)):
            for k in ("requests","bytes","alloc","grow","growth_bytes","fit_requests","fit_bytes",
                      "cold_requests","cold_bytes","miss_requests","miss_bytes","field_requests",
                      "field_bytes","copies","payload","max_fit","live_max"):
                row[name+"_"+k]=metrics[k]
        for k in ("requests","bytes"):
            assert y["fit_"+k]==0
            other=(x[k]-x["fit_"+k])-(y[k]-y["fit_"+k])
            row["other_delta_"+k]=other
            if w=="1":
                assert other==0 and x["copies"]==y["copies"] and x["payload"]==y["payload"]
            if group in ("peak","all"):
                assert x[k]>y[k] and 2*y["field_"+k]<=x["field_"+k]
        if group=="all" and case in CASES:
            assert x["live_max"]==y["live_max"]
        rows_out.append(row)
    save(root/"comparison.csv",rows_out)


if __name__=="__main__":
    if not __debug__:
        raise SystemExit("Assertions must be enabled.")
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out",type=Path)
    parser.add_argument("--evidence",type=Path,default=HERE/"evidence")
    args=parser.parse_args()
    args.out.mkdir()
    validate(args.evidence,args.out)
    compare(args.out)
    print("All per-call checks passed. See comparison.csv, screen.csv and coverage.csv.")
