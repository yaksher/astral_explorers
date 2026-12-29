"""Read-only 23-water-fold screen. No stepper or new clock."""
from collections import Counter, defaultdict
import json
import math
from pathlib import Path
import subprocess
import sys
import tomllib

HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent/'water'))
import analyze as cap
from reader import RETURNS, REASONS, f
from export import digest, need

BASE='baa4de41c23c05c919f4190bf89fb38938231403'
BAD=1|2|4|8|16|128|512  # frame, natural, parked, rupture, thrust, gear, failure
MODES=('ordinary','ordinary5','v5','v2','whole5','whole2','min5','min2','dry','wet5',
       'no_heat','no_edits','unmarked','required','restored','missing_upper','v0')
# A fixed set of original claims is used in each counterfactual. Unscheduled
# work remains unknown, even if the recorded source appears elsewhere.


def blocked(slot,j):
    if slot.parts!=1 or not slot.flags&64:
        return 'not_forming_single'
    if (slot.flags|j.flags)&BAD or slot.linked:
        return 'frame_or_state'
    if j.reason:
        return REASONS[j.reason]
    if j.reached!=j.requested or j.replans or j.shortened or j.material:
        return 'interruption'
    return None


def window_reject(slot,j,rows):
    """Apply to ordinary jobs, partition by the first known exclusion."""
    if f(j.onset)>f(j.initial):
        return 'onset'
    if j.ground or any(s.first or s.last for s in rows):
        return 'boundary'
    if not j.flags&64 or any(s.passive for s in rows):
        return 'forming_ended'
    if (slot.flags^j.flags)&1024:
        return 'edit_flag_change'
    if any(s.thermal!=s.until or math.isfinite(s.abl) or math.isfinite(s.feed)
           or s.changed or s.end!=s.before or s.accepted<s.before for s in rows):
        return 'thermal_feed_or_material'
    return None


def variation(a,b,small=False):
    need(min(a,b)>0,'not continuously sampled as wet')
    return abs(a-b)/(min(a,b) if small else max(a,b))


def estimate(rows,tol=None,whole=False,small=False,only=None,stock=False):
    """Number of steps removed at 4 cm. No credit for steps with an observed cut."""
    removed=0
    win=[]
    def finish():
        if len(win)<2:
            return 0
        h=min(cap.span(s._replace(tight=s.speed) if stock else s) for s in win)
        n=math.ceil((win[-1].end-win[0].start)/h)
        return max(0,len(win)-max(1,n))
    for s in rows:
        usable=cap.eligible(s) and (only is None or cap.wet(s)==only)
        reset=not usable
        if win and usable:
            last=win[-1]
            reset=last.end!=s.start or cap.wet(last)!=cap.wet(s)
            if not reset and tol is not None and s.volume>0:
                if whole:
                    volumes=[q.volume for q in win]+[s.volume]
                    diff=variation(min(volumes),max(volumes),small)
                else:
                    diff=variation(last.volume,s.volume,small)
                reset=diff>tol
        if reset:
            removed+=finish()
            win=[]
        if usable:
            win.append(s)
    return removed+finish()


def ordered(p,credits):
    """Replay fixed worker assignment in stock order. Preserve idle and dispatch gaps."""
    need(set(credits)<=set(p.jobs),'unclaimed job credited')
    previous={}
    frontier=p.start
    finish={}
    for i in p.order:
        j=p.jobs[i]
        need(0<=credits.get(i,0)<=p.dur[i],'invalid charge')
        prior=previous.get(j.worker)
        ready=j.claim if prior is None else finish[prior]+j.claim-p.jobs[prior].end
        frontier=max(frontier,ready)
        finish[i]=frontier+(j.begin-j.claim)+(p.dur[i]-credits.get(i,0))
        previous[j.worker]=i
    # First signal closes this fixed queue after its last recorded claim. The
    # highest priority interruption, not the signal order, determines the stop.
    for i in sorted(p.signals,key=lambda k:(p.signals[k],k!=p.first.slot)):
        frontier=max(frontier,finish[i]+p.signals[i]-p.jobs[i].end)
    last=max(frontier,*finish.values())
    need(max(p.signals,default=None)==p.stop,'changed stop')
    saved=p.e.finish-(last+p.tail+p.post)
    need(saved==cap.ordered(p,credits),'independent lane replay disagrees')
    return saved


