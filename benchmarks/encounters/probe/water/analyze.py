"""Join cap decisions to immutable 453/454 probes. No simulator, clock or scheduler."""
import csv
import json
import math
import subprocess
import sys
from collections import Counter, defaultdict, namedtuple
from itertools import chain
from pathlib import Path

from collect import BASE, HERE, TICKS, digest, need, refs
sys.path.insert(0,str(HERE.parent/'screen'))
from replay import Probe
from reader import (ROWS, f, read, group, ancestry, published, attempts, LABELS, REASONS, RETURNS)

LUNAR='17ff8be56e94d7c483133fd766925d0a0fe18198'
HASHES={'500':'78ec6b523e60aa8a024b7793c1ea63362b9b730da053253a007a341c3ce0bbc6',
        '250':'5808c586b5efb34da7c9749a82c46f088654dd67e050d3c41fab8c566485b254'}
Y=namedtuple('Y','tick trial batch slot tag parts code passive changed kind first last boxes disks number '
             'start target primary abl cap feed air until thermal path before accepted retry end '
             'contact turn travel loss rotation angular drive volume speed tight rate')
ROWS['Y']=Y
INF=math.inf
EVENTS=['none','ground','pressure','radial']


def controls(root,lunar):
    subprocess.run(['git','diff','--quiet',BASE,LUNAR,'--','src','examples','content',
                    'build.rs','Cargo.toml','Cargo.lock'],check=True)
    ref=refs(root)
    for case in TICKS:
        path=lunar/(case+'.csv')
        need(digest(path)==HASHES[case],'incorrect lunar control')
        with path.open() as stream:
            need([dict(case=case,**r) for r in csv.DictReader(stream)]==ref[case],'control drift')
    return ref


def unpack(r):
    s=Y(*r[:15],*map(f,r[15:]))
    need(s.start<=s.end<=s.retry<=s.path<=s.thermal<=s.until<=s.target,'nonmonotone segment')
    need(s.before<=s.path and s.end<=s.before and s.changed==math.isfinite(s.accepted),
         'bad material advance')
    need(s.speed>=0 and s.tight>=0 and s.rate>=0 and s.kind in range(3),'invalid sample')
    if s.volume<0:
        need(s.boxes+s.disks==s.rate==s.speed==s.tight==0,'water on missing sample')
    need(s.primary==1/60 if s.kind==1 else s.primary>=2,'unexpected control')
    need(s.cap==max(min(s.primary,s.abl),math.nextafter(s.start,INF)-s.start),'unexpected ablation')
    need(min(s.target,s.start+pre(s)[0])==s.until,'unknown pre-thermal cap')
    return s


def pre(s):
    caps={('default','control','coast')[s.kind]:s.primary,'feed':s.feed,'ablation':s.abl,'air':s.air}
    if s.volume>=0:
        caps.update(cross=1/(25*s.speed) if s.speed else INF,hz240=1/240,
                    damping=1/(4*s.rate) if s.rate else INF)
    h=min(caps.values())
    names=[k for k,v in caps.items() if v==h and s.start+h<=s.target]
    if s.target<=s.start+h:
        names.append('target')
    return h,'+'.join(names)


def ends(s):
    # Separate path selection from a coincident event or a shortened retry.
    order=['contact','turn','travel']
    names=[k for k in order if s.start+getattr(s,k)==s.path]
    if s.path==s.thermal:
        names.append('thermal' if s.thermal<s.until else pre(s)[1])
    return '+'.join(names) or 'approach'


def wet(s):
    return 'none' if s.volume<0 else 'zero' if not s.volume else 'wet'


def eligible(s):
    # End a window before a retry, boundary or unclassified path. The original
    # terminal target can be packed with a preceding crossing but never passed.
    return (s.volume>=0 and s.boxes+s.disks>0 and s.start<s.end==s.until==s.thermal
            and not s.first and not s.last and s.accepted>=s.before
            and pre(s)[1] in ('cross','target') and s.speed>=s.tight)


def span(s,free=False):
    v=0 if free else s.tight
    return min(s.feed,s.cap,s.air,s.contact,s.turn,s.travel,1/max(240,25*v,4*s.rate))


