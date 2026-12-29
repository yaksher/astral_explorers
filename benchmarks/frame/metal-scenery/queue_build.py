from pathlib import Path
import shutil
import subprocess

here=Path(__file__).resolve().parent
root=here.parents[2]
import sys
original = '--offsets' in sys.argv
out=root/'target/metal'/('offsets-queued' if original else 'queued')
out.mkdir(exist_ok=True)
if original:
    from offsets import lookup
    (out/'lookup.h').write_text('typedef struct { uint64_t sceneryRevision; size_t patchCount,treeCount,spriteCount; } Packet;\n'+lookup)
for name in ['landscape.rs','landscape/eclipse.rs','trees.rs']:
    dst=out/name
    dst.parent.mkdir(exist_ok=True)
    shutil.copyfile(root/'src'/name,dst)
shutil.copyfile(here/'sequence.rs',out/'sequence.rs')
target=root/'target/release'
rlibs=list(target.rglob('*.rlib'))
deps=[]
for folder in sorted({p.parent for p in rlibs+list(target.rglob('*.dylib'))}):
    deps.extend(['-L',f'dependency={folder}'])
lib,=[p for p in rlibs if p.name.startswith('libastral_explorers-')]
subprocess.run(['clang','-O3','-fobjc-arc','-Inative','-I',out,*(['-DORIGINAL_OFFSETS'] if original else []),'-c',here/'queued.m','-o',out/'queued.o'],cwd=root,check=True)
subprocess.run(['rustc','--edition=2024','-Copt-level=3','-Ccodegen-units=1','-Clto=thin',
                out/'sequence.rs',*(['--cfg','original_offsets'] if original else []),*deps,'--extern',f'astral_explorers={lib}',
                '-C',f'link-arg={out}/queued.o','-lframework=Metal','-lframework=Foundation',
                '-lobjc','-o',out/'test'],check=True)
