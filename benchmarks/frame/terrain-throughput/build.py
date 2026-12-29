"""Link the identical camera driver to both copies of the renderer."""
from locations import here, root, narrow, work
import shutil
import subprocess

target = root / 'target'
rlibs = list((target/'release').rglob('*.rlib'))
search = [arg for p in sorted({r.parent for r in rlibs} | {p.parent for p in (target/"release").rglob("*.dylib")}) for arg in ('-L',f'dependency={p}')]
deps = []
for crate in ('astral_explorers','rayon_core'):
    libs = [p for p in rlibs if p.name.startswith(f'lib{crate}-')]
    assert len(libs)==1, libs
    deps.extend(['--extern',f'{crate}={libs[0]}'])
for arm in (['trial'] if narrow else ['base','trial']):
    folder = work/arm
    folder.mkdir(exist_ok=True,parents=True)
    for name in ['landscape.rs','trees.rs','landscape/eclipse.rs','landscape/refill.rs']:
        if arm=='base' and name.endswith('refill.rs'):
            continue
        dst = folder/name
        dst.parent.mkdir(exist_ok=True)
        if arm=='base':
            dst.write_bytes(subprocess.check_output(['git','show',f'f3ccbff8:src/{name}'],cwd=root))
        else:
            shutil.copyfile(root/'src'/name,dst)
    shutil.copyfile(here/'route.rs',folder/'route.rs')
    subprocess.run(['rustc','--edition=2024','-Awarnings','-Copt-level=3','-Ccodegen-units=1',
                    '-Clto=thin',folder/'route.rs',*search,*deps,'-o',folder/'route'],check=True)
