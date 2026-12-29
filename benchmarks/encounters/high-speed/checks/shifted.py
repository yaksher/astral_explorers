"""Independent geometry for lead changes straddling two rupture thresholds."""
from argparse import ArgumentParser
from pathlib import Path

from audit import emit, evaluate, require
from capture import digest

LEADS = ('126.57','126.58','127.07','127.08','259.0')


def reduce(root, out):
    results = []
    for arm in ('stock','split','fine'):
        for lead in LEADS:
            case = 'pair-opposed' if lead=='259.0' else 'pair-head'
            folder = root/arm/lead/case
            print(arm,lead,case,flush=True)
            summary,targets,_ = evaluate(folder)
            require(summary['coverage']=='sampled' and not summary['changed_sources'] and
                    not summary['ambiguous_cuts'] and summary['max_dry_change_kg']<1e-6,
                    'lost body, time or partition')
            require(summary['first_check']=='within','onset mismatch')
            data = dict(arm=arm,lead_m=lead,**{k:summary.get(k) for k in (
                'case ticks samples free_lo_s free_hi_s response_s near_ids centre_speed '
                'seam_hi_m seam_s precut_lo_m precut_hi_m precut_s precut_sample precut_witness '
                'released_hi_m released_s peak_lo_m peak_hi_m last_outside_s final_fuel_kg').split()})
            for t in targets:
                if t['origin']=='free_hi' and t['half_ticks'] in (2,4):
                    prefix = 'tick'+str(t['half_ticks']//2)+'_'
                    data.update({prefix+k:t.get(k) for k in
                                 ('requested_s','status','before_s','before_upper_m','after_s','after_upper_m')})
            for name in ('path','steps','bodies','events','material'):
                data[name+'_sha256'] = digest(folder/(name+'.csv'))
            results.append(data)
    emit(out,results)


if __name__=='__main__':
    parser = ArgumentParser(description=__doc__)
    parser.add_argument('root',type=Path)
    parser.add_argument('output',type=Path)
    opts = parser.parse_args()
    reduce(opts.root,opts.output)
