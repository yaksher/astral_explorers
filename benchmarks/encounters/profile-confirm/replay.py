"""Build a separate untimed checkpoint test outside the release sources and targets."""
import csv
import os
from pathlib import Path
import subprocess
import sys

root = Path(sys.argv[1]).resolve()
here = Path(__file__).resolve().parent
mission = here.parents[1] / 'mission'
examples = root/'source/examples'
out = root/'replay'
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
(out/'verify.rs').write_text(s)
with (here.parent/'high-speed/work/ticks.csv').open() as f:
    expected = [f"restore {r['case']} {r['tick']} {r['state']}" for r in csv.DictReader(f)]
assert len(expected) == 1562
reference = None
for arm in ('base', 'trial'):
    p = out / arm
    p.mkdir()
    args = (root/arm/'mission_replay.args').read_text().splitlines()
    args[2], args[4] = 'verify', str(out/'verify.rs')
    args[args.index('--out-dir') + 1] = str(p)
    assert all('profile-use=' not in a and 'profile-generate=' not in a for a in args)
    subprocess.run(args, check=True, timeout=160)
    for n in (1, 2, 4, 5):
        folder = p / str(n)
        env = dict(os.environ, ASTRAL_PHYSICS_THREADS=str(n), ASTRAL_KSP_PARTS='',
                   ASTRAL_STOCK_PARTS=str(root/'source/content/parts.toml'))
        result = subprocess.run([p/'verify', folder], env=env, capture_output=True, text=True, timeout=135)
        (p/f'{n}.err').write_text(result.stderr)
        rows = [r for r in result.stdout.splitlines() if ' ms p50=' not in r]
        (p/f'{n}.log').write_text('\n'.join(rows)+'\n')
        result.check_returncode()
        if reference is None:
            reference = rows
        assert rows == reference
        assert [r for r in rows if r.startswith('restore ')] == expected
        assert [r for r in rows if ' ContactGroup ' in r] == (mission/'contacts.txt').read_text().splitlines()
        for name in ('lune', 'closing', 'impact', 'formation', 'avoid'):
            assert (folder/f'{name}.kmr').read_bytes() == (mission/f'{name}.kmr').read_bytes()
        print(arm, n, '1562 restored paths', flush=True)
        for row in rows:
            if row.startswith(('verified ', 'lune touchdown=')):
                print(row)
