"""Deduplicate newly generated equal KFRs with APFS clones."""
from pathlib import Path
import os, subprocess, sys
root = Path(sys.argv[1]).resolve(strict=True)
assert root.name == 'saves' and root.parent.name == 'impact-review'
total = 0
for duplicate in sorted(root.glob('*-loaded.kfr')):
    source = duplicate.with_name(duplicate.name.replace('-loaded.kfr','.kfr'))
    assert not duplicate.is_symlink() and not source.is_symlink()
    assert source.read_bytes() == duplicate.read_bytes()
    clone = duplicate.with_suffix('.clone')
    assert not clone.exists()
    subprocess.run(['/bin/cp','-c',str(source),str(clone)],check=True)
    assert clone.stat().st_ino not in (duplicate.stat().st_ino,source.stat().st_ino)
    assert clone.read_bytes() == duplicate.read_bytes()
    os.replace(clone,duplicate)
    total += duplicate.stat().st_size
    print(duplicate.name,duplicate.stat().st_ino,source.stat().st_ino)
print(total,'bytes of independently generated equal KFRs cloned')