def inputs(ledger,water,lunar):
    subprocess.run(['git','diff','--quiet',BASE,cap.BASE,'--','src','content','examples',
                    'build.rs','Cargo.lock','Cargo.toml'],check=True)
    ref=cap.controls(ledger,lunar)
    meta=json.loads((water/'identity.json').read_text())
    need(digest(HERE/'plan.md')=='5d701b9175044004abb898417a95ed486cea82b87eb412746e77a02e510a2756',
         'pre-screen plan changed')
    need(meta==json.loads((cap.HERE/'identity.json').read_text()),'wrong observer input')
    need(meta['reference']==digest(ledger/'controls.csv') and meta['ledger']==digest(ledger/'inputs.json'),
         'observer control drift')
    for path,h in meta['runs'].items():
        need(digest(water/path)==h,'Y record mismatch')
    catalogue=tomllib.loads(subprocess.check_output(
        ['git','show',BASE+':content/parts.toml'],text=True))
    widths={v['code']:v.get('width',0) for v in catalogue['parts']}
    need(all(len(rows)==181 for rows in ref.values()),'short controls')
    return ref,widths


def captures(case,ref,water,ledger):
    focus=cap.TICKS[case]
    merged={}
    codes={}
    base=None
    for fresh,label in [(True,'trace'),(True,'work')]+[(False,k) for k in cap.LABELS]:
        path=(water if fresh else ledger)/(label+'-'+case+'.raw')
        ident,probes,segments,*_=cap.bundle(path,ref[case],focus,fresh)
        if base is None:
            base,source=ident,probes
        need(ident==base,'cut, clocks, trial or decision drift')
        cap.same(source,probes)
        if fresh:
            second=probes
            for key,rows in segments.items():
                need(merged.setdefault(key,rows)==rows,'inconsistent window')
                for s in rows:
                    need(codes.setdefault(s.tag,s.code)==s.code,'hardware changed')
        else:
            # Check the second Y capture too for speculation absent in the first.
            cap.same(second,probes)
            yield label,probes,merged,codes


def delta(s,j,rows,role):
    need(estimate(rows,stock=True)==0,'stock 4 cm lost a segment')
    n=estimate(rows)
    need(n==cap.packed(rows,strict=True),'strict replication failed')
    rm=Counter(ordinary=n,ordinary5=estimate(rows,.05))
    reason=window_reject(s,j,rows)
    if reason:
        return rm,reason
    for pct in (5,2):
        t=pct/100
        rm[f'v{pct}']=estimate(rows,t)
        rm[f'whole{pct}']=estimate(rows,t,whole=True)
        rm[f'min{pct}']=estimate(rows,t,small=True)
    rm['v0']=n  # no volume guard
    rm['dry']=estimate(rows,only='zero')
    rm['wet5']=estimate(rows,.05,only='wet')
    need(rm['dry']+rm['wet5']==rm['v5'],'transition bridged')
    rm['no_heat']=rm['v5'] if not (s.flags|j.flags)&32 else 0
    rm['no_edits']=rm['v5'] if not (s.flags|j.flags)&1024 else 0
    rm['unmarked']=rm['v5'] if not (s.flags|j.flags)&(32|1024) else 0
    rm[role]=rm['v5']
    rm['missing_upper']=rm['v5']
    return rm,'candidate' if rm['v5'] else 'no_merge'