def packed(rows,free=False,strict=False):
    """Pack a continuous number of calls, rounding up within each observed window."""
    removed=0
    window=[]
    def finish():
        if len(window)<2:
            return 0
        if strict:
            count=(window[-1].end-window[0].start)/min(span(x,free) for x in window)
        else:
            count=math.fsum((x.end-x.start)/span(x,free) for x in window)
        return max(0,len(window)-max(1,math.ceil(count)))
    for s in rows:
        if not eligible(s) or (window and (wet(window[-1])!=wet(s) or window[-1].end!=s.start)):
            removed+=finish()
            window=[]
        if eligible(s):
            window.append(s)
    return removed+finish()


def describe(s):
    pre_cap=pre(s)[1]
    if pre_cap.find('cross')>=0:
        need(0<=s.tight<=s.speed*(1+1e-8),'geometry larger than sphere bound')
    return (pre_cap,ends(s),EVENTS[s.first],int(s.accepted<s.before),EVENTS[s.last],
            int(s.thermal<s.until),int(s.end<s.thermal),int(s.end==s.target))


def bundle(path,controls,focus,water=False):
    rows=group(read(path),lambda r:type(r).__name__)
    cuts=ancestry(rows)
    published(rows,controls,cuts)
    attempts(rows,controls)
    records=group(chain.from_iterable(rows[k] for k in 'SEJHQI'),lambda r:r.batch)
    probes={}
    for b in rows['B']:
        if b.tick in focus:
            p=Probe(b,records[b.batch],cuts)
            if p.pool:
                p.verify_fifo()
            probes[b.batch]=p
    identity={k:sorted(rows[k]) for k in 'CMWPTDRX'}
    segments=defaultdict(list)
    counts=Counter()
    limits=defaultdict(Counter)
    speeds=defaultdict(list)
    for r in rows['Y']:
        if r.tick not in focus:
            continue
        s=unpack(r)
        context='other'
        if s.slot:
            p=probes[s.batch]
            j=p.jobs[s.slot-1]
            need((j.tick,j.trial,j.tag,f(j.requested))==(s.tick,s.trial,s.tag,s.target),
                 'segment not owned by claimed job')
            segments[s.batch,s.slot-1].append(s)
            context='pool' if p.pool else 'serial'
        counts[s.tick,context,wet(s),s.passive,*describe(s)]+=1
        code=s.code if s.parts==1 and s.code in (401,402,436) else 0
        a=limits[s.tick,context,s.tag if code else 0,code,s.slot-1 if s.slot and code else -1]
        a['segments']+=1
        a[wet(s)]+=1
        a['passive']+=s.passive
        a['structural']+=s.changed
        a['boxes']+=s.boxes
        a['disks']+=s.disks
        a['empty_geometry']+=s.volume>=0 and not s.boxes+s.disks
        a['panel_response']+=math.isfinite(s.loss)
        a['control']+=s.kind==1
        a['finite_feed']+=math.isfinite(s.feed)
        a['finite_ablation']+=math.isfinite(s.abl)
        a['air_subcontrol']+=s.air<1/60
        if s.volume>=0:
            values=[25*s.speed,240,4*s.rate]
            for k,v in zip(['water_cross','water_240','water_damp'],values):
                a[k]+=v==max(values)
            a['ties']+=values.count(max(values))>1
            a['nonzero_damping']+=s.rate>0
            need(s.tight<=s.speed*(1+1e-8),'unexpected support speed')
        a['request_cross']+=pre(s)[1]=='cross'
        a['request_tie']+='+' in pre(s)[1]
        a['end_cross']+=s.end==s.until and pre(s)[1]=='cross'
        a['end_turn']+=s.end==s.path and ends(s)=='turn'
        a['end_target']+=s.end==s.target
        a['event']+=bool(s.last)
        if pre(s)[1]=='cross' and s.boxes+s.disks:
            speeds[s.tick,context,s.tag if code else 0,wet(s)].append(s)
    if water:
        need(bool(counts),'missing cap records')
        for b,p in probes.items():
            for i,j in p.jobs.items():
                run=segments[b,i]
                need(len(run)==j.segments and [s.number for s in run]==list(range(1,len(run)+1)),
                     'incomplete job')
                need(sum(s.changed for s in run)==j.material and sum(s.accepted<s.before for s in run)==j.shortened
                     and sum(s.last==1 for s in run)==j.ground,'counter mismatch')
                if run:
                    need(run[0].start==f(j.initial) and run[-1].end<=f(j.reached)
                         and all(a.end==z.start for a,z in zip(run,run[1:])),'bad clock chain')
    return identity,probes,segments,counts,limits,speeds


