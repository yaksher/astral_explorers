"""Reproduce the isolated dry tank sweeps on the primary shared Cargo target."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path, help='stock checkout at eee8cc7a or 517a4c4c')
    parser.add_argument('output', type=Path, help='new directory under dist/21-local-work')
    parser.add_argument('--patch', type=Path, help='stock-based local-yield trial')
    args = parser.parse_args()
    source, output = args.source.resolve(), args.output.resolve()
    here = Path(__file__).resolve().parent
    work = here.parents[2] / 'dist' / '21-local-work'
    if not output.is_relative_to(work):
        parser.error('keep output under dist/21-local-work in this checkout')
    output.mkdir(parents=True)
    common = subprocess.check_output(
        ['git', 'rev-parse', '--path-format=absolute', '--git-common-dir'],
        cwd=source, text=True,
    ).strip()
    target = Path(common).parent / 'target'
    env = os.environ.copy()
    for key in ['CARGO_BUILD_TARGET_DIR', 'CARGO_BUILD_BUILD_DIR', 'ASTRAL_KSP_PARTS']:
        env.pop(key, None)
    env.setdefault('CARGO_HOME', str(Path.home() / '.cargo'))
    env.setdefault('RUSTUP_HOME', str(Path.home() / '.rustup'))
    env.update(CARGO_TARGET_DIR=str(target), LOCAL_WORK=str(output),
               ASTRAL_STOCK_PARTS=str(source / 'content' / 'parts.toml'))
    with TemporaryDirectory(dir=work) as directory:
        root = Path(directory)
        (root / 'home').mkdir()
        env['HOME'] = str(root / 'home')
        for path in ('Cargo.toml', 'Cargo.lock', 'build.rs'):
            shutil.copyfile(source / path, root / path)
        shutil.copytree(source / 'src', root / 'src')
        if args.patch:
            patch = args.patch.resolve(strict=True)
            print(hashlib.sha256(patch.read_bytes()).hexdigest(), patch)
            subprocess.run(['git', 'apply', '--include=src/*.rs', str(patch)], cwd=root,
                           env=dict(env, GIT_CEILING_DIRECTORIES=str(work)), check=True)
        for path in ('native', 'content', 'examples', 'benchmarks', 'tests'):
            (root / path).symlink_to(source / path, target_is_directory=True)
        print('Source', source, subprocess.check_output(
            ['git', 'rev-parse', 'HEAD'], cwd=source, text=True).strip())
        for name in ('intercraft', 'crumple', 'debris', 'ground', 'transient'):
            data = (root / 'src' / f'{name}.rs').read_bytes()
            print(hashlib.sha256(data).hexdigest(), name, flush=True)
        # Keep the original dry setup and momentum sums from 21-pulse-reference.
        shared = (here.parent / 'pulse-reference/contact.rs').read_text()
        fixtures = shared[shared.index('fn tanks('):shared.index('#[derive(Debug)]')]
        test = here / 'check.rs'
        print(hashlib.sha256(test.read_bytes()).hexdigest(), test, flush=True)
        (root / 'src/local_work.rs').write_text(test.read_text() + '\n' + fixtures)
        with (root / 'src/crumple.rs').open('a') as f:
            f.write('''
#[cfg(test)]
impl Crush {
    pub(in crate::flight) fn measured(&self, id: usize) -> (f64, f64) {
        (self.paid(id), self.used(id))
    }
}
''')
        with (root / 'src/debris.rs').open('a') as f:
            f.write('''
#[cfg(test)]
impl Debris {
    pub(super) fn measured(&self, id: usize) -> (f64, f64) {
        self.crush.measured(id)
    }
}
''')
        p = root / 'src/intercraft.rs'
        needle = '        self.transmit(world, count);'
        text = p.read_text()
        assert text.count(needle) == 1
        text = text.replace(needle, '''
        #[cfg(test)]
        let prior = (world.clone(), self.contacts.iter().map(|r| r.loss).collect::<Vec<_>>());
        self.transmit(world, count);
        #[cfg(test)]
        local_work::observe(&prior.0, world, &self.contacts, &prior.1);''')
        p.write_text(text + '\n#[cfg(test)]\n#[path = "local_work.rs"]\nmod local_work;\n')
        subprocess.run([
            '/usr/bin/lockf', '-k', str(target / 'astral-flight-round.lock'), 'sh', '-ec',
            'touch -c src/lib.rs && cargo test --frozen --no-default-features --lib '
            'local_work:: -- --nocapture --test-threads=1 && shasum -a 256 "$LOCAL_WORK/tests"',
        ], cwd=root, env=env, check=True)


if __name__ == '__main__':
    run()
