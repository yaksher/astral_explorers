#!/usr/bin/env python3
"""Source-only checks for the inert decorative gameplay integration fragments.

This script does not modify manifests or load any runtime vehicle code.
"""
import argparse
import math
from pathlib import Path, PurePosixPath
import re
import struct
import tomllib

HERE = Path(__file__).resolve().parent
CODES = set(range(640,652))
REQUIRED = {'name','code','category','profile','width','height','dry','impact','label','title','kind'}
FIXTURE = {'width':1,'height':1,'dry':1,'impact':1000}
OWN_STOCK = {403:'SII'}


def records(path, allow_test=False):
    value = tomllib.loads(path.read_text())
    expected={'parts','test_parts'} if allow_test else {'parts'}
    if not {'parts'} <= set(value) <= expected or not isinstance(value['parts'],list):
        raise ValueError(f'{path}: unexpected top-level data')
    return value


def code_number(code):
    if isinstance(code,str) and len(code)==1 and code.isascii():
        return ord(code)
    if type(code) is int and 0<=code<=65535:
        return code
    raise ValueError('invalid save code')


def check_parts(stock, new):
    # Only code/name fields of existing records used for collision checks.
    old_codes={code_number(r['code']) for r in stock['parts']+stock.get('test_parts',[])}
    old_names={r['name'] for r in stock['parts']+stock.get('test_parts',[])}
    seen=set(); names=set()
    for r in new:
        if set(r)!=REQUIRED:
            raise ValueError('decorative record must contain only exact generic fields')
        code=code_number(r['code']); name=r['name']
        if code not in CODES or code in old_codes or code in seen:
            raise ValueError('out-of-scope or colliding decorative code')
        if name in old_names or name in names or not re.fullmatch(r'Decor[A-Za-z0-9_]+',name):
            raise ValueError('invalid or duplicate decorative name')
        if r['category']!='structural' or r['profile']!={'shape':'module'}:
            raise ValueError('expected inert generic structural module')
        if any(type(r[k]) not in (int,float) or not math.isfinite(r[k]) or r[k]!=v for k,v in FIXTURE.items()):
            raise ValueError('expected identical generic fixture placeholders')
        if not r['label'] or not r['title'].startswith('Decorative ') or r['kind']!='Decorative shell / inert':
            raise ValueError('decorative label/title/category missing')
        seen.add(code); names.add(name)
    if seen!=CODES:
        raise ValueError('incomplete decorative code roster')


def check_maps(stock,new,maps,art_root):
    code_records={code_number(r['code']):r for r in stock['parts']}
    expected={r['code'] for r in new}|set(OWN_STOCK); seen=set(); paths=set(); root=art_root.resolve()
    for r in maps:
        if set(r)!={'code','model'} or type(r['code']) is not int:
            raise ValueError('unexpected appearance record fields')
        code=r['code']; path=PurePosixPath(r['model'])
        if code not in expected or code in seen:
            raise ValueError('out-of-scope or duplicate appearance code')
        if code in OWN_STOCK:
            s=code_records[code]
            if s['name']!=OWN_STOCK[code] or any(s.get(k,0)!=0 for k in ('ejection_energy','beam_energy','burst_energy')):
                raise ValueError('existing preview eligibility guard rejected stock artwork')
        if len(path.parts)!=3 or path.parts[0]!='catalogue' or path.name!='model.aem' or not re.fullmatch(r'[0-9]{2}-[a-z0-9-]+',path.parts[1]):
            raise ValueError('expected catalogue artwork relative path')
        asset=root.joinpath(*path.parts).resolve()
        if not asset.is_relative_to(root) or asset in paths:
            raise ValueError('escaping or duplicate appearance path')
        raw=asset.read_bytes()
        if len(raw)<20:
            raise ValueError('truncated model')
        magic,n,ni,layers=struct.unpack_from('<4sIII',raw)
        if magic!=b'AEM1' or n==0 or ni==0 or ni%3 or layers!=1 or len(raw)!=16+36*n+4*ni+4 or struct.unpack_from('<I',raw,len(raw)-4)!=(1,):
            raise ValueError('unexpected artwork framing')
        rgba=asset.with_name('1.rgba').resolve()
        if not rgba.is_relative_to(root) or rgba.stat().st_size!=512*512*4:
            raise ValueError('missing or invalid artwork texture')
        seen.add(code); paths.add(asset)
    if seen!=expected:
        raise ValueError('missing appearance mapping')


def negative_checks(stock,new,maps,art_root):
    # Tiny in-memory schema test: collisions and model fields are rejected.
    cases=[([dict(new[0],model='anything')]+new[1:],maps),
           ([dict(new[0],code=new[1]['code'])]+new[1:],maps),
           (new,[dict(maps[0],model='../model.aem')]+maps[1:]),
           (new,[dict(maps[0],code=maps[1]['code'])]+maps[1:])]
    for rows,visuals in cases:
        try:
            check_parts(stock,rows);check_maps(stock,rows,visuals,art_root)
        except ValueError:
            continue
        raise ValueError('negative schema case accepted')


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--stock',type=Path,default=HERE.parent/'parts.toml')
    p.add_argument('--art-root',type=Path,default=HERE)
    args=p.parse_args()
    stock=records(args.stock,allow_test=True); new=records(HERE/'gameplay-terrain-parts.toml')['parts']; maps=records(HERE/'gameplay-terrain-map.toml')['parts']
    check_parts(stock,new);check_maps(stock,new,maps,args.art_root)
    # Source-only merged TOML parse; integration must still perform real loader tests.
    combined=tomllib.loads(args.stock.read_text()+'\n'+(HERE/'gameplay-terrain-parts.toml').read_text())
    if len(combined['parts'])!=len(stock['parts'])+len(new) or combined['parts'][:len(stock['parts'])]!=stock['parts'] or combined.get('test_parts')!=stock.get('test_parts'):
        raise ValueError('stock manifest records changed unexpectedly')
    negative_checks(stock,new,maps,args.art_root)
    print(f'{len(new)} unique inert module rows, {len(maps)} valid appearance-only paths (including unchanged 403 SII), four negative schema checks passed')

if __name__=='__main__': main()