def same(a,b):
    need(set(a)==set(b),'probe set mismatch')
    for n,p in a.items():
        q=b[n]
        need(p.b[:-1]==q.b[:-1] and p.slots==q.slots and p.stop==q.stop and p.e[:-1]==q.e[:-1],
             'probe input or disposition mismatch')
        for i in p.jobs.keys()|q.jobs.keys():
            if i not in p.jobs or i not in q.jobs:
                need(p.stop is not None and i<p.stop,'missing required job')
            else:
                x,y=p.jobs[i],q.jobs[i]
                need(x[:6]+x[10:]==y[:6]+y[10:],'different trajectory at common claim')


def compress(p,credit):
    """Same lanes and gaps. Shorten only service. Reports and tail stay charged."""
    need(set(credit)<=set(p.jobs),'unclaimed credit')
    latest=p.start
    for lane in p.lanes.values():
        shift=0
        for i in lane:
            cut=credit.get(i,0)
            need(0<=cut<=p.dur[i],'impossible service')
            shift+=cut
            latest=max(latest,p.signals.get(i,p.jobs[i].end)-shift)
    need(p.start<=latest<=p.end,'bad lane compression')
    return p.end-latest


def ordered(p,credit):
    """Enforce original claim order and report order, even if a worker finishes early."""
    last_claim=p.start
    finish={}
    shift={}
    for i in p.order:
        j=p.jobs[i]
        t=max(last_claim,j.claim-shift.get(j.worker,0))
        last_claim=t
        finish[i]=t+(j.end-j.claim)-credit.get(i,0)
        shift[j.worker]=j.end-finish[i]
    last_report=last_claim
    for i in sorted(p.signals,key=lambda i:(p.signals[i],i!=p.first.slot)):
        last_report=max(last_report,finish[i]+p.signals[i]-p.jobs[i].end)
    end=max(last_report,*finish.values())
    need(0<=p.end-end<=compress(p,credit),'invalid ordered sensitivity')
    return p.end-end


def write(out,name,header,rows):
    with (out/(name+'.csv')).open('x') as stream:
        w=csv.writer(stream,lineterminator='\n')
        w.writerow(header.split())
        w.writerows(rows)


