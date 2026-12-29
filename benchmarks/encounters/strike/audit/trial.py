"""Construct a private terrain reader for the pre-integration deposition study."""
from pathlib import Path
import subprocess
import sys
from build import ROOT, build
from controls import digest

BASE = '745014cfc0dc218d7e23eb528278aedfe56a8138'
PATCH = '0f69c1e0e0ddce7c39e2bf86ec798c284802db865a2c7d8f9434650c3a368e8d'
EDIT = 'fb1c8351ce1a175f52e3367762d07ded9a3d3650384f1af4234787a4a9532f4e'


def trial(out, patch):
    if digest(patch) != PATCH:
        raise ValueError("wrong profile")
    source = out / 'source'
    source.mkdir(parents=True)
    files = "src Cargo.lock Cargo.toml build.rs content native examples tests".split()
    with subprocess.Popen(['git', 'archive', BASE, *files], cwd=ROOT, stdout=subprocess.PIPE) as archive:
        subprocess.run(['tar', '-xf', '-'], cwd=source, stdin=archive.stdout, check=True, timeout=60)
        if archive.wait():
            raise ValueError("archive failed")
    (source / 'benchmarks').symlink_to(ROOT / 'benchmarks', target_is_directory=True)
    subprocess.run(['git', 'apply', '--no-index', str(patch.resolve())], cwd=source, check=True)
    if digest(source / 'src/terrain/edits.rs') != EDIT:
        raise ValueError("edited terrain source mismatch")
    build(out, source)


if __name__ == '__main__':
    trial(Path(sys.argv[1]).resolve(), Path(sys.argv[2]))
