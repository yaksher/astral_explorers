"""Read-only positive and negative checks. Mutate in-memory records only."""
import csv
from types import SimpleNamespace

from wait import (HERE, ROOT, LABELS, LEDGER, Probe, ceiling, checked, f, group, guards,
                  hold, immediate, need, pinned, read, validate)


def reject(op,*args):
    try:
        op(*args)
    except ValueError:
        return
    raise ValueError('accepted invalid input')


def independent(label):
    # Direct inspection using the recorded serial I, no replay or worker model.
    path = ROOT/f'{label}-500.raw'
    events = group((x for x in read(path) if x.tick == 32),lambda x:type(x).__name__)
    by_trial = group(events['B'],lambda b:b.trial)
    stop = {i.batch:i.slot for i in events['I']}
    by_batch = group(events['J']+events['H'],lambda j:j.batch)
    trials = groups = repeated = gain = 0
    for r in events['R']:
        if not r.rejected:
            continue
        prior = by_trial[r.trial][-1]
        now = by_trial[r.trial+1]
        need(now[0].start == prior.start and f(now[0].target) < f(prior.target), 'not immediate')
        trials += 1
        groups += len(now)
        repeated += next(s.rejected for s in events['R'] if s.trial==r.trial+1)
        b = now[0].batch
        if b in stop:
            ends = [(getattr(j,'end',None) or j.when,j.slot) for j in by_batch[b]]
            gain += max(t for t,_ in ends) - max(t for t,i in ends if i >= stop[b])
    need((len(events['T']),trials,groups,repeated)==(177,97,100,35), 'shadow reconciliation')
    with (HERE/'summary.csv').open() as stream:
        row, = [r for r in csv.DictReader(stream)
                if (r['case'],r['tick'],r['capture']) == ('500','32',label)]
    need(gain == int(row['ceiling_ns']) < 1_000_000,'gate')
    print(label, 'independent 500/32', gain)


def checks():
    refs = pinned()
    for label in LABELS:
        independent(label)
    with (LEDGER/'combined/logical.csv').open() as stream:
        expected = next(csv.DictReader(stream))['logical_sha256']
    rows = group(read(ROOT/'trace1-500.raw'), lambda r:type(r).__name__)
    _,_,_,by_trial = checked(rows,refs['500'],expected)
    batches = {p.b.batch:p for ps in by_trial.values() for p in ps}
    a,b = batches[1091],batches[1092]
    need((a.stop,b.first.slot,b.stop,b.e.kind)==(21,10,11,2), 'contested case')
    need(f(b.e.value) == f(b.jobs[11].reached)-f(b.b.start), 'duration')
    need(ceiling(b)==75167 and hold(b,21)['stop_gain_ns']==0, 'future winner leak')
    validate(b,[i for i in b.order if i>=11])
    reject(validate,b,[i for i in b.order if i>11])
    reject(validate,b,b.order[1:])
    reject(Probe,b.b,[r for r in b.records if r!=b.first],b.cuts)
    reject(Probe,b.b,[r for r in b.records if r!=b.jobs[11]],b.cuts)
    need(not immediate(a,None) and not immediate(None,b), 'missing probe')
    # Eligibility must work with only the input fields available at dispatch.
    def test(meta,slots=b.slots):
        return guards(a,SimpleNamespace(b=meta,slots=slots,pool=True),4)
    need(not any(test(b.b).values()), 'matching input')
    for change in [dict(tick=33), dict(trial=b.b.trial+1), dict(target=a.b.target),
                   dict(revision=9999), dict(private_first=1), dict(start=0)]:
        need(test(b.b._replace(**change))['context_change'],'bad trial guard')
    for change in [dict(tag=999),dict(paired=1-b.slots[0].paired),dict(linked=1)]:
        slots = {**b.slots,0:b.slots[0]._replace(**change)}
        need(any(test(b.b,slots).values()), 'bad roster guard')
    need(guards(batches[1013],batches[1014],4)['mask_change'], 'real mask change')
    good = batches[1015]
    need(ceiling(good)==0 and hold(good,8)['success_delay_ns']>0, 'success must be charged')
    need(hold(batches[1156],8)['withheld']>0, 'lower claims released on stop')
    inner = next(ps for ps in by_trial.values() if len(ps)>1 and ps[0].b.tick==32)
    need(inner[0].e.kind==1 and inner[0].e.value==inner[0].jobs[inner[0].stop].reached
         and not immediate(*inner[:2]), 'inner absolute return')
    reject(checked,{**rows,'T':rows['T'][1:]},refs['500'],expected)
    reject(checked,{**rows,'B':rows['B'][1:]},refs['500'],expected)
    print('guard, contested report, prefix, missing record and delay checks passed')


if __name__=='__main__':
    checks()
