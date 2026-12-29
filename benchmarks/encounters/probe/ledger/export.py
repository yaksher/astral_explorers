"""Export immutable sources by full object ID, never from the working directory."""
from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess
import sys

BASE = '745014cfc0dc218d7e23eb528278aedfe56a8138'
HERE = Path(__file__).resolve().parent
INPUTS = ('Cargo.toml Cargo.lock build.rs src examples native content tests benchmarks/air '
          'benchmarks/orbit benchmarks/mission benchmarks/frame/contract.metal '
          'benchmarks/spaceplane benchmarks/rover').split()


def need(condition, text):
    if not condition:
        raise ValueError(text)


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def source_id(revision):
    need(re.fullmatch('[0-9a-f]{40}',revision), 'provide an exact lowercase 40-digit commit')
    actual = subprocess.check_output(['git','rev-parse','--verify',revision+'^{commit}'],text=True).strip()
    need(actual==revision, 'wrong input revision')
    return sha256(subprocess.check_output(['git','ls-tree','-r',revision,'--',*INPUTS])).hexdigest()


def export(rev, out, arm):
    need(arm in ('control','probe','count'), 'unknown collector arm')
    source = source_id(rev)
    out.mkdir()
    with subprocess.Popen(['git','archive',rev,*INPUTS],stdout=subprocess.PIPE) as p:
        subprocess.run(['tar','-xf','-','-C',out],stdin=p.stdout,check=True)
        need(p.wait()==0,'git archive failed')
    manifest = dict(revision=rev, source=source, arm=arm,
                    scene=digest(out/'examples/saturn_crash.rs'))
    if arm=='probe':
        from inject import patch
        patch(out)
    if arm=='count':
        from inject import census
        census(out)
    need(digest(out/'examples/saturn_crash.rs')==manifest['scene'],'canonical fixture changed')
    files = sorted(p for p in out.rglob('*') if p.is_file())
    manifest['files'] = {str(p.relative_to(out)):digest(p) for p in files}
    (out/'source.json').write_text(json.dumps(manifest,indent=2)+'\n')


if __name__=='__main__':
    export(sys.argv[1],Path(sys.argv[2]),sys.argv[3])
