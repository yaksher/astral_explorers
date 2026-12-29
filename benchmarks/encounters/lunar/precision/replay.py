"""Collect the frozen cold tiers first, then perform independent checks."""
import os
import shutil

from audit import independent
from detect import Search, TIERS
from field import HERE, LOCAL, src
from model import Moon

import run as control
from planes import controls

old,ref = control.old,control.ref


def main():
    if not __debug__:
        raise RuntimeError('requires assertions')
    a = ref.arguments()
    if shutil.disk_usage('.').free<1100*2**20:
        raise RuntimeError('space guard')
    for manifest in [LOCAL/'inputs.sha256',HERE/'inputs.sha256']:
        for line in manifest.read_text().splitlines():
            sha,file = line.split()
            assert ref.digest(src.ROOT/file)==sha
    a.out.mkdir(parents=True)
    for key in ('HOME','TMPDIR','XDG_DATA_HOME','XDG_CONFIG_HOME'):
        path = a.out/key
        path.mkdir()
        os.environ[key] = str(path)
    inputs = ref.authenticate(a.audit,a.bed,a.lunar,a.out)
    reverse = os.getenv('REVERSE_SOLIDS')=='1'
    results,checks = [],[]
    for name,(poses,_) in inputs.items():
        folder = a.bed/'prior'/name
        frame = ref.check.rows(folder/'frame.csv')[0]
        reader = ref.Counted(a.audit/'sample',folder,ref.vec(frame,'origin_'))
        try:
            base = ref.Coast(reader,poses[0])
            ref.launch(name,base,poses)
            for label,c,phase in old.variants(base,name):
                tilt = int(label.endswith('-plus'))-int(label.endswith('-minus'))
                def make(rev):
                    return Moon(poses[0],frame,reader.omega,tilt,label.endswith('-away'),rev,phase)
                recorded = []
                for budget in TIERS:
                    m = make(reverse)
                    search = Search(m,budget)
                    row = search.run()
                    assert row['total']<=budget
                    noise,sites = m.field.counts
                    row.update(setup_hashes=m.hashes,K=m.k.mid(),across=m.across.mid(),
                               noise_cells=noise,site_hashes=sites,point_hashes=8*noise+sites,
                               unique_arms=len(m.sites),angles=len(m.angles),epochs=len(m.transforms))
                    recorded.append((budget,search,row))
                    print(label,budget,row['status'],row['reason'],row['total'],row['prefix_ns'],
                          row['upper_ns'],row['span_ns'],flush=True)
                held, = [r for r in ref.check.rows(LOCAL/'comparison.csv') if r['case']==label]
                for budget,search,row in recorded:
                    previous, = [r for r in ref.check.rows(LOCAL/'results.csv')
                                 if r['case']==label and int(r['budget'])==budget]
                    results.append(dict(case=label,budget=budget,**row,
                                        previous_status=previous['status'],previous_total=previous['total'],
                                        previous_span_us=previous['span_us']))
                    if search.lo or search.upper[1]:
                        audit = independent(make(not reverse),search,label,held,c)
                        if row['status']=='bracket':
                            assert audit['time_gate'] and audit['space_gate']
                        checks.append(dict(budget=budget,**audit))
        finally:
            reader.close()
    old.write(a.out,'planes',list(controls(next(iter(inputs.values()))[0][0],reverse)))
    old.write(a.out,'results',results)
    old.write(a.out,'audit',checks)
    for key in ('identity','placement','compare'):
        old.write(a.out,key,ref.OUT[key])
        assert (a.out/(key+'.csv')).read_bytes()==(old.CROSS/(key+'.csv')).read_bytes()


if __name__=='__main__':
    main()