def reduce_tick(probes,known,codes,widths,tick):
    totals=Counter()
    groups=defaultdict(Counter)
    events=Counter()
    for n,p in probes.items():
        if p.b.tick!=tick:
            continue
        totals['probes']+=1
        totals[RETURNS[p.e.kind]]+=1
        totals['unclaimed']+=p.unseen
        credit=defaultdict(dict)
        tags=defaultdict(dict)
        if p.pool:
            totals.update(service=p.service,tail=p.tail,post=p.post)
            need(ordered(p,{})==0,'stock changed')
        for i,j in p.jobs.items():
            s=p.slots[i]
            role='required' if p.stop is None or i>p.stop else 'winner' if i==p.stop else 'restored'
            totals[role+'_jobs']+=1
            totals['serial']+=int(not p.pool)
            rows=known.get((n,i))
            code=codes.get(j.tag,0)
            if rows is None:
                need(role=='restored','required claim missing')
                totals['missing']+=1
            reason=blocked(s,j)
            if reason is None and widths.get(code,0)<5:
                need(code in widths and widths[code]>0,'unresolved physical width')
                reason='small'
            if reason is None and rows is None:
                reason='missing'
                if not j.ground and f(j.onset)<=f(j.initial):
                    credit['missing_upper'][i]=p.dur[i]
                    totals['possible_missing']+=1
            if reason is None and not rows:
                reason='no_steps'
            key=(s.tag,i,code)
            a=groups[key] if s.parts==1 and s.flags&64 else None
            if a is not None:
                a['jobs']+=1
                a['restored']+=role=='restored'
                a['observed_steps']+=j.segments
                a['onsets']+=f(j.onset)>f(j.initial)
                a['ground']+=bool(j.ground)
                a['nonordinary']+=bool(j.reason)
                a['heated']+=bool((s.flags|j.flags)&32)
                a['earthwork']+=bool((s.flags|j.flags)&1024)
                a['source_flags']|=s.flags
            if reason is None:
                need(rows[-1].end==f(j.reached),'unknown terminal gap')
                rm,reason=delta(s,j,rows,role)
                if reason in ('candidate','no_merge'):
                    need(role!='winner','stop credited')
                    totals['selected']+=1
                    totals['samples']+=len(rows)
                    a['selected']+=1
                    a['wet']+=sum(x.volume>0 for x in rows)
                    a['zero']+=sum(x.volume==0 for x in rows)
                    a['steps']+=len(rows)
                    for k in ('v0','v5','v2','dry','wet5'):
                        a[k]+=rm[k]
                for k,count in rm.items():
                    need(0<=count<len(rows),'job erased')
                    totals[k+'_removed']+=count
                    if p.pool:
                        credit[k][i]=p.dur[i]*count//len(rows)
                    else:
                        need(count==0,'new serial opportunity')
                if p.pool:
                    tags[key][i]=credit['v5'].get(i,0)
            events[role,reason]+=1
        if p.pool:
            for mode in MODES:
                totals[mode]+=ordered(p,credit[mode])
            for key,cuts in tags.items():
                groups[key]['alone']+=ordered(p,cuts)
    need(sum(events.values())==sum(totals[k+'_jobs'] for k in ['required','restored','winner']),
         'jobs lost')
    return totals,groups,events


def screen(ledger,water,lunar,out):
    ref,widths=inputs(ledger,water,lunar)
    out.mkdir()
    summary=[]
    attrs=[]
    counts=[]
    loads=[]
    columns=('probes all earlier reject serial required_jobs winner_jobs restored_jobs unclaimed missing '
             'possible_missing selected samples v0_removed v5_removed v2_removed dry_removed wet5_removed service tail post').split()
    detail=('jobs restored observed_steps onsets ground nonordinary heated earthwork source_flags selected '
            'steps wet zero v0 v5 v2 dry wet5 alone').split()
    for case,focus in cap.TICKS.items():
        for label,probes,known,codes in captures(case,ref,water,ledger):
            for tick in focus:
                total,groups,events=reduce_tick(probes,known,codes,widths,tick)
                base=[case,label,tick]
                # The ledger has no wet vector samples. Bracket both independent
                # load thresholds with no wet credit and all wet runs passing.
                for volume in (0,5,2):
                    for load in (5,2):
                        loads.append([*base,volume,load,total['dry'],total[f'v{volume}']])
                summary.append([*base,*[total[k] for k in columns+list(MODES)]])
                for key,a in sorted(groups.items()):
                    attrs.append([*base,*key,*[a[k] for k in detail]])
                for k,v in sorted(events.items()):
                    counts.append([*base,*k,v])
    prefix='case capture tick '
    cap.write(out,'screen',prefix+' '.join(columns+list(MODES)),summary)
    cap.write(out,'loads',prefix+'volume_pct load_pct no_wet_credit_ns all_wet_pass_ns',loads)
    cap.write(out,'pieces',prefix+'tag slot code '+' '.join(detail),attrs)
    cap.write(out,'events',prefix+'role first_exclusion_or_result jobs',counts)


if __name__=='__main__':
    screen(*(Path(s) for s in sys.argv[1:]))
