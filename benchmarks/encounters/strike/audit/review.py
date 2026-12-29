"""Reduce the frozen pose, motion and terrain snapshots on the accepted clock."""
import argparse
import subprocess
from collections import Counter, defaultdict
from itertools import groupby
from math import dist, hypot
from pathlib import Path

from controls import HS, digest, records
from audit import emit, evaluate, require
from bounds import ANCHORS, cover, deadline
from capture import Piece, bed, number, solid, vector
from geometry import add, cross, dot, sub

PART = {'1-Whole': 800., '2-Whole': 250., '2-Fore': 125., '2-Aft': 125.}
LEGACY = {(r['case'], r['file']): r['sha256']
          for r in records(HS / 'checks/baseline/inputs.csv') if r['case'].startswith('ground-')}
NOMINAL = {k[0] for k in LEGACY}
POSE = 'part source_id owner index mass x y z ax ay az length radius top'.split()


def identity(batch):
    seen, owners, counts = {}, defaultdict(float), Counter()
    keys = set()
    for p, f, _ in batch:
        part = p['part']
        key = p['owner'], p['index']
        require(key not in keys and p['source_id'] == part.split('-')[0], 'ambiguous part identity')
        keys.add(key)
        require(number(p['mass']) == PART[part], 'wrong dry mass')
        if part in seen:
            require(seen[part] == p['owner'], 'multiple owners')
        else:
            owners[p['owner']] += PART[part]
            seen[part] = p['owner']
        counts[part] += 1
    require(all(n == (2 if k == '1-Whole' else 1) for k, n in counts.items()), 'missing shape')
    require(all(number(f['mass']) == owners[p['owner']] for p, f, _ in batch), 'incomplete body')
    if batch[0][0]['scope'] == 'world':
        require(sum(owners.values()) == 1050. and '1-Whole' in seen, 'unaccounted material')
    return keys


def sample_id(p):
    return tuple(p[k] for k in ('step','owner','index'))


def series(folder, grid):
    values = iter(records(grid))
    for p, f in zip(records(folder/'path.csv'), records(folder/'frames.csv'), strict=True):
        require(sample_id(p) == sample_id(f) and p['stage'] == f['stage'] and
                p['end_s'] == f['time_s'], 'frame mismatch')
        if p['stage'] == 'target' or p['scope'] == 'free':
            continue
        require(f['high'] in ('true','false') and f['frozen'] in ('true','false'), 'bad selector')
        require(f['selected'] == f['substrate' if f['high']=='true' else 'full'], 'wrong bed')
        sites = {}
        for k in sorted({f[key] for key in ('full','selected','v1','substrate')}, key=int):
            site = next(values)
            require(sample_id(site) == sample_id(p) and k == site['bed'], 'missing grid')
            sites[k] = site
        require(abs(number(sites[f['v1']]['legacy_m']) - number(p['terrain_gap_m'])) < 1e-7,
                'legacy ray disagrees')
        yield p, f, sites
    require(next(values, None) is None, 'extra grid records')


def velocity_error(p, f, origin, omega):
    here = add(origin, vector(p))
    arm = sub(here, vector(f))
    turn = add(vector(f, 'w'), vector(f, 'turn_'))
    v = add(vector(f, 'v'), add(cross(turn, arm), vector(f,'drift_')))
    return dist(vector(p,'v'), sub(v, cross((0., 0., -omega), here)))


def same_pose(before, after):
    old = {sample_id(p)[1:]: p for p, _, _ in before}
    new = {sample_id(p)[1:]: p for p, _, _ in after}
    require(set(old) == set(new), 'material changed during edit')
    for key, p in old.items():
        require(all(p[c] == new[key][c] for c in [*POSE,'end_s']), 'moving edit comparison')


def independent_site(row, shape):
    # Independently check that the retained minimum is on this finite frustum.
    displacement = sub(vector(row), shape.center)
    z = dot(displacement, shape.axis)
    r = hypot(*cross(displacement, shape.axis))
    t = .5 + z/shape.length
    radius = shape.base + t*(shape.top-shape.base)
    require(-1e-8 < t < 1+1e-8 and r <= radius + 1e-8 and
            min(abs(z-shape.length/2), abs(z+shape.length/2), abs(r-radius)) < 1e-8,
            'off-solid witness')


