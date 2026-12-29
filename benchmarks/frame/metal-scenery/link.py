#!/usr/bin/env python3
"""Rustc final linker. Preserve ephemeral inputs for native-only arm relinks."""
import json
import os
from pathlib import Path
import shutil
import sys

root = Path(__file__).resolve().parents[3]
lab = root/'target/metal'
inputs = lab/'inputs'
inputs.mkdir(exist_ok=True)
args = sys.argv[1:]
copy = args[:]
for i, arg in enumerate(args):
    path = Path(arg)
    if path.is_file() and path.suffix in ('.o','.a','.rlib','.dylib'):
        if path.name == 'host.o':
            copy[i] = 'HOST_OBJECT'
        elif path.suffix == '.o':
            dst = inputs / f'{i}-{path.name}'
            shutil.copyfile(path,dst)
            copy[i] = str(dst)
copy[args.index('-o') + 1] = 'EXECUTABLE'
assert copy.count('HOST_OBJECT') == 1
(lab/'link.json').write_text(json.dumps(copy,indent=1))
os.execvp('ld',['ld',*args])
