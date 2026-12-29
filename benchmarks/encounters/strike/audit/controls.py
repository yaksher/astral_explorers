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


def arm(tree, commit):
    """Apply only the designated source delta to the disposable observer."""
    if len(commit) != 40 or any(c not in "0123456789abcdef" for c in commit):
        raise ValueError("expected a full local commit ID")
    base = "745014cfc0dc218d7e23eb528278aedfe56a8138"
    root = HERE.parents[3]
    rel = tree.relative_to(root)
    if rel.parts[0] != "target":
        raise ValueError("source comparison requires a private target subdirectory")
    inputs = ["src", "Cargo.toml", "Cargo.lock", "build.rs", "native", "content"]
    subprocess.run(["git", "diff", "--quiet", base, "--", *inputs], cwd=root, check=True)
    delta = subprocess.check_output(["git", "diff", "--binary", base, commit, "--", *inputs], cwd=root)
    if not delta:
        raise ValueError("empty candidate")
    # Stage no files. git apply prefixes every path with the private tree.
    cmd = ["git", "apply", "--no-index", "--directory=" + str(rel)]
    subprocess.run([*cmd, "--check"], cwd=root, input=delta, check=True)
    subprocess.run(cmd, cwd=root, input=delta, check=True)
    subprocess.run([*cmd, "--reverse", "--check"], cwd=root, input=delta, check=True)
    (tree.parent / "arm.patch").write_bytes(delta)
    print("private source delta", commit, digest(tree.parent / "arm.patch"), flush=True)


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
    parser.add_argument('--candidate', help='apply a local commit relative to 745014cf to the observer')
    args = parser.parse_args()
    if args.candidate and not args.collect:
        parser.error("--candidate requires --collect")
    if args.collect:
        root = args.folder.resolve()
        root.mkdir(parents=True)
        os.environ.pop("FAST_TIME", None)
        tree = probe.prepare(root / 'observer')
        if args.candidate:
            arm(tree, args.candidate)
        binary = build(tree, root / 'cache')
        run.run(Path(binary), root, run.CASES, 60)
    match(args.folder)
