"""Retain paths while sharing storage within a verified new capture series."""
from pathlib import Path
import hashlib
import os
import sys

root = Path(sys.argv[1]).resolve()
seen = {}
for name in ['checks', 'scene', 'signed']:
    for path in sorted((root/name).rglob('*')):
        if path.suffix not in ('.png', '.kfr') or path.is_symlink():
            continue
        data = path.read_bytes()
        digest = hashlib.sha256(data).hexdigest()
        ref = seen.setdefault(digest, path)
        print(digest, path.relative_to(root), ref.relative_to(root), flush=True)
        if not path.samefile(ref) and ref.read_bytes() == data:
            other = path.with_suffix('.match')
            os.link(ref, other)
            os.replace(other, path)
