"""Untimed control series against the lunar-check histories. Run after the build."""
import csv
import os
from pathlib import Path
import struct
import subprocess
import sys

from method import original

here = Path(__file__).resolve().parent
x, history = [Path(p).resolve() for p in sys.argv[1:3]]
root = x/'build'
examples = root/'source/examples'
mission = root/'source/benchmarks/mission'
out = x/'helper'
out.mkdir()
# Reuse record, playback, branch and checkpoint assertions at 60 Hz on each worker count.
s = (examples/'mission_replay.rs').read_text().split('    let rates = [24, 60, 120, 144];')[0]
s = s.replace('"common/thread_clock.rs"', f'"{examples}/common/thread_clock.rs"')
s = s.replace('"vernier.craft"', f'"{examples}/vernier.craft"').replace('    thread,\n', '')
s += """    for (label, case) in ["lune", "formation", "closing", "impact", "avoid"].iter().zip(cases) {
        let restores = replay(&case, 60, true);
        println!("verified {label} {} ticks {restores} restores", case.tape.ticks());
    }
    saturn::check();
}
mod saturn {
"""
driver = (examples/'saturn_crash.rs').read_text()
s += driver[driver.index('#[path'):driver.index('#[test]')].replace(
    '"common/crash_trace.rs"', f'"{examples}/common/crash_trace.rs"').replace(
    '    env,\n', '').replace('    time::Instant,\n', '')
s += driver[driver.index('fn parked('):driver.index('fn main()')]
s += """    use astral_explorers::pilot::Run;
    pub fn check() {
        for (label, speed, ticks) in [("500", 500., 181), ("250", 250., 181), ("fly", 0., 1200)] {
            let craft = Craft::lunar();
            let mut flight = Flight::try_new(&craft).unwrap();
            if speed == 0. {
                flight.launch();
                flight.set_throttle(1.);
                flight.set_sas(true);
            } else {
                parked(&mut flight, &craft, speed).unwrap();
            }
            let mut world = Run::new(flight);
            for tick in 0..ticks {
                // Run serializes the complete fleet and terrain, including companions.
                let bytes = bincode::serialize(&world).unwrap();
                let mut copy: Run = bincode::deserialize(&bytes).unwrap();
                let prev = world.sim.time;
                for sim in [&mut world.sim, &mut copy.sim] {
                    if label == "fly" && tick == 120 { sim.steer(1., 0., 0.); }
                    sim.step(DT);
                    assert!(sim.time > prev && !sim.encounters.limited);
                    assert!(sim.ships().all(|f| f.time == sim.time));
                    assert!(sim.debris().iter().all(|d| d.time == sim.time));
                }
                let hash = digest(&world.sim);
                assert_eq!(hash, digest(&copy.sim), "{label} {tick}");
                assert!(bincode::serialize(&world).unwrap() == bincode::serialize(&copy).unwrap(),
                        "{label} {tick}");
                println!("restore {label} {tick} {hash:016x}");
            }
        }
    }
}
"""
# Keep the actual guide, save and checkpoint logic in the original examples.
s = s.replace('let dir = Path::new(&dir);','let dir = &Path::new(&dir).join("guide");')
s = s.replace('saturn::check();', 'saturn::check(); neutral::check();')
neutral = original('neutral.rs')
neutral = neutral[:neutral.index('mod crash_trace')] + f'#[path = "{examples}/common/crash_trace.rs"]\nmod crash_trace;\n' + neutral[neutral.index('// Same complete'):]
neutral = neutral.replace('fn main()', 'pub fn check()').replace(
    'let tapes = PathBuf::from(env::args_os().nth(2).unwrap());',
    'let tapes = out.join("guide"); collisions(&out);')
(out/'verify.rs').write_text(s+'\nmod neutral {\n'+neutral+(here/'extra.rs').read_text()+'\n}\n')

def rows(path):
    return list(csv.DictReader(path.read_text().splitlines()))

def checked_run(args, env, logfile):
    result = subprocess.run(args, cwd=logfile.parent, env=env, capture_output=True, text=True, timeout=180)
    logfile.with_suffix('.err').write_text(result.stderr)
    if result.returncode:
        logfile.with_suffix('.failed').write_text(result.stdout)
    result.check_returncode()
    return result.stdout.splitlines()

