"""Validate the actual solver's chronology. It is never used to choose a job."""
from collections import Counter, defaultdict, namedtuple
from pathlib import Path
import json
import struct

from export import HERE, digest, need, source_id
from capture import CASES

LABELS = ("trace1","trace2","work")

SCHEMA = {
    'T':'start requested enabled', 'R':'end rejected shorter', 'D':'decision value',
    'B':'start target first private_first n pool revision begin', 'E':'kind value finish',
    'S':'slot tag born start parts flags paired linked onset',
    'J':'slot tag phase worker claim begin end initial requested reached onset flags segments material shortened ground reason replans limit',
    'H':'slot when first', 'Q':'joined', 'I':'slot', 'X':'body tag requested reached onset',
    'W':'after time companions n', 'P':'after slot tag time born',
    'C':'tag ship parent row retained time born n', 'M':'tag slot source logical column shared'
}
ROWS = {k:namedtuple(k,'tick trial batch '+s) for k,s in SCHEMA.items()}
DECISIONS = ('unknown','resize_retry','transition','limited','probe_or_rebound_retry',
             'sweep_retry','accept_endpoint','replay_shorter','present_contact')
RETURNS = ('all','earlier','reject')
REASONS = ('ordinary','ablated','pressure','meteor','limit_or_onset','earthwork',
           'material_failure','release','settled','breakup')
FLAGS = ('frame','natural','parked','rupturable','thrust','thermal','forming','gear',
         'solid','failed','earthwork')


def f(bits):
    return struct.unpack('d',struct.pack('Q',bits))[0]


def read(path):
    with path.open() as stream:
        for line in stream:
            k,*numbers=line.rstrip().split(',')
            need(k in ROWS and len(numbers)==len(ROWS[k]._fields),f'bad row {k}')
            yield ROWS[k](*map(int,numbers))


def group(rows, key):
    data=defaultdict(list)
    for r in rows:
        data[key(r)].append(r)
    return data


def index(rows, key):
    table={}
    for r in rows:
        k=key(r)
        need(k not in table,f'duplicate index {k}')
        table[k]=r
    return table


def inputs(path,revision):
    info=json.loads((path/'inputs.json').read_text())
    need(info['revision']==revision and info['source']==source_id(revision),'source revision mismatch')
    need(info['private']['src/observer.rs']==digest(HERE/'observer.rs'),'observer mismatch')
    need(info['binary']['probe']!=info['binary']['control'] and info['threads']==4,'role or worker mismatch')
    need(info['controls']==digest(path/'controls.csv'),'wrong control trace')
    need(set(info['runs'])=={f'{label}-{case}.raw' for label in LABELS for case in CASES},
         'incomplete capture set')
    for key,value in info['runs'].items():
        need(Path(key).name==key and digest(path/key)==value,f'wrong capture {key}')
    return info


def ancestry(rows):
    cuts=index(rows['C'],lambda r:r.tag)
    mounts=group(rows['M'],lambda r:r.tag)
    need(set(cuts)==set(mounts),'missing source mask')
    need(set(cuts)==set(range(1,len(cuts)+1)),'missing construction')
    for tag,c in sorted(cuts.items()):
        need(c.parent<tag and not (c.ship and c.parent) and (c.parent or not c.retained),'ambiguous parent')
        parts=sorted(mounts[tag],key=lambda r:r.slot)
        need([m.slot for m in parts]==list(range(c.n)),'missing physical slot')
        need([m.source for m in parts]==sorted(set(m.source for m in parts)),'wrong mask order')
        if c.parent:
            need(c.parent in cuts,'unknown parent construction')
            source={m.slot:(m.logical,m.column) for m in mounts[c.parent]}
            need(all(source.get(m.source)==(m.logical,m.column) for m in parts),'parent slot changed')
        need(c.n>0 and all(m.shared in (0,1) and m[:3]==c[:3] for m in parts),'wrong cut metadata')
        expected=cuts[c.parent].born if c.retained else c.time
        need(c.born==expected,'wrong age after split')
    return cuts


def published(rows,controls,cuts):
    """Only the two W boundary rosters define externally observed identities."""
    worlds=index(rows['W'],lambda r:(r.tick,r.after))
    rosters=group(rows['P'],lambda r:(r.tick,r.after))
    need(len(worlds)==2*len(controls) and set(rosters)<=set(worlds),'orphan published row')
    published={}
    previous=None
    for t,reference in enumerate(controls):
        for after in (0,1):
            w=worlds[t,after]
            slots=sorted(rosters[t,after],key=lambda r:r.slot)
            need([p.slot for p in slots]==list(range(w.n)),'published slot gap')
            need(all(p.time==w.time and p.tag in cuts and cuts[p.tag].born==p.born and
                     f(cuts[p.tag].time)<=f(w.time) for p in slots),'published age or clock')
            order=tuple(p.tag for p in slots)
            need(len(set(order))==len(order),'duplicate published construction')
            if after:
                need(int(reference['debris'])==w.n and abs(f(w.time)-float(reference['time_s']))<=5.01e-10,
                     'published control mismatch')
                previous=(w.time,order)
                published[t]={p.tag:w.companions+1+p.slot for p in slots}
            elif previous is not None:
                need(previous==(w.time,order),'published lifecycle discontinuity')
    return published


