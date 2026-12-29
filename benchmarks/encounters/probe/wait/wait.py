"""One offline wait rule. Read archived ledger files, emit only CSV to stdout."""
import csv
import json
import subprocess
import sys
from collections import Counter, defaultdict
from hashlib import sha256
from itertools import chain
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent/'cancel'))
from cancel import FOCUS, LABELS, LEDGER, RUNTIME, Probe, disposition
from capture import check_build
from reader import ancestry, attempts, digest, f, group, inputs, need, published, read

ROOT = Path('/private/tmp/astral-23-probe-ledger-745014cf-267/target/combined/run')
BASE = 'fe44308caf68ccac0d6eb75fac106753d4591f2f'
COLUMNS = """trials no_probe probes pool serial solo inner earlier rejects refinements
reports contested after_no_probe retries repeat_reject retry_groups retry_inner
first_success first_earlier first_reject serial_retry erased losing_reports
tail_ns post_ns ceiling_ns with_inner_ns eligible mask_change roster_change
context_change proxy_ceiling_ns success held_success success_delay_ns
held_stops withheld withheld_reports stop_gain_ns stop_delay_ns
unknown_suffix ties charged_ns""".split()


def pinned():
    subprocess.run(['git','diff','--exit-code',RUNTIME,BASE,'--','src/debris_parallel.rs',
                    'src/debris.rs','src/intercraft.rs','src/intercraft/rest.rs',
                    'examples/saturn_crash.rs'], check=True)
    info = inputs(ROOT,RUNTIME)
    need(digest(ROOT/'inputs.json') == '200211e4d98d27881f9f3c4056d7c1109e2636c1bb7229b688fbbec0aed5c842'
         and info == json.loads((LEDGER/'combined/inputs.json').read_text()), 'unknown archive')
    for role in ('control','probe'):
        exe, manifest = check_build(ROOT.parent,role,RUNTIME)
        need(digest(exe) == info['binary'][role] and manifest['scene'] == info['scene'], 'identity')
        if role == 'probe':
            need(all(manifest['files'][k] == v for k,v in info['private'].items()), 'hook mismatch')
    with (ROOT/'controls.csv').open() as stream:
        refs = group(csv.DictReader(stream), lambda r:r['case'])
    need(refs.keys() == FOCUS.keys(), 'cases')
    for case, rows in refs.items():
        need([int(r['tick']) for r in rows] == list(range(1200 if case=='fly' else 181)), 'ticks')
    return refs


def checked(rows, ref, expected):
    cuts = ancestry(rows)
    public = published(rows,ref,cuts)
    trials, results, decisions, groups = attempts(rows,ref)
    records = group(chain.from_iterable(rows[k] for k in 'SEJHQI'), lambda r:r.batch)
    need(set(records) == {b.batch for b in rows['B']}, 'orphan batch')
    # Reproduce ledger/reduce.py's deterministic traversal digest in memory.
    logical = sha256()
    for k in 'TRDCMWPIX':
        for row in sorted(rows[k]):
            logical.update(repr(row).encode())
    probes = defaultdict(list)
    finish = trial = 0
    for b in sorted(rows['B'],key=lambda r:r.batch):
        p = Probe(b,records[b.batch],cuts)
        need(b.begin >= finish and b.trial >= trial, 'probe order')
        finish, trial = p.e.finish, b.trial
        if p.pool:
            p.verify_fifo()
        logical.update(repr((b[:-1],p.e[:-1])).encode())
        for i,s in sorted(p.slots.items()):
            logical.update(repr(s).encode())
            if i in p.jobs and (p.stop is None or i >= p.stop):
                j = p.jobs[i]
                logical.update(repr((j[:6],j[10:])).encode())
        probes[trial].append(p)
    need(logical.hexdigest() == expected, 'serial digest')
    need(len(public) == len(ref) and all(len(probes[k]) == len(groups[k]) for k in trials),
         'incomplete history')
    return trials, results, decisions, probes


def immediate(a,b):
    return (a is not None and b is not None and a.e.kind == 2 and b.b.trial == a.b.trial+1
            and b.b.tick == a.b.tick and b.b.start == a.b.start
            and f(b.b.target) < f(a.b.target))


def guards(a,b,decision):
    """Only prior outcome and current input metadata. No current jobs or stop."""
    def roster(p):
        return [(i,s.tag,s.start,s.born,s.parts,s.flags,s.onset) for i,s in sorted(p.slots.items())]
    def mask(p):
        return [(i,s.paired) for i,s in sorted(p.slots.items())]
    return dict(mask_change=mask(a)!=mask(b), roster_change=roster(a)!=roster(b),
                context_change=not (immediate(a,b) and decision == 4 and a.stop is not None
                    and a.pool and b.pool and a.b.first == b.b.first > 1
                    and a.b.private_first == b.b.private_first and a.b.revision == b.b.revision
                    and not any(s.linked for p in (a,b) for s in p.slots.values())))


def endpoint(p,i):
    return p.signals.get(i,p.jobs[i].end)


def ceiling(p):
    """Only the hindsight screen may remove every claim below the actual winner."""
    if not p.pool or p.stop is None:
        return 0
    end = max(endpoint(p,i) for i in p.order if i >= p.stop)
    gain = p.e.finish - (end+p.tail+p.post)
    need(0 <= gain == p.end-end and end >= p.signals[p.stop], 'lost required endpoint')
    return gain


