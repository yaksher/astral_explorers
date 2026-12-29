"""One private Cargo target. Invoke once per arm, inspecting space between builds."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

rev = 'e85bf475be856d5eea07f3fece8cf2d91930b205'
patch = Path('benchmarks/frame/shore-charge/candidate.patch').resolve()
prior, root = (Path(arg).resolve() for arg in sys.argv[1:3])
arm = sys.argv[3]
source = root/'source'
target = root/'cargo'
assert arm in ('base','trial') and __debug__
assert hashlib.sha256(patch.read_bytes()).hexdigest() == 'ae363f8f88b8bdfba6da6573d23a7c2e5756dfb596fb7f98f9a2855da6b9e75c'
assert shutil.disk_usage(root).free > 2**31
dest = root/arm
dest.mkdir()
if arm=='base':
    assert not source.exists() and not target.exists()
    subprocess.run(['cp','-cR',prior/'build/source',source],check=True)
else:
    assert (root/'base/astral-explorers').is_file()
    subprocess.run(['git','apply',patch],cwd=source,check=True,env={**os.environ,'GIT_CEILING_DIRECTORIES':str(root)})
expected = json.loads((prior/'build/source.json').read_text())
inputs = {}
changed = set()
for path in sorted(source.rglob('*')):
    assert not path.is_symlink()
    if path.is_file():
        name = path.relative_to(source).as_posix()
        data = path.read_bytes()
        inputs[name] = hashlib.sha256(data).hexdigest()
        if inputs[name] != expected[name]:
            changed.add(name)
assert inputs.keys()==expected.keys()
assert changed == (set() if arm=='base' else {'src/landscape.rs','src/terrain/edits.rs'})
assert len(inputs)==1178
subprocess.run(['git','diff','--exit-code','b7be6886',rev,'--',*sorted({n.split('/')[0] for n in inputs if not n.startswith(('tools/','benchmarks/'))}),'tools/vulkan_shaders.py','benchmarks/mission','benchmarks/frame/contract.metal'],check=True)
(dest/'inputs.json').write_text(json.dumps(inputs,indent=2))
files = {k:v for k,v in inputs.items() if k.startswith('content/art/') or k=='content/parts.toml'}
assert len(files)==410
(dest/'assets.json').write_text(json.dumps(files,indent=2))
env = {k:os.environ[k] for k in ('HOME','PATH','CARGO_HOME','DEVELOPER_DIR') if k in os.environ}
env.update(CARGO_INCREMENTAL='0',CARGO_NET_OFFLINE='true',CARGO_TARGET_DIR=str(target),
           RUSTC_WRAPPER='',RUSTC_WORKSPACE_WRAPPER='',CARGO_ENCODED_RUSTFLAGS='')
args = ['cargo','build','--release','--bin','astral-explorers','-j1','--offline','--frozen','-vv']
(dest/'rust.txt').write_bytes(subprocess.check_output(['rustc','-vV'],env=env))
with (dest/'compile.log').open('xb') as log:
    subprocess.run(args,cwd=source,env=env,stdout=log,stderr=log,check=True)
assert shutil.disk_usage(root).free > 2**30
subprocess.run(['cp','-c',target/'release/astral-explorers',dest],check=True)
(dest/'content').symlink_to('../source/content')
print(arm,hashlib.sha256((dest/'astral-explorers').read_bytes()).hexdigest())
