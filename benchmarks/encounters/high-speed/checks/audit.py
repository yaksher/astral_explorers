"""Untimed, read-only reduction of the natural-clock ground and pair captures."""
import argparse
import csv
from itertools import groupby
from math import hypot
from pathlib import Path

from capture import (Piece, Minimum, bed, clock, digest, frames, free_pass, clear_plane, opening_seam, orbital_clear, lunar_clear,
                     number, pair_minima, records, vector)
from geometry import dot, sub
from oracle import EPS_TIME, GROUND, PAIR, checkpoints, classify, timing


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def emit(path, data):
    columns = dict.fromkeys(k for row in data for k in row)
    with path.open('w',newline='') as out:
        writer = csv.DictWriter(out,fieldnames=columns,lineterminator='\n')
        writer.writeheader()
        writer.writerows(data)


def timeline(case, observations, onset, reached):
    by_time = {}
    for row in observations:
        if row['complete'] and row['stage']!='target':
            by_time[row['t']] = row
    epochs = sorted(by_time)
    for i,t,status,exact in checkpoints(onset,reached,by_time):
        row = dict(case=case,half_ticks=i,requested_s=t,status=status)
        before = max((s for s in epochs if s <= t+EPS_TIME),default=None)
        after = min((s for s in epochs if s >= t-EPS_TIME),default=None)
        for prefix,s in [('at',exact),('before',before),('after',after)]:
            if s is not None:
                sample = by_time[s]
                row[prefix+'_s'] = s
                row[prefix+'_sample'] = sample['k']
                row[prefix+'_upper_m'] = sample['max_hi']
        probes = [p for p in observations if p['stage']=='target'
                  and p['requested'] is not None and abs(p['requested']-t)<=EPS_TIME]
        if probes:
            row.update(probe_s=probes[0]['t'],probe_upper_m=probes[0]['max_hi'])
        yield row


def summarize(summary,observations,kind,normal=None):
    valid = [s for s in observations if kind in s and s['stage']!='target']
    if not valid:
        return None
    peak = max(valid,key=lambda s:s[kind][0])
    upper = max(valid,key=lambda s:s[kind][1])
    low = peak[kind][0]
    high = upper[kind][1]
    summary.update({kind+'_lo_m':low,kind+'_hi_m':high,
                    kind+'_grade':classify((low,high),normal),
                    kind+'_sample':peak['k'],kind+'_s':peak['t'],
                    kind+'_stage':peak['stage'],kind+'_witness':peak[kind][2],
                    kind+'_upper_sample':upper['k']})
    if kind=='seam':
        del summary['seam_grade']
    return peak


def record(row,group,minimum):
    if minimum.bounds() is None:
        return
    low,high = minimum.depth()
    row[group] = low,high,minimum.witness
    if group=='seam':
        return  # the intact joint is only diagnostic until severance
    row['max_hi'] = max(row['max_hi'],high)
    row['max_lo'] = max(row['max_lo'],low)


def transition(previous,pieces):
    """Retest stressed geometry *before* the part ownership changed."""
    old,earlier = previous
    owners = {}
    for p in pieces:
        owners.setdefault(p.row['part'],set()).add(p.owner)
    together = {}
    for p in earlier:
        together.setdefault(p.owner,[]).append(p)
    for group in together.values():
        if any(not owners.get(p.row['part']) for p in group):
            old['ambiguous_cut'] = True
            continue
        if len(set().union(*(owners[p.row['part']] for p in group))) <= 1:
            continue
        if abs(number(pieces[0].row['end_s'])-old['t'])>EPS_TIME:
            old['ambiguous_cut'] = True
            continue
        # Relabel the previous geometry by the new partition. An ambiguous
        # split source is logged separately, never assigned by proximity.
        if any(len(owners.get(p.row['part'],set()))!=1 for p in group):
            old['ambiguous_cut'] = True
            continue
        before = [Piece(p.row,p.shape,p.radius,p.source,next(iter(owners[p.row['part']])))
                  for p in group]
        test = pair_minima(before,{p.source:0 for p in before})['released']
        if test.bounds() and ('precut' not in old or test.depth()[1]>old['precut'][1]):
            record(old,'precut',test)


