"""Retain the key geometric observations without the full production exports."""
import argparse
from collections import defaultdict
from itertools import groupby
from pathlib import Path

from audit import emit, require
from capture import Piece, bed, records
from geometry import gap_bounds
from oracle import depth


def extract(summary,path):
    wanted = defaultdict(dict)
    for label in ('seam','precut','released','patch'):
        if float(summary.get(label+'_lo_m') or 0)>0:
            wanted[summary[label+'_sample']][label] = summary[label+'_witness'].split()
    if summary['near_sample']:
        wanted[summary['near_sample']]['near'] = summary['near_ids'].split()
    ground = path.name.startswith('ground-')
    fields = ('case step sample stage start_s end_s owner part index source_id '
              'shape x y z ax ay az radius top length ux uy uz wx wy wz').split()
    if ground:
        fields.extend('gx gy gz sx sy sz nx ny nz body_radius_m'.split())
    key = 'step' if ground else 'sample'
    for k,group in groupby(records(path/'path.csv'),key=lambda p:p[key]):
        if k not in wanted:
            continue
        pieces = {p.label:p.row for p in map(Piece.parse,group)}
        for label,ids in wanted.pop(k).items():
            for name in ids:
                yield dict(kind=label,**{f:pieces[name].get(f,'') for f in fields})
        if not wanted:
            break
    require(not wanted,'missing evidence')


def verify(report):
    cases = {r['case']:r for r in records(report/'summary.csv')}
    seen = set()
    for key,group in groupby(records(report/'witnesses.csv'),key=lambda p:(p['case'],p['kind'])):
        name,label = key
        require(key not in seen,'duplicate witness group')
        seen.add(key)
        row = cases[name]
        pieces = list(map(Piece.parse,group))
        k = 'step' if name.startswith('ground-') else 'sample'
        require(all(p.row[k]==row[label+'_sample'] for p in pieces),'sample ID changed')
        if len(pieces)==1 and name.startswith('ground-'):
            signed = bed(pieces[0])[0]
            interval = signed,signed
        else:
            a,b = pieces
            if label in ('seam','precut'):
                require(a.owner==b.owner,'already separated')
            elif label=='released':
                require(a.owner!=b.owner,'joint still intact')
            interval = gap_bounds(a.shape,b.shape,precision=1e-7,budget=2048)
        if label=='near':
            require(interval[0]<=float(row['gap_hi_m'])+1e-8 and
                    interval[1]>=float(row['gap_lo_m'])-1e-8,'onset geometry changed')
        else:
            lower,upper = depth(interval)
            require(lower>=float(row[label+'_lo_m'])-2e-6 and
                    upper<=float(row[label+'_hi_m'])+2e-6,'peak witness changed')
    expected = {(name,label) for name,row in cases.items()
                for label in ('near','seam','precut','released','patch')
                if (row['near_sample'] if label=='near' else float(row.get(label+'_lo_m') or 0)>0)}
    require(seen==expected,'incomplete witness set')
    print(f"{len(seen)} geometric witnesses checked across {len(cases)} cases")


if __name__=='__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('report',type=Path)
    parser.add_argument('inputs',nargs='*',type=Path)
    options = parser.parse_args()
    if options.inputs:
        paths = {path.name:path for path in options.inputs}
        evidence = [entry for row in records(options.report/'summary.csv')
                    for entry in extract(row,paths[row['case']])]
        emit(options.report/'witnesses.csv',evidence)
    verify(options.report)