def validate(p,kept):
    """Select from retained reports. Compare the visible pre-refinement roster."""
    need(kept == p.order[:len(kept)], 'non-prefix')
    reports = p.signals.keys() & set(kept)
    selected = max(reports, default=None)
    result = disposition(p.b,p.slots,p.jobs,selected,kept)
    need(result[:3] == p.expected[:3], 'lost winner or changed return')
    view = p.slots.copy()
    for i in kept:
        view[i] = p.jobs[i]
    for i in result.restored:
        view[i] = p.slots[i]
    serial = p.slots.copy()
    for i in reversed(range(p.b.n)):
        serial[i] = p.jobs[i]
        if f(p.jobs[i].reached) < f(p.b.target):
            break
    need(view == serial, 'changed refinement input')


def hold(p,k):
    """Fixed-prefix sensitivity. k is the previous winner, never the current one."""
    need(p.pool and k in p.slots, 'invalid barrier')
    lower = [i for i in p.order if i < k]
    if not lower:
        return Counter()
    need(k in p.jobs, 'claim gap')
    release = p.jobs[k].end
    # A stop by k closes before release. A complete k frees the suffix at J.end.
    delay = max(0,release-p.jobs[lower[0]].claim)
    close = min((h for i,h in p.signals.items() if i >= k), default=None)
    kept = [i for i in p.order if i >= k]
    ties = int(p.jobs[lower[0]].claim == release)
    if k not in p.signals:
        for i in lower:
            claim = p.jobs[i].claim+delay
            if close is not None and claim > close:
                break
            ties += int(claim == close)
            kept.append(i)
    validate(p,kept)
    end = max(endpoint(p,i)+(delay if i < k else 0) for i in kept)
    gain = p.e.finish - (end+p.tail+p.post)
    missing = p.order[len(kept):]
    counts = Counter(ties=ties, withheld=len(missing),
                     withheld_reports=sum(i in p.signals for i in missing))
    if not p.signals:
        need(not missing and -delay <= gain <= 0, 'success shortened')
        counts.update(held_success=int(delay>0),success_delay_ns=-gain)
    else:
        counts.update(held_stops=int(bool(delay or missing)),stop_gain_ns=max(0,gain),
                      stop_delay_ns=max(0,-gain))
        # A later first report can expose formerly censored claims on other lanes.
        first = min(p.signals[i]+(delay if i<k else 0) for i in kept if i in p.signals)
        counts['unknown_suffix'] = int(p.unseen>0 and first>p.first.when)
    return counts


def summarize(rows,ref,expected,case):
    trials, results, decisions, probes = checked(rows,ref,expected)
    ticks = defaultdict(Counter)
    for x in rows['X']:
        ticks[x.tick]['refinements'] += 1
    for t,r in sorted(trials.items()):
        c = ticks[r.tick]
        current = probes[t]
        c.update(trials=1,no_probe=int(not current),inner=max(0,len(current)-1),
                 rejects=results[t].rejected)
        for p in current:
            c.update(probes=1,pool=int(p.pool),serial=int(not p.pool),solo=int(p.b.first==1),
                     earlier=int(p.e.kind==1),reports=len(p.signals),
                     contested=int(bool(p.first and p.first.slot!=p.stop)))
        previous = probes[t-1]
        if not previous or previous[-1].e.kind != 2:
            continue
        a = previous[-1]
        if not current:
            c['after_no_probe'] += 1
            continue
        b = current[0]
        if not immediate(a,b):
            continue
        cap = ceiling(b)
        c.update(retries=1,retry_groups=len(current),retry_inner=len(current)-1,
                 repeat_reject=results[t].rejected,serial_retry=int(not b.pool),
                 ceiling_ns=cap,with_inner_ns=sum(ceiling(p) for p in current))
        c[['first_success','first_earlier','first_reject'][b.e.kind]] += 1
        if b.pool:
            c.update(tail_ns=b.tail,post_ns=b.post,erased=len(b.expected.restored),
                     losing_reports=max(0,len(b.signals)-1))
        reasons = guards(a,b,decisions[t-1].decision)
        c.update(reasons)
        if any(reasons.values()):
            continue
        c.update(eligible=1,proxy_ceiling_ns=cap,success=int(not b.e.kind))
        c.update(hold(b,a.stop))
    for tick in ('all',*FOCUS[case]):
        c = Counter()
        for value in (ticks.values() if tick=='all' else [ticks[tick]]):
            c.update(value)
        c['charged_ns'] = c['stop_gain_ns']-c['success_delay_ns']-c['stop_delay_ns']
        need(c['stop_gain_ns'] <= c['proxy_ceiling_ns'] <= c['ceiling_ns'] <= c['with_inner_ns'],
             'ceiling exceeded')
        need(c['probes']==c['pool']+c['serial']==c['trials']-c['no_probe']+c['inner'], 'coverage')
        yield tick,c


def run():
    refs = pinned()
    with (LEDGER/'combined/logical.csv').open() as stream:
        hashes = {(r['case'],r['capture']):r['logical_sha256'] for r in csv.DictReader(stream)}
    table = []
    for case in FOCUS:
        for label in LABELS:
            rows = group(read(ROOT/f'{label}-{case}.raw'),lambda r:type(r).__name__)
            for tick,c in summarize(rows, refs[case], hashes[case,label], case):
                table.append([case,label,tick,len(refs[case]) if tick=='all' else 1,*[c[k] for k in COLUMNS]])
    writer = csv.writer(sys.stdout,lineterminator='\n')
    writer.writerow(['case','capture','tick','ticks',*COLUMNS])
    writer.writerows(table)


if __name__=='__main__':
    run()