def manifest_for(path):
    # rays.csv is an optional, derived diagnostic produced after capture.
    # The independent geometry does not depend on the other sampling grid.
    manifest = []
    for file in sorted(path.rglob('*')):
        if file.suffix in ('.csv', '.bin') and file.name != 'rays.csv':
            name = str(file.relative_to(path))
            h = digest(file)
            manifest.append((name, h))
    names = {name for name, _ in manifest}
    required = {'path.csv','frame.csv','frames.csv','events.csv','pairs.csv','ticks.csv'}
    require(required <= names, 'missing observer export')
    for record in records(path/'ticks.csv'):
        require(f"tick-{record['tick']}.bin" in names, 'missing tick state')
    return manifest


def frozen(path, reader, grid, stock, pin):
    manifest = manifest_for(path)
    if stock:
        for name, h in manifest:
            require(h == LEGACY.get((path.name,name),h), f'changed stock file {path/name}')
        require({name for case,name in LEGACY if case==path.name} <= {k for k,h in manifest},
                'missing stock file')
    if grid.exists():
        require(pin and sorted(manifest+[('grid',digest(grid))]) == sorted(pin),
                'existing grid must match a complete pinned case')
    else:
        with grid.open('xb') as out:
            subprocess.run([reader, path], stdout=out, check=True, timeout=600)
    return manifest + [('grid',digest(grid))]


def reduce(folder, reader, grid, label, stock):
    summary, timeline, _ = evaluate(folder)
    require(not any(summary[k] for k in ('stalls', 'limited', 'mass_error_kg','changed_sources')),
            f'{label}: progress or identity')
    require(summary['max_support_error_m'] < 1e-6, 'patch witness disagrees')
    info, = records(folder/'frame.csv')
    origin = vector(info, 'origin_')
    omega = float(subprocess.check_output([reader, folder, 'omega'], timeout=5))
    goals = {i: summary['free_hi_s'] + i / 60 for i in (1, 2) if 'free_hi_s' in summary}
    previous, pre = {}, None
    intervals, expected = defaultdict(dict), {}
    milestones, minima, anchors, edits = [], {}, [], []
    counts = Counter()
    peak_speed_error = 0.
    focus = ANCHORS.get(label, {}) if stock else {}
    for step, group in groupby(series(folder, grid), lambda item: item[0]['step']):
        batch = list(group)
        keys = identity(batch)
        first = batch[0][0]
        t, stage = number(first['end_s']), first['stage']
        if stage == 'edit':
            require(pre is not None and pre[0][0]['stage'] == 'accepted', 'missing pre-edit world')
            same_pose(pre, batch)
            old = {sample_id(p)[1:]:(p,f,sites) for p, f, sites in pre}
        if first['scope'] == 'world':
            previous = {k:v for k,v in previous.items() if k in keys}
            for i, goal in goals.items():
                if t < goal:
                    expected[i] = keys
        for p, f, sites in batch:
            key = (p['owner'], p['index'])
            counts['poses'] += 1
            counts['views'] += len(sites)
            counts['different'] += f['full'] != f['substrate']
            counts['frozen'] += f['frozen'] == 'true'
            peak_speed_error = max(peak_speed_error, velocity_error(p, f, origin, omega))
            for i, goal in goals.items():
                if key in previous and float(previous[key][0]['end_s']) < goal <= t:
                    intervals[i][key] = (previous[key], (p, f))
            previous[key] = p, f
            geom = solid(p)
            for site in sites.values():
                independent_site(site, geom)
            patch = bed(Piece.parse(p))[0]
            r = dict(case=label, step=step, time_s=t, stage=stage, owner=p['owner'],
                     part=p['part'], index=p['index'], frozen=f['frozen'], selected=f['selected'],
                     full=f['full'], substrate=f['substrate'], patch_m=patch,
                     legacy_m=number(sites[f['v1']]['legacy_m']))
            for k in ('selected', 'full', 'substrate'):
                r[k+'_m'] = number(sites[f[k]]['grid_m'])
            full = sites[f['full']]
            r.update({k:full[k] for k in ('kind','ring','i','x','y','z')})
            for k in ('selected_m','full_m','substrate_m','patch_m'):
                if k not in minima or r[k] < minima[k][k]:
                    minima[k] = r
            if stage == 'edit':
                old_p, old_f, old_sites = old[key]
                prior = number(old_sites[old_f['full']]['grid_m'])
                edits.append(dict(case=label, before=old_p['step'], after=step, time_s=t, owner=p['owner'],
                                  part=p['part'], index=p['index'], old_bed=old_f['full'], new_bed=f['full'],
                                  old_grid_m=prior, new_grid_m=r['full_m'],
                                  old_patch_m=bed(Piece.parse(old_p))[0], new_patch_m=patch))
            anchor = tuple(map(int, sample_id(p)))
            if anchor in focus:
                milestones.append(r)
                anchors.append(dict(step=step, owner=p['owner'], part=p['part'], index=p['index'],
                                    time_s=t, bed=f['full'], reach_m=0., threshold_m=focus[anchor],
                                    shape=geom))
        if first['scope'] == 'world':
            pre = batch
    require(len(anchors) == len(focus), 'lost incident sample')
    require(peak_speed_error < .0001, f'velocity mismatch {peak_speed_error}')
    for name, row in minima.items():
        if row not in milestones:
            milestones.append(row)
    limits = []
    for tick, goal in goals.items():
        if set(intervals[tick]) != expected[tick]:
            limits.append(dict(tick=tick,deadline_s=goal,status='missing body'))
            continue
        try:
            limits.extend(deadline(intervals[tick], goal, tick, origin, omega))
        except ValueError as err:
            limits.append(dict(tick=tick,deadline_s=goal,status=str(err)))
    cover(reader, folder, anchors + [r for r in limits if 'shape' in r])
    for r in limits:
        if 'status' not in r:
            r['status'] = ('conditional' if r['lower_m'] is not None and
                           (r['pair_floor_m'] is None or r['pair_floor_m'] > 0) else 'open')
    result = dict(case=label, **counts, max_speed_error_mps=peak_speed_error,
                  **{k:row[k] for k,row in minima.items()})
    for field in ('ticks','truncated','reached_s','free_lo_s','free_hi_s','response_s','logged_speed',
                  'logged_closing','first_check','clear_floor_m','max_support_error_m','min_radial_m',
                  'released_hi_m','precut_hi_m','ambiguous_cuts','mass_error_kg','diagnostic_count'):
        result[field] = summary.get(field)
    result['edits'] = len({r['after'] for r in edits})
    return dict(summary=[result], witnesses=milestones, changes=edits,
                cells=[dict(case=label,**r) for r in anchors],
                recovery=[dict(case=label,**r) for r in limits])


