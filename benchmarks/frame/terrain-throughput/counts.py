"""Untimed dispatch census in a private source copy. Run before changing features."""
import csv
import gzip
import os
import shutil
import subprocess
from locations import root, work, report, narrow

assert narrow
folder = work / 'census'
folder.mkdir(exist_ok=True)
for name in ['landscape.rs','landscape/eclipse.rs','landscape/refill.rs','trees.rs','route.rs']:
    dst = folder / name
    dst.parent.mkdir(exist_ok=True)
    shutil.copyfile(work / 'trial' / name, dst)

def replace(name, old, new):
    path = folder / name
    text = path.read_text()
    assert text.count(old) == 1, old
    path.write_text(text.replace(old, new))

replace('landscape/refill.rs', '*remaining -= slots.len();', '''
    crate::JOBS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    crate::SLOTS.fetch_add(slots.len(), std::sync::atomic::Ordering::Relaxed);
    *remaining -= slots.len();''')
replace('landscape.rs', 'self.stream.continuing = self.stream.remaining == Some(0);', '''
    self.stream.continuing = self.stream.remaining == Some(0);
    crate::PREVIOUS.store(self.stream.continuing as usize, std::sync::atomic::Ordering::Relaxed);''')
replace('route.rs', 'fn main() {', '''
use std::sync::atomic::{AtomicUsize, Ordering};
static JOBS: AtomicUsize = AtomicUsize::new(0);
static SLOTS: AtomicUsize = AtomicUsize::new(0);
static PREVIOUS: AtomicUsize = AtomicUsize::new(0);
fn main() {''')
replace('route.rs', 'wall_ns,main_ns,process_ns', 'continuing,batches,slots')
replace('route.rs', 'let (process, thread) = (cpu(12), cpu(16));', '')
replace('route.rs', 'let start = Instant::now();', '')
replace('route.rs', 'let elapsed = start.elapsed().as_nanos();', 'let elapsed = PREVIOUS.load(Ordering::Relaxed);')
replace('route.rs', 'let thread = cpu(16) - thread;', 'let thread = JOBS.swap(0, Ordering::Relaxed);')
replace('route.rs', 'let process = cpu(12) - process;', 'let process = SLOTS.swap(0, Ordering::Relaxed);')

target = root / 'target' / 'release'
libs = list(target.rglob('*.rlib'))
deps = []
for path in sorted({p.parent for p in libs + list(target.rglob('*.dylib'))}):
    deps.extend(['-L', f'dependency={path}'])
for crate in ('astral_explorers','rayon_core'):
    paths = [p for p in libs if p.name.startswith(f'lib{crate}-')]
    if crate == 'astral_explorers' and os.getenv('TERRAIN_RLIB'):
        paths = [p for p in paths if p.name == os.environ['TERRAIN_RLIB']]
    assert len(paths) == 1, paths
    deps.extend(['--extern',f'{crate}={paths[0]}'])
subprocess.run(['rustc','--edition=2024','-Awarnings','-Copt-level=3','-Ccodegen-units=1','-Clto=thin',folder/'route.rs',
                *deps,'-o',folder/'observe'],check=True)
cases = 'cut flight fast camera map hold edits'.split()
raw = subprocess.check_output([folder/'observe','--verify',*cases], env=dict(os.environ,SAMPLES='352'))
rows = list(csv.DictReader(raw.decode().splitlines()))
with (report.parent/'fingerprint.csv').open() as source:
    reference = {(v['case'],v['frame']):v['hash'] for v in csv.DictReader(source)}
with gzip.open(report / 'qualification.csv.gz', 'rt') as source:
    expected = {(r['case'],r['frame']):(r['patches'],r['trees'],r['sprites'])
                for r in csv.DictReader(source) if r['pair']=='00' and r['arm']=='base'}
for r in rows:
    assert (r['patches'],r['trees'],r['sprites']) == expected[r['case'],r['frame']]
    if int(r['frame'])<80:
        assert r['hash'] == reference[r['case'],r['frame']]
(report/'counts.csv.gz').write_bytes(gzip.compress(raw,mtime=0))
for case in cases:
    warm = [v for v in rows if v['case']==case and int(v['frame'])>=16]
    assert len(warm)==336
    print(case, sum(int(v['continuing']) for v in warm),
          sum(int(v['batches'])>0 for v in warm), sum(int(v['slots']) for v in warm))
