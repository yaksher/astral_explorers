from capture import *

print('root,path,bytes,sha256')
def item(name,base,path):
    print(name,path.relative_to(base),path.stat().st_size,digest(path),sep=',')

for p in [c/'train.profdata', c/'source/content/parts.toml',
          *(c/'source/benchmarks/mission'/f'{name}.kmr' for name in ('impact','lune'))]:
    item('confirm',c,p)
for arm in arms:
    args = (root/'helper'/arm/'neutral.args').read_text().splitlines()
    game, = [Path(s.split('=',1)[1]) for s in args if s.startswith('astral_explorers=')]
    for p in [app(arm),game]:
        item('confirm',c,p)
for p in sorted((root/'helper').rglob('*')):
    if p.is_file():
        item('desktop',root,p)
