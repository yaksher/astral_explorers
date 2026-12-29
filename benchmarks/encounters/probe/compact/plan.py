"""Dry plan only. The sole external program used here is Git for immutable inputs."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

from archive import MIB, PACKED, RAW, bounded, require, sha
from preload import ORDER, SEA, replace_once, sources

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[3]
FOLDER = REPO/'target/compact'
VIS = HERE.parent/'visibility'
PIN = '4078fbfcd03e6b4f4e0fced4ee103f73a124cc91'
DRIVER = Path('/Users/yaksher/.rustup/toolchains/stable-aarch64-apple-darwin/bin/rustc')
POOL = Path('/private/tmp/astral-23-lunar-check-04ffed92-7a4/target/lunar-check/build/release/examples/saturn_crash')
PROGRAMS = {
    DRIVER:'2b13745f58e8ddb1d66977cc948a38b265e5148db54bffc612b1a887abd59970',
    POOL:'cba058522acc96dd1d19233b260d01d4274fb8ea30bd8c9954ea5621ce9eb5b0',
}
SYMBOL = 'examples/probe_ledger.rs'
ROLES = ('observer','census')
WRITABLE = ('bin','tmp','cache','home','generated','logs')


def git(*args):
    return subprocess.check_output(['git',*args], cwd=REPO)


def pinned_helpers():
    require(Path.cwd() == REPO and sys.dont_write_bytecode, 'run from root with python3 -B')
    for folder in (VIS, HERE.parent/'ledger'):
        expected = git('ls-tree','-r','--name-only',PIN,'--',str(folder.relative_to(REPO))).decode()
        helpers = {REPO/name for name in expected.splitlines()
                   if (REPO/name).parent == folder and name.endswith('.py')}
        require(set(folder.glob('*.py')) == helpers, 'unexpected helper')
        for path in helpers:
            require(bounded(path, MIB) == git('show', PIN+':'+str(path.relative_to(REPO))), 'helper drift')
    for path in ('overlay.json','visibility.rs','dependencies.json','plan.md'):
        require(bounded(VIS/path, MIB) == git('show', PIN+':'+str((VIS/path).relative_to(REPO))), 'pin drift')


pinned_helpers()
sys.path.insert(0, str(VIS))
from generate import BASE, PLAN, generate, pins
from inject import census
from inventory import ROOT, inventory

SOURCE = ROOT.parent/'source'
OFF = ROOT/'target/release/examples/saturn_crash'
DEPS = json.loads((VIS/'dependencies.json').read_text())
PROGRAMS[OFF] = DEPS['ordinary']


def verify_inputs():
    pins(BASE)
    for file, expected in PROGRAMS.items():
        require(sha(bounded(file, 64*MIB)) == expected, 'executable drift '+str(file))
    for name, key in [('saturn_crash.args','args'), ('game.args','game_args')]:
        require(sha(bounded(ROOT/name, MIB)) == DEPS[key], 'old arguments drift')
    dirs = {(ROOT/path).parent for path in DEPS['libraries']}
    for directory in dirs:
        require(directory.resolve(strict=True) == directory, 'indirect dependency directory')
        for path in directory.iterdir():
            require(path.is_file() and not path.is_symlink() and
                    (path.suffix == '.d' or str(path.relative_to(ROOT)) in DEPS['libraries']), 'unexpected input')
    names = set(git('ls-tree','-r','--name-only',BASE,'--','src','examples','content').decode().splitlines())
    actual = set()
    for folder in ('src','examples','content'):
        require((SOURCE/folder).resolve(strict=True) == SOURCE/folder, 'indirect source root')
        for file in (SOURCE/folder).rglob('*'):
            require(not file.is_symlink(), 'indirect source')
            if file.is_file():
                actual.add(str(file.relative_to(SOURCE)))
    require(SOURCE.resolve(strict=True) == SOURCE and names == actual, 'source inventory')
    require(inventory() == DEPS, 'dependency or source drift')
    return sorted(name for name in names if not name.startswith('content/'))


def disk(free):
    # Phase budgets are independent. Retained binaries persist across phases.
    mib = dict(reserve=1024, compiler_and_linker=512, two_binaries=64,
               private_inputs_logs=24, controls_census=32, staging=RAW//MIB,
               archives=18*PACKED//MIB)
    base = mib['reserve']+mib['two_binaries']+mib['private_inputs_logs']
    build = base + mib['compiler_and_linker']
    collection = base + mib['controls_census']+mib['staging']+mib['archives']
    return dict(mib=mib, build_floor=build, collection_floor=collection,
                free_kib=free//1024, above_floors=free >= max(build,collection)*MIB,
                execution_enabled=False)


def destination(name, new=True):
    require(re.fullmatch('[a-z][a-z0-9-]{0,31}', name), 'invalid destination')
    require(FOLDER.resolve(strict=True) == FOLDER and FOLDER.is_dir(), 'untrusted parent')
    out = FOLDER/name
    if new:
        require(not os.path.lexists(out), 'preexisting output')
    else:
        require(out.resolve(strict=True) == out and out.is_dir(), 'indirect output')
    return out


def reserve():
    require(shutil.disk_usage(REPO).free >= (1024+20)*MIB, 'disk guard')


def stage(out):
    reserve()
    used = sum(p.lstat().st_blocks*512 for p in REPO.rglob('*'))
    require(used < 12*MIB, 'leave 8 MiB for private generation and metadata')
    out.mkdir(mode=0o700)
    generate(out/'overlay')
    dest = out/'audit'
    for name in ('src/debris_parallel.rs','examples/saturn_crash.rs'):
        (dest/name).parent.mkdir(parents=True)
        (dest/name).write_bytes((SOURCE/name).read_bytes())
    census(dest)


def staged(out):
    require(bounded(out/'overlay/overlay.json', MIB) == (VIS/'overlay.json').read_bytes(), 'overlay drift')
    data = json.loads((VIS/'overlay.json').read_text())
    files = {name:bounded(out/'overlay'/name, MIB) for name in data['files']}
    require({name:sha(b) for name,b in files.items()} == data['files'], 'injection mismatch')
    counters = {name:bounded(out/'audit'/name, MIB)
                for name in ('src/debris_parallel.rs', SYMBOL)}
    require(bounded(out/'audit/examples/saturn_crash.rs', MIB) == files['examples/saturn_crash.rs'],
            'census fixture drift')
    require(sha(counters['src/debris_parallel.rs']) ==
            'cd2df8a6a43ddaece846375fcf0ff94dd4fa67ec1653b90f45f3a8c15bb0f722' and
            sha(counters[SYMBOL]) == '04e20cbcc27460a493aa45fa15f232eb55bffd75693e47466e3922626c9132dc',
            'census mismatch')
    require('AUDIT.lock()' in counters['src/debris_parallel.rs'].decode() and
            b'Flight::dump_counts();' in counters[SYMBOL], 'census drift')
    return dict(observer=files, census=counters)


def recipe():
    # @ROLE@ is data, an absolute private directory placeholder, never shell syntax.
    args = [str(DRIVER),'--crate-name','saturn_crash','--edition=2024','src/lib.rs',
            '--crate-type','bin','--target','aarch64-apple-darwin','--emit=link',
            '-C','opt-level=3','-C','lto=thin','-C','codegen-units=1','-C','strip=debuginfo',
            '--cfg','feature="default"','--cfg','feature="desktop"','--cfg','metal_host',
            '-o','@ROLE@/bin/saturn_crash']
    for directory in sorted({(ROOT/path).parent for path in DEPS['libraries']}):
        args += ['-L','dependency='+str(directory)]
    for name, path in sorted(DEPS['direct'].items()):
        args += ['--extern',name+'='+str(ROOT/path)]
    env = dict(PATH='/usr/bin:/bin', HOME='@ROLE@/home', CARGO_MANIFEST_DIR='@ROLE@',
               TMPDIR='@ROLE@/tmp', OUT_DIR='@ROLE@/generated', XDG_CACHE_HOME='@ROLE@/cache',
               CLANG_MODULE_CACHE_PATH='@ROLE@/cache/clang')
    return dict(argv=args, clean_environment=env, cwd='@ROLE@', logs='@ROLE@/logs',
                execution_enabled=False, unresolved=['compiler/sysroot','SDK/linker','temporary storage'])


def layout(out, names):
    overlays = staged(out)
    patches, terrain = sources(SOURCE)
    root = (SOURCE/'src/lib.rs').read_bytes()+b'''
extern crate self as astral_explorers;
#[path = "../examples/probe_ledger.rs"]
mod compact_case;
fn main() -> Result<(), &'static str> {
    terrain::preload();
    compact_case::main()
}
'''
    trees = {}
    for role, changes in overlays.items():
        files = {name:SOURCE/name for name in names}
        # Keep every module leading to the hooks as a regular private file.
        for name in ('src/flight.rs','src/debris.rs'):
            files[name] = (SOURCE/name).read_bytes()
        files.update(changes)
        files.update(patches)
        files['content'] = SOURCE/'content'
        files['src/lib.rs'] = root
        files[SYMBOL] = replace_once(changes[SYMBOL].decode(), 'fn main() ->', 'pub(crate) fn main() ->').encode()
        trees[role] = files
    manifest = dict(pin=PIN, source=BASE, plan=PLAN, overlay=sha((VIS/'overlay.json').read_bytes()),
                    inventory=sha((VIS/'dependencies.json').read_bytes()), programs={str(p):v for p,v in PROGRAMS.items()},
                    off=str(OFF), excluded_control=str(POOL), recipe=recipe(), terrain=terrain,
                    ordered_sha256=ORDER, titan_sea_sha256=SEA,
                    roles={role:{name:sha(data) if isinstance(data, bytes) else str(data)
                                 for name,data in tree.items()} for role,tree in trees.items()})
    return trees, (json.dumps(manifest,indent=2,sort_keys=True)+'\n').encode()


def write(out, trees, manifest):
    reserve()
    for role, files in trees.items():
        home = out/role
        home.mkdir()
        for name in WRITABLE:
            (home/name).mkdir()
        for name, value in files.items():
            path = home/name
            path.parent.mkdir(parents=True, exist_ok=True)
            require(path.parent.resolve(strict=True).is_relative_to(home), 'indirect parent')
            if isinstance(value, bytes):
                with path.open('xb') as f:
                    f.write(value)
            else:
                path.symlink_to(value)
    with (out/'dry.json').open('xb') as f:
        f.write(manifest)


def fresh_dir(path):
    require(path.is_dir() and path.resolve(strict=True) == path and not any(path.iterdir()),
            'output not fresh')


def check(out, trees, manifest):
    require(bounded(out/'dry.json', MIB) == manifest, 'dry plan mismatch')
    require({p.name for p in out.iterdir()} == {'overlay','audit','dry.json',*ROLES}, 'unexpected output')
    for role in ROLES:
        home = out/role
        require(home.resolve(strict=True) == home, 'role link')
        expected = set(WRITABLE)
        for name, value in trees[role].items():
            file = home/name
            expected.add(name)
            expected.update(str(p) for p in Path(name).parents if p != Path('.'))
            require(file.parent.resolve(strict=True) == file.parent, 'indirect parent')
            if isinstance(value, bytes):
                require(bounded(file, MIB) == value, 'source drift '+name)
            else:
                require(file.is_symlink() and file.readlink() == value and
                        file.resolve(strict=True) == value, 'wrong input link')
        for name in WRITABLE:
            fresh_dir(home/name)
        require({str(p.relative_to(home)) for p in home.rglob('*')} == expected, 'unexpected entry')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('name')
    parser.add_argument('--check', action='store_true')
    opts = parser.parse_args()
    out = destination(opts.name, not opts.check)
    names = verify_inputs()
    if not opts.check:
        stage(out)
    trees, manifest = layout(out, names)
    if not opts.check:
        write(out, trees, manifest)
    check(out, trees, manifest)
    print(sha(manifest), json.dumps(disk(shutil.disk_usage(REPO).free),sort_keys=True))


if __name__ == '__main__':
    main()
