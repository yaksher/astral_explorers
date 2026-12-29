"""Link a private test overlay from the ordinary Cargo release dependencies."""
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys

root = Path.cwd()
evidence = Path(__file__).resolve().parent
target = Path(sys.argv[1]).resolve()
label = sys.argv[2] if len(sys.argv) > 2 else 'fixture'
overlay = target / (label + '-source')
overlay.mkdir()
shutil.copytree(root / 'src', overlay / 'src')
for directory in ('benchmarks', 'content', 'examples', 'native'):
    (overlay / directory).symlink_to(root / directory, target_is_directory=True)
test = overlay / 'src/mission/paused_step/tests/slow.rs'
source = test.read_text()
marker = '    let f = &m.run.sim;\n    eprintln!('
assert source.count(marker) == 1
test.write_text(source.replace(marker, '''
    if let Some(path) = std::env::var_os("REVIEW_EXPORT") {
        let path = std::path::PathBuf::from(path);
        std::fs::write(path.join(format!("{name}.kmr")), &tape).unwrap();
        std::fs::write(path.join(format!("{name}.kss")), &bytes).unwrap();
    }
''' + marker) + (evidence / 'fixture.rs').read_text())
for line in (target / 'logs/build').read_text().splitlines():
    if line.strip().startswith('Running `') and ' src/main.rs ' in line:
        invocation = shlex.split(line.strip().removeprefix('Running `').removesuffix('`'))
        break
else:
    raise ValueError('Cargo -vv desktop rustc invocation missing')
env = os.environ.copy()
while '=' in invocation[0] and not invocation[0].startswith('/'):
    k, value = invocation.pop(0).split('=', 1)
    env[k] = value
invocation[invocation.index('src/main.rs')] = str(overlay / 'src/main.rs')
invocation.remove('--emit=dep-info,link')
out_dir = invocation.index('--out-dir')
del invocation[out_dir:out_dir+2]
invocation += ['--test', '-o', str(target/(label+'-tests'))]
(target/(label+'-command.txt')).write_text(shlex.join(invocation)+'\n')
subprocess.run(invocation, env=env, check=True)
