"""Retained Mac release and lunar reference identities. No builds."""
from study import *
import json
import subprocess
import sys

root = Path('target/pool').resolve()
prior = Path('/private/tmp/astral-23-lunar-check-04ffed92-7a4/target/lunar-check')
exe = prior/'build/release/examples/saturn_crash'
rev = '750d48284f627835dc38b1920085a995864a3465'
lunar = 'b7be68861df16804e8f021db398f20d0155891eb'


def read(*args):
    return subprocess.check_output(args).decode().strip()


def identify():
    assert digest(exe)==binary
    assert binary+'  build/release/examples/saturn_crash' in read('git','show',rev+':benchmarks/encounters/lunar/builds.sha256').splitlines()
    assert binary+'  '+str(exe) in (prior/'logs/identities').read_text().splitlines()
    assert 'Finished `release` profile [optimized]' in (prior/'logs/build').read_text()
    paths = ['src','native','examples','build.rs','Cargo.toml','Cargo.lock','content','tools/vulkan_shaders.py','benchmarks/frame/contract.metal']
    subprocess.run(['git','diff','--exit-code',lunar,rev,'--',*paths],check=True)
    subprocess.run(['git','--no-optional-locks','-C',prior.parents[1],'diff','--exit-code',rev,'--',*paths],check=True)
    trees = read('git','ls-tree',rev,*paths)
    fingerprints = prior/'build/release/build/astral-explorers'
    apps = []
    for name in ['example-saturn_crash','lib-astral_explorers']:
        file, = fingerprints.glob('*/fingerprint/'+name+'.json')
        app = json.loads(file.read_text())
        assert json.loads(app['features'])==['default','desktop'] and app['rustflags']==[]
        apps.append(app)
    assert apps[0]['rustc']==apps[1]['rustc']
    link, = [v for _,key,_,v in apps[0]['deps'] if key=='astral_explorers']
    assert link.to_bytes(8,'little').hex()==file.with_suffix('').read_text().strip()
    ref = {}
    parity = list(csv.DictReader(read('git','show',rev+':benchmarks/encounters/lunar/parity.csv').splitlines()))
    for case in cases:
        checks = [r for r in parity if r['case']==case]
        assert [r['workers'] for r in checks]==list('1245')
        for check in checks:
            path = prior/'run1'/check['workers']/(case+'.csv')
            assert digest(path)==check['sha256']==checks[0]['sha256']
        ref[case] = checks[0]['sha256']
    return dict(base=rev,source=lunar,trees=trees.splitlines(),exe=str(exe),bytes=exe.stat().st_size,
                sha256=binary,fingerprints=apps,reference=ref,
                hw=read('sysctl','hw.model','hw.logicalcpu','hw.activecpu','hw.perflevel0.logicalcpu','hw.perflevel1.logicalcpu'),
                os=read('sw_vers'),arch=read('uname','-m'),python=sys.version)


def launch(path,case,n,trace,timeout,observer=None):
    path.mkdir(parents=True)
    for child in ['home','tmp']:
        (path/child).mkdir()
    env = dict(HOME=str(path/'home'),CFFIXED_USER_HOME=str(path/'home'),TMPDIR=str(path/'tmp')+'/',
               ASTRAL_PHYSICS_THREADS=str(n),ASTRAL_KSP_PARTS='',
               ASTRAL_STOCK_PARTS=str(prior.parents[1]/'content/parts.toml'))
    args = [exe]+(['--trace'] if trace else [])+cases[case].split()
    with (path/'rows.csv').open('xb') as out,(path/'err').open('xb') as err:
        with subprocess.Popen(args,cwd=path,env=env,stdout=out,stderr=err) as p:
            try:
                if observer:
                    observer(p,n,path)
                assert p.wait(timeout=timeout)==0,path
            finally:
                if p.poll() is None:
                    p.kill()
    verify(path/'rows.csv',rows(root/'refs'/(case+'.csv')),case,trace)


if __name__=='__main__':
    print(json.dumps(identify(),indent=2))
