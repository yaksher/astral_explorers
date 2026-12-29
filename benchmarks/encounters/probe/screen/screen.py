"""Compare logical scopes within one capture only. All cost fields in ns."""
from collections import Counter, defaultdict
import csv
import json
from pathlib import Path
import sys

from verify import LEDGER, need, verify
from reader import CASES, LABELS, RETURNS
from reduce import FOCUS
from replay import floor, load_blocks, readers, restored_after_instant

# Queue policies apply before knowing the disposition. None is an eligibility test.
POLICIES={
    'fill':('ideal','observed',False,0),
    'refine':('refine','observed',False,0),
    'guard':('guarded','observed',False,0),
    'service':('ideal','service',False,0),
    'barrier':('ideal','observed',True,0),
    'fee':('ideal','observed',False,250),
}


def write(path,rows):
    with path.open('x') as stream:
        writer=csv.DictWriter(stream,list(rows[0]),lineterminator='\n')
        writer.writeheader()
        writer.writerows(rows)


def bound(p):
    """Measure the fixed-claim headroom. Keep each join and return residual once."""
    c=Counter(probes=1,slots=p.b.n,jobs=len(p.jobs),unclaimed=p.unseen,probe_ns=p.span)
    if not p.pool:
        c['serial_ns']=p.span
        return c
    p.verify_fifo()
    c.update(joined=1,joined_ns=p.join-p.b.begin,launch_ns=p.start-p.b.begin,
             active_ns=p.service,join_tail_ns=p.tail,finalize_ns=p.post,
             service_floor_ns=p.active_floor)
    need(c['launch_ns']+p.service+p.tail+c['finalize_ns']==p.span,'clock decomposition')
    if p.stop is None:
        return c
    mismatch=p.first.slot!=p.stop
    if mismatch:
        try:
            p.stock(bug=True)
        except ValueError as error:
            need('incorrect winner' in str(error),'wrong negative')
        else:
            raise ValueError('first-report-wins escaped')
    high=p.oracle(p.priority)
    all_done=p.oracle(p.full)
    need(0<=high<=all_done,'negative lane compression')
    fixed=floor([d for i,d in p.dur.items() if i not in p.full])
    must=floor([d for i,d in p.dur.items() if i>=p.stop and i not in p.full])
    need(must<=fixed<=p.active_floor,'service lower bound')
    c.update(mismatch=int(mismatch),wrong_reader_caught=int(mismatch),stops=1,
             restored=len(p.expected.restored),priority_candidates=len(p.priority),
             older_candidates=len(p.full-p.priority),would_refine=int(p.must_refine),
             lane_priority_ns=high,lane_extra_ns=all_done-high,
             remaining_floor_ns=fixed,mandatory_floor_ns=must,
             fixed_cap_ns=p.service-fixed if p.full else 0,
             relaxed_cap_ns=p.service-must if p.full else 0)
    return c


def queue(p,policy):
    """One within-capture comparison. Do not pay a speedup for unobserved work."""
    if not p.pool:
        return Counter()
    rule,model,barrier,price=POLICIES[policy]
    deferred=p.mask(rule)
    stock=p.end if model=='observed' else p.queue(set(),model).end
    r=p.queue(deferred,model,barrier=barrier,price=price)
    missing=set(p.order)-set(r.launches)
    # Actual older claims restored in ascending order. Never-claimed slots need
    # no restoration, and newly skipped prior results are a separate obligation.
    need(set(r.outcome.restored)==set(p.expected.restored)-missing,'restored range')
    need(r.outcome[:3]==p.expected[:3],'return mismatch')
    need(all(i not in p.signals for i in r.waiting),'earlier interruption lost')
    active=[i for i,(_,_,finish,_) in r.launches.items() if r.closed is not None and finish>r.closed]
    last=max((t[2] for t in r.launches.values()),default=p.start)
    need(last<=r.end,'in-flight call omitted')
    if p.stop is None:
        need(set(r.launches)==set(p.jobs) and not r.waiting,'successful batch incomplete')
    open_slot=r.frontier is not None
    gain=stock-r.end
    optimistic=gain
    new_restored=0
    risk,changed,missing_cost=readers(p,r.waiting)
    best_risk,best_change,_=readers(p,r.waiting)
    preserved=set(r.launches)
    latest=r.end
    instant_held=0
    if open_slot:
        # By the first unseen claim every *known* uncertain slot is active
        # or done, including the winner. Unknown jobs are strictly lower.
        urgent=set(p.jobs)-deferred
        need(p.stop in urgent and urgent<=r.launches.keys() and p.unseen<=p.stop,'unbounded winner')
        need(all(r.launches[i][0]<=r.frontier for i in urgent),'frontier before urgent claims')
        latest=max(r.launches[i][2]+(p.signals[i]-p.jobs[i].end
                                     if model=='observed' and i in p.signals else 0)
                   for i in urgent)
        need(r.frontier<=r.closed<=latest<=r.end,'invalid closure bracket')
        # The first unseen job closes dispatch instantly. All urgent work
        # already in flight completes, including later stop reports.
        extra=restored_after_instant(p,r,p.unseen-1,deferred)
        new_restored=len(extra.restored)-len(p.expected.restored)
        instant_held=len(extra.restored)
        optimistic=stock-latest
        preserved=urgent
        best_risk,best_change,_=readers(p,{i for i in deferred if i>p.stop})
    need(optimistic>=gain,'optimistic frontier charged more')
    # Independent lower bound if every higher-priority job actually needs
    # completion. All measured jobs that must still finish are included once.
    required=preserved|{i for i in p.order if p.stop is None or i>=p.stop}
    mandatory=floor([p.dur[i] for i in required])
    missing_floor=max(0,mandatory-(latest-p.start))
    readers_only=preserved|{i for i in required if p.must_refine and p.slots[i].paired}
    read_floor=max(0,floor([p.dur[i] for i in readers_only])-(latest-p.start))
    need(read_floor<=missing_floor,'refinement-only floor inconsistent')
    report=Counter(affected=int(bool(deferred)),deferred=len(deferred),
                   deferred_run=len(deferred&set(r.launches)),unfinished_at_signal=len(active),
                   prior_missing=len(r.waiting),read_risk=risk,read_changed=changed,
                   missing_paired_ns=missing_cost,best_read_risk=best_risk,best_changed=best_change,
                   instant_extra_restored=new_restored,extra_restore_batches=int(new_restored>0),
                   instant_held=instant_held,open_post_ns=p.post if open_slot else 0,
                   prior_missing_batches=int(bool(r.waiting)),restored=len(r.outcome.restored),
                   old_skipped=len(set(p.expected.restored)-set(r.outcome.restored)),
                   open=int(open_slot),ties=int(r.ties),unseen_slots=p.unseen if open_slot else 0,
                   closure_range_ns=r.closed-r.frontier if open_slot else 0,
                   model_bias_ns=stock-p.end,delta_ns=gain,frontier_cap_ns=optimistic,
                   mandatory_gap_ns=missing_floor,reader_gap_ns=read_floor,late_ns=max(0,-gain),earlier_ns=max(0,gain))
    return report


