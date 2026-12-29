"""Link a stand-alone audit to the public terrain API on the chosen checkout."""
import os
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]


def build(folder, source=ROOT):
    folder.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, CARGO_BUILD_JOBS='1', CARGO_INCREMENTAL='0',
               CARGO_TARGET_DIR=str(folder / 'build'), RUSTC_WRAPPER='')
    subprocess.run(['cargo', 'build', '--profile', 'play', '--frozen', '--offline',
                    '--no-default-features', '--lib'], cwd=source, env=env, check=True, timeout=480)
    library = folder / 'build/play'
    paths = sorted({p.parent for p in library.rglob('lib*') if p.is_file()})
    flags = ['-Ldependency=' + str(p) for p in paths]
    subprocess.run(['rustc', '--edition=2024', '-O', *flags, '--extern',
                    f'astral_explorers={library}/libastral_explorers.rlib',
                    HERE / 'sample.rs', '-o', folder / 'sample'], timeout=90, check=True)


if __name__ == '__main__':
    build(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else ROOT)