def serial(b,slots,jobs,e):
    # The one-ship probe is two passes. A shorter first pass skips the second.
    need(not any(j.claim for j in jobs.values()),'serial work has a parallel claim')
    order=sorted(jobs.values(),key=lambda j:j.begin)
    direct=[i for i,s in slots.items() if s.paired and not s.flags&11 and s.flags&256]
    prior=sorted(set(slots)-set(direct))
    earliest=limit=f(b.target)
    for i in prior:
        j=jobs[i]
        need(j.phase==1 and not j.limit and f(j.requested)==earliest,'changed first pass horizon')
        earliest=min(earliest,f(j.reached))
        if slots[i].paired and f(b.start)<f(j.onset)<limit:
            limit=f(j.onset)
    if earliest<f(b.target):
        need(e.kind==1 and f(e.value)==earliest,'wrong early serial replay')
    else:
        for i in sorted(direct,reverse=True):
            prior.append(i)
            j=jobs[i]
            need(j.phase==2 and j.requested==b.target and f(j.limit)==limit,'changed second pass limit')
            limit=min(limit,f(j.reached))
            if f(j.onset)>f(b.start):
                limit=min(limit,f(j.onset))
        if limit<f(b.target):
            need(e.kind==2 and f(e.value)==limit-f(b.start),'wrong solo reject')
        else:
            need(e.kind==0,'spurious solo stop')
    need([j.slot for j in order]==prior,'wrong solo order')
    return prior


def batch(b,record,cuts):
    """Return source records, real jobs, authoritative stop, first report and join."""
    tick,trial,number=b[:3]
    need(all(r[:3]==b[:3] for r in record),'foreign batch')
    rows=group(record,lambda r:type(r).__name__)
    (e,)=rows['E']
    slots=index(rows['S'],lambda r:r.slot)
    jobs=index(rows['J'],lambda r:r.slot)
    need(b.first>=b.private_first>=1 and f(b.start)<f(b.target) and e.finish>=b.begin,'bad batch bounds')
    need(set(slots)==set(range(b.n)) and set(jobs)<=set(slots),'wrong job roster')
    need(len({s.tag for s in slots.values()})==len(slots),'duplicate source')
    for i,s in slots.items():
        need(s.tag in cuts and s.born==cuts[s.tag].born and s.parts==cuts[s.tag].n
             and f(cuts[s.tag].time)<=f(s.start),'missing construction')
        need(s.start==b.start and s.parts>=1,'wrong source epoch')
        if i not in jobs:
            continue
        j=jobs[i]
        need(j.tag==s.tag and j.initial==s.start,'job source changed')
        need(b.begin<=j.begin<=j.end<=e.finish and f(s.start)<=f(j.reached)<=f(j.requested)<=f(b.target),
             'bad job interval')
        need(j.shortened<=j.material<=j.segments and j.ground<=j.segments and j.reason<len(REASONS),'bad event counts')
    winner=first=join=None
    if b.first==1:
        order=serial(b,slots,jobs,e)
        need(not rows['I'] and not rows['H'] and not rows['Q'],'solo used fleet jobs')
    else:
        order=list(reversed(range(b.n-len(jobs),b.n)))
        need(set(order)==set(jobs),'claim hole')
        stops=[i for i in order if f(jobs[i].reached)<f(b.target)]
        winner=stops[0] if stops else None
        need([r.slot for r in rows['I']]==stops[:1],'wrong serial-priority stop')
        for i,j in jobs.items():
            need(j.phase==0 and j.requested==b.target and j.limit==(b.target if slots[i].paired else 0),
                 'incorrect recipient or target')
        if winner is None:
            need(len(jobs)==b.n and e.kind==0,'partial success')
        else:
            j=jobs[winner]
            if slots[winner].paired and f(j.onset)>f(b.start):
                need(e.kind==2 and f(e.value)==f(j.reached)-f(b.start),'floor rejection suppressed')
            else:
                need(e.kind==1 and e.value==j.reached,'early replay suppressed')
        if b.pool:
            (q,)=rows['Q']
            join=q.joined
            reports=index(rows['H'],lambda r:r.slot)
            need(set(reports)==set(stops),'missing early report')
            signals=[h for h in reports.values() if h.first]
            need(len(signals)==int(bool(stops)),'wrong first signal')
            first=signals[0] if signals else None
            need(b.begin<=join<=e.finish,'bad join')
            last=b.begin
            for i in order:
                j=jobs[i]
                need(last<=j.claim<=j.begin<=j.end<=join and 1<=j.worker<=4,'claim or join order')
                last=j.claim
                if first:
                    need(j.claim<=first.when,'late claim')
                if i in reports:
                    need(j.end<=reports[i].when<=join and first.when<=reports[i].when,'bad stop report')
        else:
            need(not rows['Q'] and not rows['H'] and all(not j.claim for j in jobs.values()),'wrong pool')
            need([j.slot for j in sorted(jobs.values(),key=lambda j:j.begin)]==order,'wrong serial order')
    for same in group(jobs.values(),lambda j:j.worker).values():
        sequence=sorted(same,key=lambda j:j.begin)
        need(all(a.end<=z.begin for a,z in zip(sequence,sequence[1:])),'worker overlap')
    need(e.kind in range(3) and (e.kind!=0 or not e.value),'unknown return')
    return slots,jobs,order,winner,first,join,e