def lanes(case,label,tick,probes,known):
    modes='strict instant free passive single high stop restored predecessor last all_cost missing_plus missing_only required forming no_event passive_missing passive_all passive_free clean'.split()
    totals=Counter()
    parts=defaultdict(Counter)
    for n,p in probes.items():
        if p.b.tick!=tick:
            continue
        totals['batches']+=1
        if not p.pool:
            totals['serial']+=len(p.jobs)
            for i,j in p.jobs.items():
                rows=known[n,i]
                totals['serial_segments']+=len(rows)
                totals['serial_cost']+=j.end-j.begin
                totals['serial_remove']+=packed(rows)
                if rows:
                    totals['serial_delta']+=(j.end-j.begin)*packed(rows)//len(rows)
            continue
        totals['service']+=p.service
        totals['tail']+=p.tail
        totals['post']+=p.post
        totals['unknown_slots']+=p.unseen
        totals['jobs']+=len(p.jobs)
        totals['segments']+=sum(j.segments for j in p.jobs.values())
        masks={k:{} for k in modes}
        bytag=defaultdict(dict)
        for seq in p.lanes.values():
            for pos,i in enumerate(seq):
                j=p.jobs[i]
                dur=p.dur[i]
                if (n,i) not in known:
                    need(p.stop is not None and i<p.stop,'non-speculative unknown')
                    totals['missing']+=1
                    totals['missing_segments']+=j.segments
                    totals['missing_service']+=dur
                    masks['missing_only'][i]=masks['missing_plus'][i]=dur
                    # Even an unmatched speculative job cannot begin passive
                    # with a frame, thrust, an evolving fold or a gear request.
                    if i in p.single and not p.slots[i].flags&(16|64|128):
                        masks['passive_missing'][i]=dur
                    continue
                rows=known[n,i]
                if not rows:
                    continue
                slot=p.slots[i]
                role='high' if p.stop is None or i>p.stop else 'stop' if i==p.stop else 'restored'
                single=i in p.single
                passive=all(s.passive for s in rows)
                need(not passive or single,'unexpected passive classification')
                rm=packed(rows)
                free=packed(rows,free=True)
                strict=packed(rows,strict=True)
                need(0<=strict<=rm<=free<len(rows),'invalid packed count')
                totals['remove']+=rm
                totals['free_remove']+=free
                totals['strict_remove']+=strict
                charge=dur*rm//len(rows)
                totals['charged']+=charge
                masks['instant'][i]=masks['missing_plus'][i]=charge
                masks['strict'][i]=dur*strict//len(rows)
                masks['free'][i]=dur*free//len(rows)
                masks[role][i]=charge
                if role!='restored':
                    masks['required'][i]=charge
                masks['last' if pos==len(seq)-1 else 'predecessor'][i]=charge
                if slot.flags&64:
                    masks['forming'][i]=charge
                if not (j.ground or j.shortened or j.reason or j.replans or j.reached!=j.requested):
                    masks['no_event'][i]=charge
                if passive:
                    need(not slot.flags&(1|16|64|128),'changed passive source')
                    masks['passive'][i]=masks['passive_missing'][i]=charge
                    masks['passive_free'][i]=dur*free//len(rows)
                    if rm:
                        masks['passive_all'][i]=dur
                    if (not (slot.flags|j.flags)&(1|2|4|8|16|32|64|128|512|1024)
                        and not (j.ground or j.reason or j.replans or slot.linked)):
                        masks['clean'][i]=charge
                    totals['passive_removed']+=rm
                if single:
                    masks['single'][i]=charge
                if rm:
                    masks['all_cost'][i]=dur
                bytag[j.tag][i]=charge
                k=(j.tag,i,rows[0].parts,rows[0].code)
                a=parts[k]
                a['jobs']+=1
                a['segments']+=len(rows)
                a['passive']+=sum(s.passive for s in rows)
                a['remove']+=rm
                a['min_remove']+=strict
                a['free_remove']+=free
                a['cross']+=sum(pre(s)[1]=='cross' for s in rows)
                a['turn']+=sum(ends(s)=='turn' for s in rows)
                a['unloaded']+=sum(s.volume==0 for s in rows)
                a['wet']+=sum(s.volume>0 for s in rows)
                a['forming']+=bool(slot.flags&64)
                a['frame']+=bool(slot.flags&1)
                a['flags_or']|=slot.flags
                a['flags_and']=slot.flags if a['jobs']==1 else a['flags_and']&slot.flags
                a['after_or']|=j.flags
                a['cpu']+=dur
                a['charge']+=charge
                a['restored']+=role=='restored'
                a['critical']+=p.signals.get(i,j.end)==p.end
                a['changed']+=sum(s.changed for s in rows)
                a['short']+=j.shortened
                a['ended_early']+=j.reached<j.requested
                a['zero_gain']+=not rm
                for s in rows:
                    if pre(s)[1]=='cross':
                        a['tight_fraction']+=s.tight/s.speed
        need(compress(p,{})==0,'changed original')
        for mode,m in masks.items():
            totals[mode]+=compress(p,m)
        totals['ordered']+=ordered(p,masks['instant'])
        totals['ordered_single']+=ordered(p,masks['single'])
        totals['ordered_passive']+=ordered(p,masks['passive'])
        totals['ordered_required']+=ordered(p,masks['required'])
        totals[RETURNS[p.e.kind]]+=compress(p,masks['instant'])
        need(ordered(p,{})==0,'ordered replay drift')
        for tag,credit in bytag.items():
            (i,)=credit
            s=known[n,i][0]
            parts[tag,i,s.parts,s.code]['alone']+=compress(p,credit)
    return totals,parts


