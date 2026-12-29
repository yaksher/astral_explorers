"""Pin the immutable diagnostic input. No rebuilding or re-labelling captures."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
LEDGER = HERE.parent / 'ledger'
sys.path.insert(0, str(LEDGER))
from capture import check_build
from export import INPUTS, digest, need
from reader import inputs

RUNTIME = '25136534195e54fc415ea2ce9c08ab4260d4bd85'
INTEGRATED = 'e7f8db9b8484ef589b5aadcede4f24b84f5c3475'
OBSERVER = 'caa3acec2ea97612b95a3fdeedf69f41c23acd6f'
TEST_ROOT = 'src/mission/paused_step/'
TESTS = {TEST_ROOT + p for p in ['tests.rs', 'tests/flashes.rs', 'tests/saturn.rs']}


def git(*args):
    return subprocess.check_output(['git', *args])


def files(rev):
    return {row.split(b'\t',1)[1].decode():row for row in
            git('ls-tree','-r',rev,'--',*INPUTS).splitlines()}


def verify(root):
    before, after = files(RUNTIME), files(INTEGRATED)
    delta = {k for k in before.keys() | after.keys() if before.get(k)!=after.get(k)}
    need(delta==TESTS, 'integrated source changed beyond paused-step tests')
    need(b'#[cfg(test)]\nmod tests;' in git('show',INTEGRATED+':src/mission/paused_step.rs'), 'test module now linked')
    need(not git('diff',INTEGRATED,'--',*INPUTS),'unexpected local runtime edits')
    need(not git('diff',OBSERVER,'--','benchmarks/encounters/probe/ledger'),'observer changed')
    info = inputs(root/'run', RUNTIME)
    archived = json.loads((LEDGER/'combined/inputs.json').read_text())
    need(info==archived, 'expected the original, archived combined capture')
    for role in ('control','probe'):
        exe, manifest = check_build(root,role,RUNTIME)
        need(info['binary'][role]==digest(exe) and manifest['scene']==info['scene'],role+' mismatch')
        if role=='probe':
            need(all(manifest['files'][k]==v for k,v in info['private'].items()),'probe hooks changed')
    immutable = b'\n'.join(after[k] for k in sorted(after.keys()-TESTS))
    return dict(runtime=RUNTIME,integrated=INTEGRATED,observer=OBSERVER,
                test_only_delta=sorted(delta), other_inputs=len(after)-len(TESTS),
                runtime_sha256=hashlib.sha256(immutable).hexdigest(),
                capture_manifest_sha256=digest(root/'run/inputs.json'),controls=info['controls'])


if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('root',type=Path)
    print(json.dumps(verify(parser.parse_args().root),indent=2))
