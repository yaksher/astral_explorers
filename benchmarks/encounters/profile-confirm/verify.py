"""Verify provenance, checks and schedule, then re-score all 60 pairs without launching the game."""
import csv
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from zipfile import ZipFile

from plan import here, order

strike = here.parent/'strike'
pilot = here.parent/'profile-crash'
mission = here.parents[1]/'mission'
source = '04ffed92d58354c07bd4daaa8f0612dd26bc92c1'


def digest(data):
    return hashlib.sha256(data).hexdigest()


def manifest(data):
    rows = data.decode().splitlines()
    result = {name: h for h, name in (r.split('  ', 1) for r in rows)}
    assert len(rows) == len(result)
    return result


def check_export(data):
    assert digest(data) == '55e4435fa8cae0fa984c4f6a67a5ef6b9b5be7a67205c5a8617752ea95978368'
    recorded = manifest(data)
    assert len(recorded) == 2696
    # Recompute each file from the pinned tree, independent of the checkout and build.
    tree = subprocess.check_output(['git', 'ls-tree', '-rz', source, '--', 'Cargo.toml', 'Cargo.lock',
                                    'build.rs', 'src', 'examples', 'native', 'content', 'tools',
                                    'tests', 'benchmarks'], cwd=here.parents[2])
    with subprocess.Popen(['git', 'cat-file', '--batch'], cwd=here, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as git:
        for item in tree.rstrip(b'\0').split(b'\0'):
            what, name = item.split(b'\t', 1)
            obj = what.split()[2]
            git.stdin.write(obj+b'\n')
            git.stdin.flush()
            oid, kind, size = git.stdout.readline().split()
            assert oid == obj and kind == b'blob'
            assert digest(git.stdout.read(int(size))) == recorded.pop('./'+name.decode()), name
            assert git.stdout.read(1) == b'\n'
        git.stdin.close()
        assert git.wait() == 0
    assert not recorded


def verify_inputs(z, ids):
    pinned = list(csv.DictReader(ids.decode().splitlines()))
    hashes = manifest(z.read("hashes.txt"))
    assert hashes["train.profdata"] == 'bf2f98389af69ad41413a16a2fdc0086278b6a6c86b7c7d99583e01d25e5209e'
    for name, h in hashes.items():
        assert digest(z.read(name)) == h
    with ZipFile(pilot/'proof.zip') as previous:
        for name in ('350', '450'):
            assert z.read(f'raw/{name}.csv') == previous.read(f'raw/{name}.csv')
            assert z.read(f'raw/{name}.profraw') != previous.read(f'raw/{name}.profraw')
    with (pilot/'identity.csv').open() as f:
        old = {(r['arm'], r['name']): r['sha256'] for r in csv.DictReader(f)}
    matches = {}
    for arm in ('train', 'trial', 'base'):
        records = {r['target']: r for r in pinned if r['arm'] == arm}
        messages = [json.loads(line) for line in z.read(arm+'/build.jsonl').splitlines()]
        assert messages[-1]['success']
        library = records['game']['sha256']
        if arm != 'train':
            assert records['pilot-fast_work']['sha256'] == old[arm, 'fast_work']
            assert records['pilot-fast_work']['linked_game_sha256'] == old[arm, 'astral_explorers']
        for key in ('audio.o', 'host.o'):
            assert matches.setdefault(key, records[key]['sha256']) == records[key]['sha256']
        for key in ['game', 'saturn_crash'] + ([] if arm == 'train' else ['mission_replay', 'desktop']):
            flags = z.read(f'{arm}/{key}.args').decode().splitlines()
            assert flags[4] == {'game': 'src/lib.rs', 'desktop': 'src/main.rs'}.get(key, f'examples/{key}.rs')
            path = flags[flags.index('--out-dir')+1].split('/target/release/')[0]
            m, = [m for m in messages if m['reason'] == 'compiler-artifact'
                  and m['target']['src_path'] == str(Path(path).parent / 'source' / flags[4])]
            assert not m['fresh'] and m['features'] == ['default', 'desktop']
            if key == 'game':
                lib, = [name for name in m['filenames'] if name.endswith('.rlib')]
                assert flags[flags.index('--crate-type')+1] == 'lib'
            else:
                assert 'astral_explorers='+lib in flags and flags[flags.index('--crate-type')+1] == 'bin'
            assert records[key]['linked_game_sha256'] == library
            if arm == 'train':
                assert flags.pop() == f'-Cprofile-generate={Path(path).parent}/raw'
            elif arm == 'trial' and key == 'game':
                assert flags[-3:] == [f'-Cprofile-use={Path(path).parent}/train.profdata',
                                      '-Cllvm-args=-pgo-warn-missing-function',
                                      '-Cllvm-args=-no-pgo-warn-mismatch=false']
                flags = flags[:-3]
            assert not any(a.startswith(('-Cprofile', '-Cllvm-args', 'profile-')) for a in flags)
            h = digest('\n'.join(flags).replace(path, 'ARM').encode())
            assert records[key]['normalized_arguments'] == h == matches.setdefault(key, h)


def verify_controls(z, clocks):
    checks = manifest(z.read('checks.sha'))
    assert len(checks) == 80
    log = z.read('replay/base/1.log')
    lines = log.decode().splitlines()
    assert [r for r in lines if ' ContactGroup ' in r] == (mission/'contacts.txt').read_text().splitlines()
    with (here.parent/'high-speed/work/ticks.csv').open() as f:
        expected = [f"restore {r['case']} {r['tick']} {r['state']}" for r in csv.DictReader(f)]
    assert [r for r in lines if r.startswith('restore ')] == expected
    with ZipFile(strike/'combined/raw.zip') as combined, ZipFile(pilot/'raw.zip') as old:
        for n in (1, 2, 4, 5):
            group = 'check-1-4' if n in (1, 4) else 'check-2-5'
            for arm in ('base', 'trial'):
                for case in ('500', '250', 'fly', 'small'):
                    name = f'ref/{case}.csv'
                    trace = clocks.read(name)
                    assert trace == combined.read(f'check/final-{case}-{n}.csv') == old.read(name)
                    assert checks.pop(f'{group}/{arm}-{case}-{n}.csv') == digest(trace)
                assert checks.pop(f'replay/{arm}/{n}.log') == digest(log)
                for tape in ('lune', 'closing', 'impact', 'formation', 'avoid'):
                    assert checks.pop(f'replay/{arm}/{n}/{tape}.kmr') == digest((mission/f'{tape}.kmr').read_bytes())
    assert not checks


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit('Enable assertions')
    with TemporaryDirectory() as tmp, ZipFile(here/'proof.zip') as z, ZipFile(here/'raw.zip') as clocks:
        root = Path(tmp)
        assert z.testzip() is None and clocks.testzip() is None
        assert clocks.read('identity.csv') == (here/'identity.csv').read_bytes() == z.read(
            'series/before.csv') == z.read('series/after.csv')
        assert [r.split()[-1] for r in clocks.read('order.log').decode().splitlines()] == order().splitlines()
        assert digest(order().encode()) == '09aee8b53f48134e57b669a280b09b4f16228956c3514753d7065c76d4fb060d'
        check_export(z.read('train/source.sha'))
        verify_inputs(z, clocks.read('identity.csv'))
        verify_controls(z, clocks)
        for name in ('train/params.txt', 'counts.txt', 'trial/build.log', 'trial/functions.txt', 'base/functions.txt'):
            z.extract(name, root)
        coverage = subprocess.check_output([sys.executable, '-B', pilot/'coverage.py', root])
        assert coverage == z.read('coverage.txt')
        print(coverage.decode().strip())
        out = root/'summary'
        subprocess.run([sys.executable, '-B', here/'plan.py', 'read', here/'raw.zip', out], check=True)
        for table in ('blocks', 'effects', 'summary', 'deadlines', 'pooled'):
            assert (out/f'{table}.csv').read_bytes() == (here/f'{table}.csv').read_bytes()
        print('Validated export, build arguments, profiles, 80 control files, 488 ordered launches and five tables.')
