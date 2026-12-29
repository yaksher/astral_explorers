"""Join thread-local observations after the process exits. Never dispatch work."""
from collections import Counter, defaultdict
import csv
from hashlib import sha256
from itertools import chain
from pathlib import Path
import sys

from export import need
from reader import (CASES, DECISIONS, LABELS, REASONS, RETURNS, ancestry, annotation, attempts,
                    batch, check_annotation, f, group, inputs, published, read)

FOCUS={'500':(32,33),'250':(45,101,102),'fly':(760,)}
KEYS='SEJHQI'
COUNTS=('batches slots jobs required stop restored solo unclaimed frame_free_singletons frames '
        'linked paired interrupted frame_steps short_jobs failure_jobs ground_jobs onset_jobs '
        'restored_complete joined first_vs_stop restore_running_after_signal '
        'stop_still_running last_restored join_tail_ns after_signal_ns after_stop_ns '
        'exposed_restored_ns restored_worker_ns').split()


def store(path,rows):
    with path.open('x') as stream:
        writer=csv.DictWriter(stream,list(rows[0]),lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


def window(jobs,first,join,winner,reports):
    """Wall intervals use the last observed step end. Per-job intersections overlap."""
    if join is None or not jobs:
        return {}
    last=max(j.end for j in jobs.values())
    times=dict(join_tail_ns=join-last)
    if first is not None:
        boundary=max(first.when,max(j.end for i,j in jobs.items() if i>=winner))
        times.update(after_signal_ns=join-first.when,after_stop_ns=join-reports[winner],
                     exposed_restored_ns=max(0,last-boundary))
    return times


def overlaps(j,signal):
    return max(0,j.end-max(j.begin,signal))


def counters(count):
    return {name:count[name] for name in COUNTS}


def process(root,case,label,ref,out):
    path=root/f'{label}-{case}.raw'
    events=group(read(path),lambda r:type(r).__name__)
    cuts=ancestry(events)
    public=published(events,ref,cuts)
    trials,result,decisions,by_trial=attempts(events,ref)
    blocks=group(chain.from_iterable(events[k] for k in KEYS),lambda r:r.batch)
    need(set(blocks)=={b.batch for b in events['B']},'orphan batch record')
    # Capture the deterministic serial traversal, excluding clocks, worker IDs
    # and claims past a stop. Include all inputs, cuts and public rosters.
    logical=sha256()
    for k in 'TRDCMWPIX':
        for row in sorted(events[k]):
            logical.update(repr(row).encode())
    summary=defaultdict(Counter)
    workers=defaultdict(Counter)
    roles=defaultdict(Counter)
    details=[]
    states=[]
    selected=None
    for b in sorted(events['B'],key=lambda r:r.batch):
        rows=blocks[b.batch]
        slots,jobs,order,winner,first,join,e=batch(b,rows,cuts)
        reports={r.slot:r.when for r in rows if type(r).__name__=='H'}
        t=b.trial
        decision=DECISIONS[decisions[t].decision]
        logical.update(repr((b[:-1],e[:-1])).encode())
        intervals=window(jobs,first,join,winner,reports)
        last=max((j.end for j in jobs.values()),default=None)
        last_slots=[i for i,j in jobs.items() if j.end==last]
        last_slot=last_slots[0] if len(last_slots)==1 else None
        different=first is not None and first.slot!=winner
        if different and selected is None and len(jobs)<b.n and last_slot!=winner:
            selected=b
        total=Counter(batches=1,slots=b.n,jobs=len(jobs),joined=int(join is not None),
                      first_vs_stop=int(different),**intervals)
        ranks={i:n for n,i in enumerate(order)}
        for i,s in sorted(slots.items()):
            j=jobs.get(i)
            a=annotation(b,e,s,jobs,winner,public)
            role=a['role']
            total[role]+=1
            logical.update(repr(s).encode())
            if j and role!='restored':
                logical.update(repr((j[:6],j[10:])).encode())
            singleton=int(s.parts==1 and not s.flags&1)
            info=dict(slot=i,tag=s.tag,born=f(s.born),parts=s.parts,flags=s.flags,paired=s.paired,
                      linked=s.linked,frame_free_singleton=singleton,source_onset=f(s.onset),**a)
            detail=dict.fromkeys(('rank phase worker claim_ns begin_ns end_ns requested reached limit '
                                  'onset end_flags segments material shortened ground reason replans '
                                  'signal_ns after_first_ns after_winner_ns').split(),'')
            if j:
                stopped=f(j.reached)<f(j.requested)
                after=overlaps(j,first.when) if first else None
                detail.update(rank=ranks[i],phase=j.phase,worker=j.worker,claim_ns=j.claim or '',
                              begin_ns=j.begin,end_ns=j.end,requested=f(j.requested),reached=f(j.reached),
                              limit=f(j.limit) if j.limit else '',onset=f(j.onset),end_flags=j.flags,
                              segments=j.segments,material=j.material,shortened=j.shortened,
                              ground=j.ground,reason=REASONS[j.reason],replans=j.replans,
                              signal_ns=reports.get(i,''),after_first_ns=after,
                              after_winner_ns=overlaps(j,reports[winner]) if first else None)
                delta=Counter(frame_free_singletons=singleton,frames=s.flags&1,paired=s.paired,
                              linked=s.linked,interrupted=int(stopped),frame_steps=j.material,
                              short_jobs=int(j.shortened>0),failure_jobs=int(j.reason==6),
                              ground_jobs=int(j.ground>0),onset_jobs=int(f(j.onset)>f(s.start)),
                              restored_complete=int(role=='restored' and not stopped),
                              last_restored=int(role=='restored' and i==last_slot),
                              restore_running_after_signal=int(role=='restored' and bool(after)),
                              stop_still_running=int(role=='stop' and bool(after)),
                              restored_worker_ns=after if role=='restored' and first else 0)
                total.update(delta)
                wc=workers[RETURNS[e.kind],j.worker]
                wc.update(delta)
                wc.update([role,'jobs'])
            if label=='trace1':
                for scope in (['all',str(b.tick)] if b.tick in FOCUS[case] else ['all']):
                    tally=roles[scope,RETURNS[e.kind],role]
                    tally.update(slots=1,singleton=singleton,frame=s.flags&1,linked=s.linked,
                                 paired=s.paired,rupturable=int(bool(s.flags&8)),active_heat=int(bool(s.flags&32)))
                    if j:
                        tally.update(done=int(not stopped),shortened=int(j.shortened>0),failed=int(j.reason==6),
                                     onset=int(f(j.onset)>f(s.start)),ground=int(j.ground>0),
                                     singleton_done=int(bool(singleton and not stopped)),
                                     after_signal=int(bool(after)))
                details.append(dict(tick=b.tick,trial=t,batch=b.batch,start=f(b.start),target=f(b.target),
                                    decision=decision,terrain_revision=b.revision,**info,**detail))
        need(total['unclaimed']==b.n-len(jobs),'wrong claimed count')
        for key in [('all','any'),('all',RETURNS[e.kind])]:
            summary[key].update(total)
        if b.tick in FOCUS[case]:
            for k in ('any',RETURNS[e.kind]):
                summary[str(b.tick),k].update(total)
        if label=='trace1':
            states.append(dict(tick=b.tick,trial=t,batch=b.batch,requested=f(trials[t].requested),
                               start=f(b.start),target=f(b.target),first=b.first,private_first=b.private_first,
                               result=RETURNS[e.kind],returned=f(e.value) if e.kind else '',
                               trial_end=f(result[t].end),decision=decision,decision_value=f(decisions[t].value),
                               begin_ns=b.begin,joined_ns=join,finish_ns=e.finish,
                               first_signal=first.slot if first else None,stop_slot=winner,last_finisher=last_slot,
                               **counters(total)))
    if label=='trace1':
        store(out/f'jobs-{case}.csv',details)
        store(out/f'batches-{case}.csv',states)
        # Verify the on-disk job projection, not just its in-memory source.
        batch_map={b.batch:b for b in events['B']}
        with (out/f'jobs-{case}.csv').open() as stream:
            seen=set()
            prior=None
            for fields in csv.DictReader(stream):
                number,i=int(fields['batch']),int(fields['slot'])
                if prior!=number:
                    b=batch_map[number]
                    slots,jobs,_,winner,_,_,e=batch(b,blocks[number],cuts)
                    prior=number
                need((number,i) not in seen and int(fields['tag'])==slots[i].tag,'ambiguous slot')
                seen.add((number,i))
                check_annotation(b,e,slots[i],jobs,winner,public,fields)
        need(len(seen)==len(events['S']),'incomplete slot export')
        if case=='500' and selected:
            store(out/'example.csv',[r for r in details if r['batch']==selected.batch])
            print('first contested example',selected,flush=True)
    highlights=[]
    for tick in ['all',*map(str,FOCUS[case])]:
        for result_name in ['any',*RETURNS]:
            count=summary[tick,result_name]
            highlights.append(dict(case=case,capture=label,tick=tick,probe=result_name,**counters(count)))
    worker_rows=[dict(case=case,capture=label,probe=name,worker=w,
                      **{k:c[k] for k in COUNTS[2:7]+COUNTS[8:19]+['restored_worker_ns']})
                 for (name,w),c in sorted(workers.items())]
    lifecycle=[]
    if label=='trace1':
        masks=group(events['M'],lambda r:r.tag)
        for tag,c in sorted(cuts.items()):
            seen=[(t,p[tag]) for t,p in public.items() if tag in p]
            lifecycle.append(dict(case=case,construction=tag,tick=c.tick,time=f(c.time),born=f(c.born),
                                  ship=c.ship or '',row=c.row if c.ship else '',parent=c.parent or '',
                                  retained=c.retained,n=c.n,tick_end_body=public[c.tick].get(tag,'unknown'),
                                  first_tick=seen[0][0] if seen else '',last_tick=seen[-1][0] if seen else '',
                                  source_map=' '.join(f'{r.source}/{r.logical}/{r.column}/{r.shared}'
                                                      for r in sorted(masks[tag],key=lambda r:r.slot))))
    checks=[]
    for tick in ['all',*map(str,FOCUS[case])]:
        def include(row):
            return tick=='all' or row.tick==int(tick)
        ts=[t for t in trials.values() if include(t)]
        dc=Counter(DECISIONS[decisions[t.trial].decision] for t in ts)
        checks.append(dict(case=case,capture=label,tick=tick,trials=len(ts),
                           no_probe=sum(not by_trial[t.trial] for t in ts),
                           additional_batches=sum(max(0,len(by_trial[t.trial])-1) for t in ts),
                           refine_calls=sum(map(include,events['X'])),cuts=sum(map(include,events['C'])),
                           **{key:dc[key] for key in DECISIONS[1:]}))
    profile=[dict(case=case,tick=tick,probe=kind,role=role,**{k:c.get(k,'') for k in
             'slots singleton frame linked paired rupturable active_heat done shortened failed onset ground singleton_done after_signal'.split()})
             for (tick,kind,role),c in sorted(roles.items())]
    return logical.hexdigest(),highlights,worker_rows,lifecycle,checks,profile


def reduce(root,revision,out):
    inputs(root,revision)
    with (root/'controls.csv').open() as stream:
        refs=group(csv.DictReader(stream),lambda r:r['case'])
    need(set(refs)==set(CASES),'wrong controls')
    out.mkdir()
    counts=[]
    workers=[]
    lifecycle=[]
    checks=[]
    hashes=[]
    applicability=[]
    for case in CASES:
        need([int(r['tick']) for r in refs[case]]==list(range(int(CASES[case][-1]))),'missing tick')
        serial=None
        for label in LABELS:
            sha,highlights,by_worker,cuts,rows,profile=process(root,case,label,refs[case],out)
            print(case,label,sha,flush=True)
            need(serial in (None,sha),f'{case} changed serial-priority work')
            serial=sha
            hashes.append(dict(case=case,capture=label,logical_sha256=sha))
            counts.extend(highlights)
            workers.extend(by_worker)
            lifecycle.extend(cuts)
            checks.extend(rows)
            applicability.extend(profile)
    for name,rows in [('coverage',counts),('workers',workers),('cuts',lifecycle),
                      ('trials',checks),('logical',hashes),('roles',applicability)]:
        store(out/f'{name}.csv',rows)


if __name__=='__main__':
    reduce(Path(sys.argv[1]),sys.argv[2],Path(sys.argv[3]))
