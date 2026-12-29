"""Read-only candidate dependencies. Do not run the compiler or replay its arguments."""
import hashlib
import json
import subprocess
from pathlib import Path

from generate import BASE, digest, need

ROOT = Path('/private/tmp/astral-23-profile-lunar-b7be6886-99b/target/lunar/build/base')
ORDINARY = 'b7be68861df16804e8f021db398f20d0155891eb'
ARGS = '08b38c6e6af8c8e945dd6cf3ada977d208331c394fbf70ee6dbc34da8e49b24a'


def inventory():
    names = ['src','content','examples','Cargo.toml','Cargo.lock','build.rs']
    subprocess.run(['git','diff','--exit-code',ORDINARY,BASE,'--',*names],check=True)
    listing = subprocess.check_output(['git','ls-tree','-r',BASE,'--',*names])
    counts = {}
    for row in listing.splitlines():
        header, name = row.decode().split('\t')
        mode, typ, oid = header.split()
        path = ROOT.parent/'source'/name
        need(typ=='blob' and mode in ('100644','100755') and not path.is_symlink(), name)
        buf = path.read_bytes()
        need(hashlib.sha1(f'blob {len(buf)}\0'.encode()+buf).hexdigest()==oid,
             'different retained file '+name)
        key = 'terrain' if name.startswith('content/terrain/') else name.split('/')[0]
        size = counts.setdefault(key,[0,0])
        size[0] += 1
        size[1] += len(buf)
    args = ROOT/'saturn_crash.args'
    need(digest(args)==ARGS,'different arguments')
    lines = args.read_text().splitlines()
    libs = {}
    for arg in lines:
        if arg.startswith('dependency='):
            dep = Path(arg.split('=',1)[1])
            if dep.parts[-3]=='astral-explorers':
                continue
            need(dep.is_dir() and dep.resolve().is_relative_to(ROOT/'target'), 'external dependency')
            for path in sorted(dep.iterdir()):
                if path.suffix in ('.rlib','.dylib','.rmeta'):
                    need(not path.is_symlink(),'unexpected link')
                    libs[str(path.relative_to(ROOT))] = digest(path)
    direct = {}
    for idx, arg in enumerate(lines):
        if arg=='--extern':
            name, file = lines[idx+1].split('=',1)
            if name!='astral_explorers':
                rel = str(Path(file).relative_to(ROOT))
                need(rel in libs,'missing direct input')
                direct[name] = rel
    need(set(direct)=={'bincode','lz4_flex','rayon_core','serde','toml'},'unexpected dependencies')
    exe = ROOT/'target/release/examples/saturn_crash'
    return dict(base=str(ROOT), args=ARGS, game_args=digest(ROOT/'game.args'),
                ordinary=digest(exe), ordinary_bytes=exe.stat().st_size,
                source_listing_sha256=hashlib.sha256(listing).hexdigest(),
                files_bytes=counts, direct=direct, libraries=libs)


if __name__ == '__main__':
    print(json.dumps(inventory(),indent=2,sort_keys=True))
