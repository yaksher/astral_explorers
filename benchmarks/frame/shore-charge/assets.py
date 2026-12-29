"""Require all original runtime art, including optional meshes and sibling pages."""
from hashlib import sha256
from pathlib import Path
import subprocess

base = '3d6d5dc01038c3300313d3b7cdabfd8c3ce52dec'
tree = subprocess.check_output(['git', 'rev-parse', base + ':content/art']).decode().strip()
assert tree == '22a424191c8fd22c8669f4a034763e83b9cf2dbc'
files = subprocess.check_output(['git', 'ls-tree', '-rz', '--name-only', base, 'content/art',
                                 'content/parts.toml']).decode().strip('\0').split('\0')
assert len(files) == 410
for name in files:
    p = Path(name)
    if not p.is_file() or p.is_symlink():
        raise ValueError(f'Missing regular file {p}')
    print(sha256(p.read_bytes()).hexdigest(), name, sep='  ')