def evaluate(path):
    case = path.name
    ground = case.startswith('ground-')
    pubs = list(records(path/('ticks.csv' if ground else 'steps.csv')))
    reached = clock(pubs)
    require(all(p['case']==case for p in pubs), 'wrong publication case')
    summary = dict(case=case,reached_s=reached,ticks=len(pubs),
                   limited=sum(p['limited']=='true' for p in pubs),
                   truncated=sum(number(p['end_s'])<number(p['requested_s'])-EPS_TIME for p in pubs))
    events = list(records(path/'events.csv'))
    require(all(p['case']==case for p in events),'wrong event case')
    pushes = [e for e in events if e['stage']==('arrival' if ground else 'push')]
    first = pushes[0] if pushes else None
    if first:
        summary.update(response_s=number(first['time_s']),logged_speed=number(first['speed_mps']),
                       logged_closing=number(first['closing_mps']))
    observations = []
    previous = initial = last_pose = onset = None
    mass_error = witness_error = dry_error = 0.
    changed = set()
    if ground:
        stream = groupby(records(path/'path.csv'),key=lambda r:r['step'])
        requests = {e['step']:number(e['requested_s']) for e in events if e['stage']=='target'}
    else:
        stream = frames(path/'path.csv')
        bodies = frames(path/'bodies.csv')
        order = [e['sample'] for e in events if e['stage']!='push']
    free = {}
    last_t = -1
    for k,g in stream:
        rows = list(g)
        frame = rows[0]
        stage = frame['stage']
        t = number(frame['end_s'])
        require(all(r['case']==case and r['stage']==stage and r['end_s']==frame['end_s']
                    for r in rows),'inconsistent sample')
        if stage in ('free-lo','free-hi'):
            require(ground and stage not in free and all(r['scope']=='free' for r in rows),
                    'invalid free reference')
            free[stage] = (t,min(bed(Piece.parse(r))[0] for r in rows))
            continue
        if stage!='target':
            require(last_t-EPS_TIME<=t<=reached+EPS_TIME,'reversed or speculative epoch')
            last_t = t
        pieces = list(map(Piece.parse,rows))
        world = frame.get('scope','world')=='world'
        sample = dict(k=k,t=t,start=number(frame['start_s']),stage=stage,complete=world,max_hi=0.,max_lo=0.)
        if initial is None:
            require(stage=='initial','missing initial state')
            initial = {p.source:p.owner for p in pieces}
            require(len(initial)==len({(p.owner,p.row.get('slot',p.source)) for p in pieces}),
                    'ambiguous original source')
            summary.update(sources=len(initial),solids=len(pieces))
            last_pose = (t,pieces)
        if stage!='target':
            joint = opening_seam(pieces,ground)
            if joint is not None:
                record(sample,'seam',joint)
        if world:
            keys = {p.source for p in pieces}
            if keys != initial.keys():
                changed.update(keys ^ initial.keys())
                sample['complete'] = False
            if previous and stage!='target':
                transition(previous,pieces)
            results = pair_minima(pieces,initial,approach=not ground and onset is None)
            for group,target in results.items():
                record(sample,group,target)
            if stage!='target':
                previous = (sample,pieces)
        if ground:
            if not world and {p.source for p in pieces}==initial.keys():
                previous = sample,pieces
            surface = Minimum()
            if stage=='target':
                sample['requested'] = requests[k]
            if world:
                by_part = {(p.owner,p.row['part']):number(p.row['mass']) for p in pieces}
                mass_error = max(mass_error,abs(sum(by_part.values())-1050.))
            for p in pieces:
                signed,rim,witness = bed(p)
                witness_error = max(witness_error,abs(signed-number(p.row['gap_m'])),abs(witness-signed))
                surface.include(signed,signed,p.label)
            record(sample,'patch',surface)
            sample.update(terrain=min(number(p.row['terrain_gap_m']) for p in pieces),
                          revision=frame['revision'])
            near = surface
        else:
            j,body = next(bodies)
            require(k==j==order[len(observations)],'clock/body sample mismatch')
            require({b['owner'] for b in body}=={p.owner for p in pieces},'missing body')
            if case.endswith('-clear'):
                summary['min_Y_m'] = min(summary.get('min_Y_m',float('inf')),clear_plane(pieces))
                summary['spin'] = max(summary.get('spin',0.),*(hypot(*vector(b,'o')) for b in body))
            mass = sum(number(b['mass']) for b in body)
            slots = {(p.owner,p.row['slot']):p.row for p in pieces}
            dry = sum(number(r['dry']) for r in slots.values())
            fuel = sum(number(r['fuel']) for r in slots.values())
            if stage=='initial':
                dry0 = dry
                summary.update(dry_kg=dry0,initial_fuel_kg=fuel)
            dry_error = max(dry_error,abs(dry-dry0))
            mass_error = max(mass_error,abs(mass-dry-fuel))
            summary.update(final_fuel_kg=fuel,max_dry_change_kg=dry_error)
            near = results['external']
        if stage!='target' and onset is None:
            bounds = near.bounds()
            if bounds is not None and bounds[0] <= 1e-6 and bounds[1] <= 2e-5:
                onset = t
                summary.update(near_s=t,near_sample=k,gap_lo_m=bounds[0],gap_hi_m=bounds[1],
                               near_ids=near.witness)
                # Centre velocities, independent of solver impulse flags.
                contact = [p for p in pieces if p.label in near.witness.split()]
                if ground:
                    p, = contact
                    v = vector(p.row,'v')
                    summary.update(centre_speed=hypot(*v),centre_closing=-dot(v,vector(p.row,'n')))
                else:
                    a,b = contact
                    v = sub(vector(a.row,'v'),vector(b.row,'v'))
                    summary.update(centre_speed=hypot(*v))
            elif stage=='tick' and case=='pair-preset':
                last_pose = t,pieces
        observations.append(sample)
    require(initial is not None and abs(last_t-reached)<EPS_TIME,'missing final publication')
    require([number(p['end_s']) for p in pubs]==[s['t'] for s in observations if s['stage']=='tick'],
            'publication mismatch')
    if not ground:
        require(next(bodies,None) is None and len(observations)==len(order),'body count mismatch')
        base,pose = last_pose
        l,h,w = free_pass(pose,reached-base)
        summary.update(free_base_s=base,free_lo_s=None if l is None else base+l,
                       free_hi_s=None if h is None else base+h,free_pair=' '.join(w[:2]) if w else None)
        if case.endswith('-clear'):
            require(summary['spin']<1e-10,'unexpected spin')
            summary.update(clear_floor_m=orbital_clear(pose,reached))
        if w and first:
            summary.update(free_grade=timing(number(first['time_s']),base+l,base+h,w[2]))
    else:
        if case=='ground-clear':
            summary.update(clear_floor_m=lunar_clear(path/'path.csv'))
        if free:
            l,g0 = free['free-lo']
            h,g1 = free['free-hi']
            require(l<h and g0>0 and g1<=0,'reference does not straddle zero')
            summary.update(free_lo_s=l,free_hi_s=h,free_start_gap=g0,free_end_gap=g1,
                           free_grade=timing(number(first['time_s']),l,h,number(first['speed_mps'])))
        summary.update(max_support_error_m=witness_error)
        radial = min((s for s in observations if s['stage']!='target'),key=lambda r:r['terrain'])
        summary.update(min_radial_m=radial['terrain'],radial_sample=radial['k'])
    summary.update(samples=len(observations),mass_error_kg=mass_error,
                   changed_sources=' '.join(sorted(changed)),
                   ambiguous_cuts=sum(s.get('ambiguous_cut',False) for s in observations))
    slow = case.endswith(('slow','landing'))
    for group in ('patch','external','released','precut','seam','unknown'):
        normal = GROUND if group=='patch' else PAIR
        summarize(summary,observations,group,normal if slow else None)
    actual = [s for s in observations if s['stage']!='target']
    outside = [s for s in actual if any(s[key][0] > (GROUND if key=='patch' else PAIR)
                                       for key in ('patch','external','released','precut') if key in s)]
    if outside:
        summary.update(last_outside_s=outside[-1]['t'])
    summary.update(publication_peak_hi_m=max(s['max_hi'] for s in actual if s['stage']=='tick'),
                   peak_lo_m=max(s['max_lo'] for s in actual),peak_hi_m=max(s['max_hi'] for s in actual))
    miss = case.endswith('-clear')
    if miss:
        hit_check = ('spurious' if pushes or onset is not None else
                     'clear' if summary.get('clear_floor_m',0)>0 else 'unknown')
    elif first is None:
        hit_check = 'missed' if summary.get('free_hi_s',reached+1)<=reached else 'unknown'
    elif onset is None or abs(onset-number(first['time_s']))>EPS_TIME:
        hit_check = 'unconfirmed'
    else:
        hit_check = summary.get('free_grade','unknown')
    summary.update(first_check=hit_check,
                   stalls=sum(number(p['end_s'])<=number(p['start_s']) for p in pubs),
                   diagnostic_count=sum(s['stage']=='target' for s in observations),
                   max_accepted_dt_s=max(b['t']-a['t'] for a,b in zip(actual,actual[1:])))
    if changed or summary['limited'] or summary['stalls']:
        summary['coverage']='incomplete'
    elif miss and hit_check=='clear':
        summary['coverage']='conditional clear'
    else:
        summary['coverage']='sampled'
    targets = []
    for origin,t in [('free_hi',summary.get('free_hi_s')),('near',onset)]:
        for row in timeline(case,observations,t,reached):
            targets.append(dict(origin=origin,**row))
    return summary,targets,observations


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out',type=Path,required=True)
    parser.add_argument('cases',nargs='+',type=Path)
    opts = parser.parse_args()
    opts.out.mkdir(parents=True,exist_ok=True)
    summaries,targets,manifest = [],[],[]
    for path in sorted(opts.cases,key=lambda p:p.name):
        print(path.name,flush=True)
        summary,times,trace = evaluate(path)
        summaries.append(summary)
        targets.extend(times)
        emit(opts.out/(path.name+'.csv'),trace)
        for file in sorted(path.glob('*.csv')):
            manifest.append(dict(case=path.name,file=file.name,sha256=digest(file)))
    emit(opts.out/'summary.csv',summaries)
    emit(opts.out/'targets.csv',targets)
    emit(opts.out/'inputs.csv',manifest)


if __name__ == '__main__':
    main()
