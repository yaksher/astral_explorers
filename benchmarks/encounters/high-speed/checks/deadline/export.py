"""Build only in a fresh private export of the pair test branch. No timing."""
import argparse
import csv
import hashlib
import json
import os
import shutil
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
BASE = '79a9288a52c85532029a6a8c36bc2e8e90d97c85'


def edit(text,old,new):
    if text.count(old)!=1:
        raise ValueError(old)
    return text.replace(old,new)


def prepare(root,transient):
    root.mkdir(parents=True)
    names = 'src Cargo.lock Cargo.toml build.rs content native examples tests'.split()
    command = ['git','archive',BASE,*names]
    with subprocess.Popen(command,cwd=HERE.parents[4],stdout=subprocess.PIPE) as archive:
        subprocess.run(['tar','-xf','-'],cwd=root,stdin=archive.stdout,check=True,timeout=90)
        if archive.wait(timeout=90):
            raise ValueError('export failed')
    # All includes on this tree are identical to the fixture baseline.
    (root/'benchmarks').symlink_to(HERE.parents[3],target_is_directory=True)
    source = root/'src/intercraft.rs'
    old = source.read_text()
    old = edit(old,'if t >= dt {\n                                let first = trial.companions.len();',
               '''if t >= dt {
                                #[cfg(test)]
                                if self.reserved.is_none() && self.contacts.is_empty() {
                                    deadline::observe(world,&trial,"accepted");
                                }
                                let first = trial.companions.len();''')
    old = edit(old,'std::mem::swap(world, &mut next);\n            self.trial = Some(next);\n            world.commit_piece_cuts();',
               '''#[cfg(test)]
            deadline::observe(world,&next,"apart");
            std::mem::swap(world, &mut next);
            self.trial = Some(next);
            world.commit_piece_cuts();''')
    source.write_text(old+'\n#[cfg(test)] mod deadline { include!("deadline.rs"); }\n')
    shutil.copyfile(HERE/'export.rs', root/'src/deadline.rs')
    if transient:
        shutil.copyfile(transient,root/'src/transient.rs')
    print('transient',hashlib.sha256((root/'src/transient.rs').read_bytes()).hexdigest(),flush=True)


def build(root,cache):
    env = dict(os.environ,CARGO_INCREMENTAL='0',CARGO_BUILD_JOBS='1',RUSTC_WRAPPER='',
               CARGO_TARGET_DIR=str(cache),CARGO_PROFILE_TEST_DEBUG='0',CARGO_PROFILE_TEST_OPT_LEVEL='0')
    cmd = ['cargo','test','--frozen','--offline','--no-default-features','--lib','--no-run',
           '--message-format=json-render-diagnostics']
    data = subprocess.check_output(cmd,env=env,cwd=root,timeout=240)
    binary, = [r['executable'] for r in map(json.loads,data.splitlines())
               if r.get('executable') and r['profile']['test']]
    return binary


def export(opts):
    tree = opts.out/'src-tree'
    prepare(tree,opts.transient)
    binary = build(tree,opts.out/'cache')
    with (opts.report/'targets.csv').open() as f:
        targets = {r['case']:r['requested_s'] for r in csv.DictReader(f)
                   if r['case'].startswith(('pair-', 'tank-')) and r['half_ticks']=='4' and r['origin']=='free_hi'}
    for case in opts.cases or targets.keys():
        path = opts.out/case
        path.mkdir()
        env = dict(os.environ,FAST_PAIR=case,FAST_OUT=str(path.resolve()),CHECK_UNTIL=targets[case],
                   ASTRAL_PHYSICS_THREADS='1')
        env.pop('FAST_TIME',None)
        with (path/'log').open('w') as log:
            subprocess.run([binary,'flight::intercraft::fast_pair::export_fast_pair','--exact',
                            '--ignored','--test-threads=1'],cwd=tree,env=env,check=True,
                           stdout=log,stderr=subprocess.STDOUT,timeout=45)
        if (path/'steps.csv').read_bytes() != (opts.control/case/'steps.csv').read_bytes():
            raise ValueError('changed publication '+case)
        print(case,'identical steps', 'observed' if (path/'motion.csv').exists() else 'uncovered',flush=True)


if __name__=='__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('control',type=Path)
    parser.add_argument('report',type=Path)
    parser.add_argument('out',type=lambda p:Path(p).resolve())
    parser.add_argument('cases',nargs='*')
    parser.add_argument('--transient',type=Path)
    export(parser.parse_args())
