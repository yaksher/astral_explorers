"""Offline validation of the benign game-only editor variant and visual sidecar fragments."""
import argparse
from pathlib import Path
import subprocess
import tomllib

ROOT=Path(__file__).resolve().parents[2]
ART=ROOT/'content'/'art'
EXPECTED_ART={
    600:'26-marco',601:'27-voyager-bus',602:'28-friendship7',603:'29-columbia',
    604:'30-eagle-cabin',605:'40-dove-cockpit',606:'40-dove-cabin',607:'40-atr-cockpit',608:'40-atr-cabin',
}
COMMON={'name','code','label','title','kind','category','profile','height','width','dry','impact'}
BALANCE=('profile','height','width','dry','impact')


def read(path):
    with path.open('rb') as f:return tomllib.load(f)['parts']


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--art-tree',help='Optional existing Git tree with the artwork, if it is not checked out locally')
    parser.add_argument('--integrated',action='store_true',help='Require identical entries already inserted into the stock manifest')
    args=parser.parse_args()
    with (ROOT/'content'/'parts.toml').open('rb') as f: manifest=tomllib.load(f)
    stock=manifest['parts']+manifest.get('test_parts',[]);parts=read(ART/'gameplay-editor-parts.toml');visual=read(ART/'gameplay-editor-map.toml')
    def code(p):return ord(p['code']) if isinstance(p['code'],str) else p['code']
    stock_by_code={code(p):p for p in stock};stock_by_name={p['name']:p for p in stock}
    assert len(stock_by_code)==len(stock_by_name)==len(stock),'duplicate stock entry'
    assert len(parts)==len(visual)==len(EXPECTED_ART)==9
    assert {p['code'] for p in parts}=={p['code'] for p in visual}==set(EXPECTED_ART)
    assert len({p['name'] for p in parts})==len(parts)
    templates={n:stock_by_name[n] for n in ('Battery','Cabin')}
    for p in parts:
        c=p['code']; cabin=c>=602; template=templates['Cabin' if cabin else 'Battery']
        assert set(p)==COMMON|({'crew','cabin'} if cabin else set()),p['name']
        assert p['profile']=={'shape':'module'} and p['category']=='utility'
        assert all(p[k]==template[k] for k in BALANCE),p['name']
        assert p['name'].isascii() and p['name'][0].isupper() and p['name'].isalnum()
        assert all(isinstance(p[k],str) and p[k] for k in ('label','title','kind'))
        if cabin:assert p['crew']==template['crew'] and p['cabin'] is True
        # The generic Part::command rule requires probe or crew without cabin.
        assert not p.get('probe',False) and not (p.get('crew',0)>0 and not p.get('cabin',False))
        if args.integrated:assert stock_by_code[c]==p==stock_by_name[p['name']]
        else:assert c not in stock_by_code and p['name'] not in stock_by_name
    for v in visual:
        assert set(v)=={'code','model'} and v['model']==f"catalogue/{EXPECTED_ART[v['code']]}/model.aem"
        path=ART/v['model'];texture=path.with_name('1.rgba')
        if args.art_tree:
            for item in (path,texture):
                object_path=f'{args.art_tree}:{item.relative_to(ROOT)}'
                size=int(subprocess.check_output(['git','cat-file','-s',object_path],cwd=ROOT,text=True))
                assert size==512*512*4 if item==texture else size>16,object_path
        else:assert path.is_file() and texture.is_file() and texture.stat().st_size==512*512*4
    print('Nine unique benign generic game variants and visual mappings verified; no new command, propulsion or control fields.')

if __name__=='__main__':main()