def attempts(rows,controls):
    trials=index(rows['T'],lambda r:r.trial)
    out=index(rows['R'],lambda r:r.trial)
    decisions=index(rows['D'],lambda r:r.trial)
    need(set(trials)==set(out)==set(decisions)==set(range(1,len(trials)+1)),'missing trial')
    by_tick=Counter(t.tick for t in trials.values())
    need(all(by_tick[i]==int(row['trials']) for i,row in enumerate(controls)),'trial count differs')
    groups=group(rows['B'],lambda r:r.trial)
    ends=index(rows['E'],lambda r:r.batch)
    need(set(groups)<=set(trials) and set(ends)==set(range(1,len(rows['B'])+1))
         and sorted(b.batch for b in rows['B'])==list(range(1,len(ends)+1)),'unknown attempt')
    for t,r in trials.items():
        a,d=out[t],decisions[t]
        need(r.tick==a.tick==d.tick and 0<d.decision<len(DECISIONS),'wrong disposition')
        bs=sorted(groups[t],key=lambda b:b.batch)
        need(all(r.enabled and b.tick==r.tick and b.start==r.start for b in bs),'bad attempt batch')
        for i,b in enumerate(bs):
            e=ends[b.batch]
            need(e[:3]==b[:3] and f(b.target)<=f(r.requested),'bad trial target')
            if i+1<len(bs):
                need(e.kind==1 and f(bs[i+1].target)<=f(e.value),'retry chronology')
            if e.kind==2:
                need(a.rejected and a.shorter==e.value and i+1==len(bs),'Err cannot accept motion')
        if a.rejected:
            need(bs and ends[bs[-1].batch].kind==2 and d.decision in (1,3,4),
                 'rejection labelled as accepted')
        if bs and ends[bs[-1].batch].kind==1:
            need(f(a.end)<=f(ends[bs[-1].batch].value),'private retry became accepted motion')
        if d.decision==6:
            need(not a.rejected and f(a.end)>f(r.start),'false accepted endpoint')
    for t,refines in group(rows['X'],lambda x:x.trial).items():
        need(t in trials and len(refines)<=12 and decisions[t].decision in (4,5),
             'unexpected ground refinement')
        first=refines[0]
        for j,x in enumerate(refines):
            need(x.tick==trials[t].tick and (x.body,x.tag)==(first.body,first.tag) and
                 f(trials[t].start)<=f(x.reached)<=f(x.requested)<=f(out[t].end),
                 'foreign refinement')
            if j:
                need(x.requested==refines[j-1].onset and f(x.requested)<f(refines[j-1].requested),
                     'bad refine target')
        if groups[t]:
            b=groups[t][-1]
            need(any(s.batch==b.batch and (s.tag,b.first+s.slot)==(first.tag,first.body)
                     for s in rows['S']),'wrong refine identity')
    return trials,out,decisions,groups


def annotation(b,e,slot,jobs,winner,published):
    """Projection of one attempted slot. None of these records proves motion."""
    if slot.slot not in jobs:
        role='unclaimed'
    elif b.first==1:
        role='solo'
    elif winner is None or slot.slot>winner:
        role='required'
    elif slot.slot==winner:
        role='stop'
    else:
        role='restored'
    return dict(role=role,source_body=b.first+slot.slot,private_body=b.private_first+slot.slot,
                probe=RETURNS[e.kind],motion='private' if slot.slot in jobs else 'unclaimed',
                tick_end_body=published[b.tick].get(slot.tag,'unknown'))


def check_annotation(b,e,slot,jobs,winner,published,fields):
    expected=annotation(b,e,slot,jobs,winner,published)
    for key,value in expected.items():
        need(str(fields[key])==str(value),f'{key} not supported by source or publication evidence')