def run(args):
    directory = args.output
    directory.mkdir(parents=True,exist_ok=True)
    reports = defaultdict(list)
    src = {p.parent.name if args.extras else p.name:p for p in
           sorted(args.raw.glob('*/ground-*' if args.extras else 'ground-*')) if p.is_dir()}
    require(src and (not args.stock or set(src)==NOMINAL),'incomplete roster')
    pins = defaultdict(list)
    if args.verify:
        for row in records(args.verify):
            pins[row['case']].append((row['file'],row['sha256']))
        require(set(pins) == set(src), 'wrong input set')
    for label, path in src.items():
        print(label, flush=True)
        grid = directory / (label+'.csv')
        files = frozen(path, args.reader, grid, args.stock, pins[label])
        if args.verify:
            require(sorted(files) == sorted(pins[label]), f'changed inputs for {label}')
        reports['inputs'].extend(dict(case=label, file=name, sha256=h) for name,h in files)
        for k, values in reduce(path, args.reader, grid, label, args.stock).items():
            reports[k].extend(values)
    (directory/'reports').mkdir(exist_ok=True)
    for k, values in reports.items():
        if values:
            emit(directory/'reports'/(k+'.csv'), values)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('reader', type=Path)
    parser.add_argument('raw',type=Path)
    parser.add_argument('output',type=Path)
    parser.add_argument('--stock',action='store_true')
    parser.add_argument('--extras',action='store_true')
    parser.add_argument('--verify',type=Path,help='require exact input and grid digests for every path')
    run(parser.parse_args())
