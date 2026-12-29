"""Offline four-lane arithmetic on immutable traces. No propagation or hit prediction."""
from collections import defaultdict, namedtuple
from dataclasses import dataclass
import heapq
from statistics import median_low

from verify import need
from reader import batch, f

Outcome = namedtuple('Outcome', 'slot kind value restored unclaimed')
Run = namedtuple('Run', 'end first closed launches outcome frontier ties waiting')


def disposition(b, slots, jobs, stop, claims):
    if stop is None:
        need(len(claims)==b.n, 'incomplete roster without a stop')
        return Outcome(None,0,0,(),())
    j=jobs[stop]
    reject=slots[stop].paired and f(j.onset)>f(b.start)
    value=f(j.reached)-f(b.start) if reject else f(j.reached)
    return Outcome(stop,2 if reject else 1,value,tuple(sorted(i for i in claims if i<stop)),
                   tuple(i for i in range(b.n) if i not in claims))


def floor(services):
    """Preemptive relaxation plus indivisible longest call, in integer ns."""
    return max(max(services,default=0),(sum(services)+3)//4)


@dataclass
class Probe:
    b: object
    records: list
    cuts: dict

    def __post_init__(self):
        b=self.b
        (self.slots,self.jobs,self.order,self.stop,self.first,self.join,self.e)=batch(b,self.records,self.cuts)
        self.pool=self.join is not None
        self.signals={r.slot:r.when for r in self.records if type(r).__name__=='H'}
        self.unseen=b.n-len(self.jobs)
        self.span=self.e.finish-b.begin
        if not self.pool:
            return
        need(bool(self.jobs),'empty parallel batch')
        self.rank={i:n for n,i in enumerate(self.order)}
        self.starts=[]
        self.gaps={}
        self.dur={i:j.end-j.begin for i,j in self.jobs.items()}
        self.single={i for i,s in self.slots.items() if s.parts==1 and not s.flags&1}
        self.full={i for i in self.single if i in self.jobs and self.jobs[i].reached==b.target}
        self.priority={i for i in self.full if self.stop is None or i>self.stop}
        self.must_refine=(self.e.kind==2 and f(b.start)<f(b.start)+f(self.e.value)<f(b.target)
                          and f(b.target)-(f(b.start)+f(self.e.value))<=1e-6)
        self.expected=Outcome(self.stop,self.e.kind,f(self.e.value),
                              tuple(range(self.unseen,self.stop or 0)),tuple(range(self.unseen)))
        self.start=min(j.claim for j in self.jobs.values())
        self.end=max([j.end for j in self.jobs.values()]+list(self.signals.values()))
        self.tail=self.join-self.end
        self.post=self.e.finish-self.join
        self.service=self.end-self.start
        need(self.tail>=0 and self.post>=0,'double counted join')
        self.lanes=defaultdict(list)
        for i in self.order:
            self.lanes[self.jobs[i].worker].append(i)
        delays=[]
        for w,seq in self.lanes.items():
            self.starts.append((self.jobs[seq[0]].claim,self.rank[seq[0]],w,0))
            for k,(a,z) in enumerate(zip(seq,seq[1:])):
                gap=self.jobs[z].claim-self.jobs[a].end
                need(gap>=0 and a not in self.signals,'worker claimed after interruption')
                self.gaps[w,k]=(gap,self.rank[z])
                delays.append(gap)
        self.gap=median_low(delays) if delays else 0
        # A missing next claim was censored by the measured stop. Preserve its
        # observed lower limit in the calibrated replay. Test a zero-lag variant.
        cutoff=self.first.when if self.first else self.jobs[self.order[-1]].claim
        for w,seq in self.lanes.items():
            self.gaps[w,len(seq)-1]=(max(self.gap,cutoff+1-self.jobs[seq[-1]].end),b.n)
        self.active_floor=floor(list(self.dur.values()))
        need(self.active_floor<=self.service,'invalid service lower bound')

    def stock(self,bug=False):
        """Replay the recorded mutex choices, then compare the complete restoration."""
        reports=sorted(self.signals,key=lambda i:(self.signals[i],i!=self.first.slot))
        if reports:
            need(reports[0]==self.first.slot,'first report order')
        selected=(reports[0] if bug else max(reports)) if reports else None
        out=disposition(self.b,self.slots,self.jobs,selected,self.order)
        need(out==self.expected,'incorrect winner, return, or restoration')
        return out

    def mask(self,rule):
        if rule=='ideal':
            return self.full
        if rule=='refine':
            return set() if self.must_refine else self.full
        if rule=='guarded':
            # Still uses hindsight. Restrict the thought experiment to an
            # observed subset and preserve every possible simultaneous reader.
            if self.must_refine:
                return set()
            return {i for i in self.full if not self.slots[i].linked and
                    not self.slots[i].flags & (2|4|8|16|64|128|512|1024) and
                    not self.jobs[i].ground and not self.jobs[i].reason and
                    not self.jobs[i].replans and f(self.jobs[i].onset)<=f(self.b.start)}
        raise ValueError(rule)

    def oracle(self,remove):
        """Compress only the original lanes. Retain every gap, signal lag and tail."""
        if not remove:
            return 0
        need(remove<=self.full,'interrupted job erased')
        end=self.start
        for seq in self.lanes.values():
            shift=0
            for i in seq:
                j=self.jobs[i]
                if i in remove:
                    # Keep the point of its zero-duration call on this lane.
                    shift+=self.dur[i]
                end=max(end,self.signals.get(i,j.end)-shift)
        return self.end-end

    def queue(self,late,model='observed',barrier=False,price=0):
        """Stable partition of recorded claims. The first interruption closes dispatch.

        Known urgent jobs come first. A lane may execute a deferred call while
        the last urgent calls finish. The first request beyond the observed
        urgent prefix is marked separately, before using a measured filler.
        """
        need(late<=self.full,'uncertain job deferred')
        urgent=[i for i in self.order if i not in late]
        order=urgent+[i for i in self.order if i in late]
        need(set(order)==self.jobs.keys() and len(order)==len(self.jobs),'bad queue')
        immediate=model=='service'
        free=([(self.start,w,w,0) for w in range(1,5)] if immediate else self.starts.copy())
        heapq.heapify(free)
        end=self.start
        first=closed=frontier=None
        launches={}
        reports=[]
        ties=False
        for k,i in enumerate(order):
            if not free:
                break
            when,_,w,turn=heapq.heappop(free)
            if k==len(urgent) and barrier:
                # Even a barrier must count a worker reaching the unknown
                # suffix before the first known report.
                if closed is not None:
                    if self.unseen and when<=closed:
                        frontier=when
                        ties=when==closed
                    break
                when=max(when,end)
                free=[(max(t,when),r,l,n) for t,r,l,n in free]
                heapq.heapify(free)
            if closed is not None and when>closed:
                break
            if k==len(urgent) and self.unseen:
                frontier=when
                ties=when==closed
            # Equal stamps in the original run were already claimed under the lock.
            j=self.jobs[i]
            start=when+(0 if immediate else j.begin-j.claim)+price
            finish=start+self.dur[i]
            launches[i]=(when,start,finish,w)
            end=max(end,finish)
            if i in self.signals:
                report=finish+(0 if immediate else self.signals[i]-j.end)
                reports.append(i)
                if closed is None or report<closed or (report==closed and i==self.first.slot):
                    first,closed=i,report
                end=max(end,report)
            else:
                gap,rank=self.gaps.get((w,turn),(self.gap,self.b.n))
                heapq.heappush(free,(finish+(0 if immediate else gap),rank,w,turn+1))
        # Reaching the frontier after the final known claim also counts. This
        # can happen even without a deferred queue in the symmetric model.
        if (self.unseen and frontier is None and len(launches)==len(urgent)
                and free and closed is not None and free[0][0]<=closed):
            frontier=free[0][0]
            ties=frontier==closed
        selected=max(reports) if reports else None
        out=disposition(self.b,self.slots,self.jobs,selected,launches)
        need(out[:3]==self.expected[:3],'changed disposition, time or selected slot')
        expected_claims=set(self.order)
        missing=expected_claims-set(launches)
        need(self.stop is not None or not missing,'success lost work')
        if selected is not None:
            need(all(i in late or i<selected for i in missing),'missed a prior uncertain call')
            need(out.restored==tuple(i for i in self.expected.restored if i in launches),
                 'changed restoration order')
            need(set(out.unclaimed)==set(self.expected.unclaimed)|missing,'lost an unclaimed slot')
            need(all(row[0]<=closed for row in launches.values()),'post-signal claim')
            need(frontier is None or (selected>=self.unseen and frontier<=closed),
                 'unseen slot precedes selected stop')
        waiting={i for i in missing if i>selected} if selected is not None else set()
        return Run(end,first,closed,launches,out,frontier,ties,waiting)

    def verify_fifo(self):
        self.stock()
        fifo=self.queue(set())
        need(fifo.end==self.end and fifo.outcome==self.expected and fifo.frontier is None,
             'fixed queue changed order, stop, restoration or join')
        for i,(q,t,z,w) in fifo.launches.items():
            j=self.jobs[i]
            need((q,t,z,w)==(j.claim,j.begin,j.end,j.worker),'FIFO did not reproduce claim')
        if self.first:
            need(fifo.first==self.first.slot and fifo.closed==self.first.when,'FIFO missed first stop')
        need(fifo.end+self.tail+self.post==self.e.finish,'join or finalization lost')


def load_blocks(path):
    from itertools import chain
    from reader import read, ancestry, group
    events=group(read(path),lambda r:type(r).__name__)
    cuts=ancestry(events)
    records=group(chain.from_iterable(events[k] for k in 'SEJHQI'),lambda r:r.batch)
    for b in sorted(events['B'],key=lambda b:b.batch):
        yield Probe(b,records[b.batch],cuts)


def restored_after_instant(p,r,slot,late):
    """Interrupt at the unmeasured boundary. No conjecture about its duration."""
    need(r.frontier is not None and slot>=0,'no unseen slot')
    # A newly assigned unknown cannot displace a higher interruption already
    # in flight. Disallow skipping any uncertain priority to reach this branch.
    need(slot<p.stop and slot<min(p.jobs),'higher priority outcome unresolved')
    need(slot==p.unseen-1,'not next unseen slot')
    active=[i for i in r.launches if i not in late]
    need(all(r.launches[i][0]<=r.frontier for i in active),'urgent claim after frontier')
    need(set(p.signals)<=set(active),'hidden interruption')
    selected=max([slot,*p.signals])
    earlier=disposition(p.b,p.slots,p.jobs,selected,[*active,slot])
    need(earlier[:3]==p.expected[:3],'new slot changes stop or return')
    need(earlier.restored==(slot,*(i for i in p.expected.restored if i in active)),
         'wrong restoration after early close')
    return earlier


def readers(p,omitted):
    # refine_ground compares equality to the same absolute timestamp before
    # cloning the selected source and resampling. Compare every paired result
    # conservatively since pair traversal order was not exported.
    if not p.must_refine:
        return 0,0,0
    paired=[i for i in omitted if p.slots[i].paired]
    at=f(p.b.start)+f(p.e.value)
    changed=sum((f(p.slots[i].onset)==at)!=(f(p.jobs[i].onset)==at) for i in paired)
    return len(paired),changed,sum(p.dur[i] for i in paired)