reference = None
for arm in ['base','trial']:
    path = out/arm
    path.mkdir()
    args = (root/arm/'saturn_crash.args').read_text().splitlines()
    args[2], args[4] = 'verify', str(out/'verify.rs')
    args[args.index('--out-dir')+1] = str(path)
    assert not any('profile-use=' in arg or 'profile-generate=' in arg for arg in args)
    (path/'verify.args').write_text('\n'.join(args)+'\n')
    subprocess.run(args, check=True, stderr=(path/'compile.log').open('xb'))
    for workers in ('4','1','2','5'):
        current = path/workers
        baseline = history/'run1'/workers
        current.mkdir()
        (current/'home').mkdir()
        env = dict(HOME=str(current/'home'), ASTRAL_PHYSICS_THREADS=workers,
                   ASTRAL_KSP_PARTS='', ASTRAL_STOCK_PARTS=str(root/'source/content/parts.toml'))
        expected = []
        for case in ['500','250','fly']:
            speed, value, count = ('fly','120','1200') if case=='fly' else ('parked',case,'181')
            exe = root/arm/'target/release/examples/saturn_crash'
            work,trace = current/f'{case}-work.csv',current/f'{case}-trace.csv'
            for target,flags in [(work,[]),(trace,['--trace'])]:
                result = checked_run([exe,*flags,speed,value,count],env,target)
                target.write_text('\n'.join(result)+'\n')
            for a,b,r in zip(rows(work),rows(trace),rows(baseline/f'{case}.csv'),strict=True):
                a.pop('step_ms')
                assert a['tick']==b['tick'] and {**a,**b}==r
                expected.append(f"restore {case} {r['tick']} {r['state']}")
        assert len(expected)==1562
        log = checked_run([path/'verify',current],env,current/'helper.log')
        log = [r for r in log if ' ms p50=' not in r]
        (current/'events.txt').write_text('\n'.join(log)+'\n')
        assert [r for r in log if r.startswith('restore ')]==expected
        assert [r for r in log if ' ContactGroup ' in r]==(mission/'contacts.txt').read_text().splitlines()
        if reference is None:
            reference = log
        assert log==reference
        for name in ('lune','closing','impact','formation','avoid'):
            assert (current/f'guide/{name}.kmr').read_bytes()==(mission/f'{name}.kmr').read_bytes()
        for name in ('ground-normal','ground-oblique','pair-preset'):
            file = baseline/name/('steps.csv' if name=='pair-preset' else 'ticks.csv')
            actual = [r for r in log if r.startswith(name+',')]
            prior = file.read_text().splitlines()[1:]
            assert actual==prior,(name,next((a,b) for a,b in zip(actual,prior) if a!=b))
            if name!='pair-preset':
                assert (current/f'{name}.kmr').read_bytes()==(baseline/f'{name}.kmr').read_bytes()
                for i in range(1,5):
                    assert (current/f'{name}-{i}.bin').read_bytes()==(baseline/name/f'tick-{i}.bin').read_bytes()
        for file in [*current.glob('*.kss'),*current.glob('*.kmr')]:
            assert file.read_bytes()==(out/'base/4'/file.name).read_bytes()
        for name,origin in [('500',13),('250',14)]:
            tape = (current/f'{name}.kmr').read_bytes()
            assert struct.unpack_from('<II',tape,16)==(60,453)
            at = 36 + struct.unpack_from('<I', tape, 32)[0]
            assert tape[at:-4] == bytes([0]*4+[origin,5]+[0]*7+[3])
            for r, prior in zip(rows(current/f'{name}.csv')[1:],rows(baseline/f'{name}.csv'),strict=True):
                assert r['state']==prior['state']
        for name in ('500','250','lune','impact'):
            assert (current/f'{name}.csv').read_bytes()==(out/'base/4'/f'{name}.csv').read_bytes()
        print(arm,workers,'verified',flush=True)
    for name in ['500','250','lune','impact']:
        for ext in ['.csv','.kmr']:
            file = path/'4'/(name+ext)
            if file.exists():
                os.link(file,path/file.name)
