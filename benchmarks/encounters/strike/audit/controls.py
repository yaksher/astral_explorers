"""Recheck natural 451/452 small-pair traces before reusing prior conditional bounds."""
import argparse
import os
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
HS = HERE.parents[1] / 'high-speed'
sys.path[:0] = [str(HS), str(HS / 'checks')]
from capture import digest, records
from ground.run import build
from pair import probe, run


def match(folder):
    folder = folder.resolve()
    links = list(records(HS / 'checks/deadline/links.csv'))
    if sorted(row['case'] for row in links) != sorted(run.CASES):
        raise ValueError("missing pair control")
    for row in links:
        case = row['case']
        for name in ('bodies', 'events', 'path', 'steps'):
            path = folder / case / (name + '.csv')
            if digest(path) != row[name + '_sha256']:
                raise ValueError(f"new trajectory requires re-audit: {path}")
    print('14 pair paths, 56 hashes matched. Rechecking pinned geometric evidence.', flush=True)
    for cmd in [['witnesses.py', 'split-v2'], ['deadline/check.py']]:
        subprocess.run([sys.executable, '-B', *cmd], cwd=HS / 'checks', timeout=120, check=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('folder', type=Path)
    parser.add_argument('--collect', action='store_true', help='new, isolated output only')
    args = parser.parse_args()
    if args.collect:
        root = args.folder.resolve()
        root.mkdir(parents=True)
        os.environ.pop("FAST_TIME", None)
        tree = probe.prepare(root / 'observer')
        binary = build(tree, root / 'cache')
        run.run(Path(binary), root, run.CASES, 60)
    match(args.folder)