def span(parts):
    # Do not include any sample formatting, fingerprinting or cross-tick gap.
    return sum(z-a for a,z in parts.values())


def totals(values):
    c=Counter()
    for v in values:
        c.update(v)
    return c


def percent(value,lower):
    return round(100*value/lower,4) if lower else ''


def line(data,names):
    return {k:data[k] for k in names.split()}


BASE=('probes slots jobs joined unclaimed stops restored mismatch wrong_reader_caught '
      'priority_candidates older_candidates would_refine probe_ns serial_ns joined_ns '
      'launch_ns active_ns join_tail_ns finalize_ns service_floor_ns lane_priority_ns '
      'lane_extra_ns remaining_floor_ns mandatory_floor_ns fixed_cap_ns relaxed_cap_ns')
DETAIL=('affected deferred deferred_run unfinished_at_signal prior_missing read_risk '
        'prior_missing_batches restored old_skipped open ties unseen_slots closure_range_ns '
        'model_bias_ns delta_ns frontier_cap_ns mandatory_gap_ns reader_gap_ns late_ns earlier_ns '
        'read_changed missing_paired_ns best_read_risk best_changed instant_extra_restored extra_restore_batches '
        'instant_held open_post_ns')


def analyze(root,case,label,output):
    periods={}
    observations=defaultdict(Counter)
    models=defaultdict(Counter)
    contested=[]
    records=[]
    for p in load_blocks(root/'run'/f'{label}-{case}.raw'):
        b=p.b
        tick=b.tick
        kind=RETURNS[p.e.kind]
        if tick not in periods:
            periods[tick]=(b.begin,p.e.finish)
        else:
            a,z=periods[tick]
            need(b.begin>=z,'overlapping batches')
            periods[tick]=(a,p.e.finish)
        c=bound(p)
        observations[tick,kind].update(c)
        if c['mismatch']:
            contested.append(dict(case=case,capture=label,tick=tick,trial=b.trial,batch=b.batch,
                                  first=p.first.slot,selected=p.stop,source_body=b.first+p.stop,
                                  last=max(p.jobs,key=lambda i:p.jobs[i].end),result=kind,
                                  return_bits=p.e.value,restored=len(p.expected.restored),
                                  unclaimed=p.unseen))
        for name in POLICIES:
            detail=queue(p,name)
            models[tick,kind,name].update(detail)
            if name=='fill' and p.pool:
                records.append(dict(tick=tick,trial=b.trial,batch=b.batch,result=kind,
                                    initial_unseen=p.unseen,stop=p.stop,
                                    **line(detail,DETAIL)))
    if records:
        write(output/f'{label}-{case}-detail.csv',records)
    summary=[]
    variants=[]
    queues=[]
    for t in ['all',*FOCUS[case]]:
        lower=span(periods if t=='all' else {t:periods[t]} if t in periods else {})
        entry=dict(case=case,capture=label,tick=t,span_lb_ns=lower)
        parts={kind:totals(c for (tick,k),c in observations.items()
                           if k==kind and t in ('all',tick)) for kind in RETURNS}
        full=totals(parts.values())
        need(full['probe_ns']<=lower,'cost beyond observed step')
        need(full['probe_ns']==full['serial_ns']+full['joined_ns']+full['finalize_ns'],
             'serial or join cost missing')
        for k in RETURNS:
            summary.append(dict(**entry,result=k,**line(parts[k],BASE)))
        stopped=totals([parts['reject'],parts['earlier']])
        for policy in POLICIES:
            row={kind:totals(c for (tick,k,m),c in models.items()
                             if m==policy and k==kind and t in ('all',tick)) for kind in RETURNS}
            net=totals(row.values())
            # Report all success penalties and favorable changes separately.
            # The conservative run allows no credit for faster successes.
            gain=net['delta_ns']
            debit=stopped['lane_priority_ns']+stopped['lane_extra_ns']-row['all']['late_ns']
            need(not net['read_changed'] and not net['best_changed'],'refinement predicate changed')
            if policy in ('refine','guard'):
                need(not net['read_risk'] and not net['best_read_risk'],'unpreserved possible reader')
            variants.append(dict(**entry,policy=policy,
                 non_probe_lb_ns=lower-full['probe_ns'],serial_ns=full['serial_ns'],
                 joined_ns=full['joined_ns'],post_join_ns=full['finalize_ns'],
                 stock_bias_ns=net['model_bias_ns'],reject_ns=row['reject']['delta_ns'],
                 retry_ns=row['earlier']['delta_ns'],success_ns=row['all']['delta_ns'],
                 success_debit_ns=row['all']['late_ns'],lane_less_debit_ns=debit,
                 net_ns=gain,net_pct=percent(gain,lower),no_success_credit_ns=gain-row['all']['earlier_ns'],
                 open=net['open'],missing_prior=net['prior_missing'],read_risk=net['read_risk'],
                 open_best_ns=net['frontier_cap_ns'],open_best_pct=percent(net['frontier_cap_ns'],lower),
                 prior_gap_ns=net['mandatory_gap_ns'],modeled_span_ns=lower-gain if lower else '',
                 best_no_success_credit_ns=net['frontier_cap_ns']-row['all']['earlier_ns'],
                 slack_to_10_ns=round(net['frontier_cap_ns']-lower/10,1) if lower else ''))
            if policy in ('fill','refine','guard','service'):
                for k in RETURNS:
                    queues.append(dict(**entry,policy=policy,result=k,**line(row[k],DETAIL)))
    return summary,variants,queues,contested


