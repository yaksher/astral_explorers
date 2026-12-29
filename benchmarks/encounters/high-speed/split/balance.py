"""Reduce a diagnostic only after confirming an exact match to its plain run."""
from csv import writer
from pathlib import Path
from math import dist, fsum, hypot
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / 'pair'))
from report import records, groups, metrics

CASES = ['pair-'+s for s in ['head','bulk','opposed','warp','preset','slow']]


def xyz(row, prefix):
    return [float(row[prefix+k]) for k in 'xyz']


def angular(bodies):
    # Angular momentum in fixed Earth axes at the initial pilot COM.
    return [fsum(float(r['l'+i]) + float(r['mass']) *
            (float(r[j])*float(r['v'+k]) - float(r[k])*float(r['v'+j]))
            for r in bodies) for i,j,k in ['xyz','yzx','zxy']]


def check(arm, root, tables):
    for case in CASES:
        d = root / case
        frames = list(groups(records(d/'bodies.csv')))
        stores = list(groups(records(d/'storage.csv')))
        points = list(groups(records(d/'path.csv')))
        assert len(frames)==len(stores)==len(points)
        releases = iter([r.split('DRAIN,')[1].split(',') for r in (d/'run.log').read_text().splitlines() if 'DRAIN,' in r])
        part = [{(r['owner'],r['slot']):r['source_id'] for r in group} for group in points]
        for i in range(1,len(frames)):
            body, energy = frames[i], stores[i]
            old, prev = frames[i-1], stores[i-1]
            time = float(body[0]['time_s'])
            stage = body[0]['stage']
            if stage not in ('accepted','drained') or stage=='accepted' and len(body)==len(old):
                continue
            assert time==float(old[0]['time_s'])
            before, after = metrics(old), metrics(body)
            dp = [a-b for a,b in zip(before[1:4],after[1:4])]
            if stage=='accepted':
                assert old[0]['stage']=='advanced'
                assert abs(before[0]-after[0]) < 1e-7
                dv = fsum(float(r['vibrational_j']) for r in energy)-fsum(float(r['vibrational_j']) for r in prev)
                dk = after[4] - before[4]
                cuts = float(energy[0]['cuts_j'])-float(prev[0]['cuts_j'])
                de = fsum(float(r['elastic_j']) for r in energy)-fsum(float(r['elastic_j']) for r in prev)
                # A single rigid fragment has no frame for the rest
                # of its possible excitation. Keep this budget separate
                # from the mechanical energy carried by the cut pieces.
                incoming, outgoing = (fsum(float(r['pending_j']) for r in rows)
                                      for rows in (prev, energy))
                assert outgoing <= incoming + 1e-4
                tables['cuts']([arm,case,i,time,len(old),len(body),hypot(*dp),dist(angular(old),angular(body)),
                                dk,dv,dk+dv,cuts,de,de+cuts,incoming,outgoing,incoming-outgoing])
            else:
                assert old[0]['stage']=='sudden' and frames[i+1][0]['stage']=='burst'
                when,owner,slot,*data = next(releases)
                assert time==float(when)
                out = fsum(map(float,data[3:]))
                assert abs(before[0]-after[0]-out) < 1e-7
                src = part[i][(owner,slot)]
                a,b = old[int(owner)],body[int(owner)]
                e = stores[i+1][0]
                released,kick,work,heat = [float(e[k])-float(energy[0][k]) for k in
                                      ('released_j','blast_k_j','blast_structure_j','heat_j')]
                gas = [out*float(v) for v in data[:3]]
                impulse = dist(metrics(frames[i+1])[1:4],after[1:4])
                tables['bursts']([arm,case,i,time,src,owner,slot,out,a['mass'],b['mass'],*xyz(a,'v'),*xyz(b,'v'),
                                  *data[:3],*dp,dist(dp,gas),impulse,released,kick,work,heat,released-kick-work-heat])
        assert next(releases,None) is None
        seen = {}
        for r in records(d/'material.csv'):
            i = int(r['sample'])
            owner = r['owner']
            source = part[i][owner,r['child']]
            key = (i,owner,r['offset_s'])
            if key not in seen:
                seen[key] = r
            if r['damage1']=='1' or r['id']=='1' and owner in ('0','1') or source in ('0-5-9','0-5-10'):
                tables['seams']([arm,case,source,*r.values()])
        for i,energy in enumerate(stores):
            if energy[0]['stage']!='advanced':
                continue
            for owner,s in enumerate(energy):
                r = seen.get((i,str(owner),'0'))
                if r:
                    # A simultaneous impulse can top up the pulse after
                    # the advance. Use that epoch's first pre-response view.
                    j = i
                    while j and stores[j-1][0]['time_s']==s['time_s']:
                        j -= 1
                    s = stores[j][owner]
                    left = float(r['initial_j'])-sum(float(s[k]) for k in ('work_j','loss_j','pending_j'))
                    tables['pulse']([arm,case,i,j,s['time_s'],owner,r['initial_j'],s['work_j'],s['loss_j'],s['pending_j'],left])


def reduce(dest, *data):
    dest.mkdir(parents=True,exist_ok=True)
    files, tables = [], {}
    def file(name,header):
        f = (dest/(name+'.csv')).open('w')
        files.append(f)
        w = writer(f,lineterminator='\n')
        w.writerow(header.split())
        tables[name] = w.writerow

    file('cuts','arm case sample time_s old_bodies new_bodies dp_ns dl_nms d_bulk_j d_vibrational_j dK_j cut_j d_elastic_j elastic_residual_j budget_in_j budget_out_j retired_j')
    file('bursts','arm case sample time_s source owner slot out_kg old_kg new_kg vx0 vy0 vz0 vx1 vy1 vz1 ux uy uz px_out py_out pz_out dp_ns blast_ns release_j blast_k_j blast_structural_j heat_j sink_j')
    file('pulse','arm case sample pre_response time_s owner initial_j work_j loss_j pending_j residual_j')
    file('seams','arm case source '+' '.join(next(records(data[0]/'pair-head/material.csv'))))
    for arm,source in zip(['stock','split','fine'],data):
        check(arm,source,tables)
    for f in files:
        f.close()


if __name__=='__main__':
    reduce(*map(Path,sys.argv[1:]))