def analyze(root,lunar,raw,out):
    ref=controls(root,lunar)
    meta=json.loads((raw/'identity.json').read_text())
    need(meta['ledger']==digest(root/'inputs.json') and meta['revision']==BASE and
         meta['reference']==digest(root/'controls.csv'),'wrong input identity')
    out.mkdir()
    caprows=[]
    details=[]
    speedrows=[]
    exits=Counter()
    exposure=[]
    tags=[]
    agreement=[]
    for case,focus in TICKS.items():
        known={}
        for fresh,label in [(True,'trace'),(True,'work')]+[(False,k) for k in LABELS]:
            path=(raw if fresh else root)/(label+'-'+case+'.raw')
            if fresh:
                need(meta['runs'][path.name]==digest(path),'raw changed')
            identity,probes,segments,counts,limits,speeds=bundle(path,ref[case],focus,fresh)
            if fresh and label=='trace':
                base=identity
                first=probes
            need(identity==base,'source masks, roster, trial, cut, clock or refinement drift')
            same(first,probes)
            if fresh:
                for k,rows in segments.items():
                    need(known.setdefault(k,rows)==rows,'inconsistent cap samples')
                reasons={d.trial:d.decision for d in identity['D']}
                for p in probes.values():
                    for i,j in p.jobs.items():
                        role=('serial' if not p.pool else 'required' if p.stop is None or i>p.stop else
                              'winner' if i==p.stop else 'restored')
                        exits[case,label,j.tick,RETURNS[p.e.kind],reasons[j.trial],role,
                              REASONS[j.reason],int(j.reached==j.requested),int(bool(j.segments))]+=1
                detail_fields=('segments passive structural control finite_feed finite_ablation air_subcontrol '
                    'panel_response none zero wet boxes disks empty_geometry water_cross water_240 water_damp '
                    'ties nonzero_damping request_cross request_tie end_cross end_turn end_target event')
                if label=='trace':
                    from statistics import median
                    for key,v in sorted(speeds.items()):
                        medians=[median(nums) for nums in [
                            [s.speed for s in v],[s.tight for s in v],[s.tight/s.speed for s in v],
                            [(s.until-s.start)*1e6 for s in v],
                            [min(s.target-s.start,span(s))*1e6 for s in v],
                            [4*s.rate for s in v]]]
                        speedrows.append([case,*key,len(v),*[round(x,5) for x in medians],
                                          sum(span(s)==1/240 for s in v),
                                          sum(4*s.rate>0 and span(s)==1/(4*s.rate) for s in v)])
                    for key,a in sorted(limits.items()):
                        details.append([case,*key,*[a[k] for k in detail_fields.split()]])
                for k,num in sorted(counts.items()):
                    caprows.append([case,label,*k,num])
            for tick in focus:
                subset=[p for p in probes.values() if p.b.tick==tick]
                keys={(p.b.batch,i) for p in subset for i in p.jobs}
                common=keys&known.keys()
                agreement.append([case,'water' if fresh else 'ledger',label,tick,len(subset),
                    *[sum(p.e.kind==kind for p in subset) for kind in range(3)],
                    len(keys),len(common),sum(p.unseen for p in subset),sum(len(p.expected.restored) for p in subset if p.pool),
                    sum(len(v) for (n,i),v in known.items() if (n,i) in common)])
                if fresh:
                    continue
                result,parts=lanes(case,label,tick,probes,known)
                fields=('batches serial jobs segments service tail post unknown_slots missing missing_segments '
                        'missing_service strict_remove remove free_remove charged strict instant free passive single '
                        'high stop restored predecessor last all_cost missing_only missing_plus required ordered ordered_single '
                        'all earlier reject serial_segments serial_remove serial_cost serial_delta forming no_event ordered_required '
                        'passive_removed passive_missing passive_all passive_free clean ordered_passive')
                exposure.append([case,label,tick,*[result[k] for k in fields.split()]])
                if label=='trace1':
                    columns=('jobs segments cross turn unloaded wet passive forming frame changed short ended_early '
                             'restored critical zero_gain min_remove remove free_remove cpu charge alone flags_or flags_and after_or')
                    for key,d in sorted(parts.items()):
                        if key[3] in (401,402,436) or d['remove']:
                            tags.append([case,tick,*key,*[d[k] for k in columns.split()],
                                         round(d['tight_fraction']/d['cross'],5) if d['cross'] else ''])
    write(out,'caps','case capture tick context water passive request sweep event shortened final_event thermal_cut clipped at_target segments',caprows)
    write(out,'speeds','case tick context tag water n sphere_m_s posed_m_s ratio request_us posed_us damping_Hz hit_240 hit_damp',speedrows)
    write(out,'limits','case tick context tag code slot '+detail_fields,details)
    write(out,'exits','case capture tick return decision role reason reached_target segmented jobs',
          [[*k,n] for k,n in sorted(exits.items())])
    write(out,'coverage','case source capture tick probes all earlier rejected claimed identified unclaimed restored identified_segments',agreement)
    write(out,'lanes','case capture tick '+fields,exposure)
    write(out,'jobs','case tick tag slot parts first_code '+columns+' mean_speed_ratio',tags)


if __name__=='__main__':
    analyze(*(Path(s) for s in sys.argv[1:]))