def exposure(out):
    # Never transfer a result or service length across captures. Only test
    # whether any of the other repetitions happened to cover this same slot.
    rows=[]
    with (LEDGER/'base/census.csv').open() as stream:
        census=list(csv.DictReader(stream))
    for case in ('500','250'):
        by_label={}
        for label in LABELS:
            with (out/f'{label}-{case}-detail.csv').open() as stream:
                by_label[label]={int(r['batch']):r for r in csv.DictReader(stream)}
        best={}
        for key,r in by_label['trace1'].items():
            alts=[records[key] for records in by_label.values()]
            need(all((x['tick'],x['trial'],x['stop'],x['result'])==
                     (r['tick'],r['trial'],r['stop'],r['result']) for x in alts),'unmatched probes')
            best[key]=min(int(x['initial_unseen']) for x in alts)
        for label,records in by_label.items():
            for t in ['all',*map(str,FOCUS[case])]:
                for k in ('reject','earlier'):
                    keep=[(i,r) for i,r in records.items() if r['result']==k and t in ('all',r['tick'])]
                    hit=[(i,r) for i,r in keep if int(r['open'])]
                    prior=next((r for r in census if (r['case'],r['capture'],r['tick'],r['probe'])
                                ==(case,label,t,k)),{})
                    rows.append(dict(case=case,capture=label,tick=t,result=k,joined=len(keep),
                                     open=len(hit),first_never_seen=sum(best[i]==int(r['initial_unseen'])
                                                                      for i,r in hit),
                                     unmeasured_suffix=sum(best[i] for i,_ in hit),
                                     restored=sum(int(r['stop'])-int(r['initial_unseen']) for i,r in keep),
                                     join_only_base_restored=prior.get('restored','')))
    return rows


def main(root,out):
    identity=verify(root)
    out.mkdir()
    (out/'identity.json').write_text(json.dumps(identity,indent=2)+'\n')
    tables={k:[] for k in ['observed','policies','claims','contested']}
    for case in CASES:
        for label in LABELS:
            print(case,label,flush=True)
            for rows,result in zip(tables.values(),analyze(root,case,label,out),strict=True):
                rows.extend(result)
    tables['exposure']=exposure(out)
    for k,rows in tables.items():
        write(out/f'{k}.csv',rows)
    need(sum(c['mismatch'] for c in tables['observed'] if c['tick']=='all')==
         len(tables['contested']),'missing contested row')
    need(sum(c['case']=='500' and c['capture']=='trace1' and c['tick']==32 and c['result']=='reject'
             for c in tables['contested'])==8,'lost combined contested floor rejection')


if __name__=='__main__':
    main(Path(sys.argv[1]),Path(sys.argv[2]))
