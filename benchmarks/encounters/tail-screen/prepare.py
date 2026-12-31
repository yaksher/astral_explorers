"""Insert observations into an isolated archive of 525f8ccf."""
from pathlib import Path
from hashlib import sha256
import shutil
import subprocess

HERE = Path(__file__).resolve().parent

if not __debug__ or Path.cwd().parent != HERE.parents[2] / 'dist/23-tail-screen':
    raise RuntimeError('Use build.sh to prepare the isolated diagnostic source.')


def edit(file, *pairs):
    path = Path(file)
    data = path.read_text()
    for old, new in pairs:
        if data.count(old) != 1:
            raise ValueError((old, data.count(old)))
        data = data.replace(old, new)
    path.write_text(data)


def before(old, code):
    return old, code + '\n' + old


def after(old, code):
    return old, old + '\n' + code

# Reuse the original release marker including full bincode, terrain and
# transient hashes. Use a stock example with its two clock reads removed.
marker = subprocess.check_output(['git', 'show', '4e203e94:benchmarks/encounters/crash-records/markers.rs'])
assert sha256(marker).hexdigest() == '1056768b11b52abc89fce5827196f2f9e73a55de92792b4060f2ad1ccea6ff4b'
Path('examples/common/markers.rs').write_bytes(marker)
shutil.copyfile(HERE / 'observer.rs', 'src/tail.rs')
edit('src/lib.rs', after('pub mod touch_joystick;', 'pub mod tail;'))
edit('examples/saturn_crash.rs',
     ('    time::Instant,', ''),
     before('fn main()', '#[path = "common/markers.rs"]\nmod markers;'),
     before('    let initial = flight.time;', '''    let dir = std::path::PathBuf::from(env::var_os("OUT").unwrap());
    let mut markers = std::io::BufWriter::new(
        std::fs::File::create_new(dir.join("markers.csv")).unwrap());
    astral_explorers::tail::ENABLED.store(true, std::sync::atomic::Ordering::Relaxed);'''),
     ('let start = Instant::now();', 'eprintln!("T {tick} {}", before.to_bits());'),
     ('let ms = start.elapsed().as_secs_f64() * 1000.;', '''let ms = 0.0_f64;
        eprintln!("U {} {}", flight.time.to_bits(), flight.encounters.trials);
        markers::write(&mut markers, tick, before, &flight);
        if tick == 0 || tick + 1 == ticks {
            std::fs::write(dir.join(format!("{tick}.ter")), flight.terrain().encode()).unwrap();
        }'''))

edit('src/debris.rs',
     after('        floor_limit: Option<f64>,\n    ) {', '''        self.observed_step(target, terrain, contact, floor_limit);
        crate::tail::finish(target, self.time, self.hull.onset());
    }

    fn observed_step(&mut self, target: f64, terrain: &Terrain,
        contact: Option<&intercraft::ContactLoad>, floor_limit: Option<f64>) {'''),
     before('            let trial = if trial.end == arc.time {', '''            crate::tail::split(dt > 0. && arc.time.to_bits() == target.to_bits(),
                self.hull.onset(), std::mem::size_of_val(&trial), std::mem::size_of_val(&rim));'''),
     before('            hit.touching.then_some((patch, hit))', '''            crate::tail::count(1, 1);
            crate::tail::count(2, hit.touching as usize);'''),
     before('        self.earthworks.extend(hit.terrain);', '        crate::tail::count(4, hit.terrain.is_some() as usize);'),
     before('            if folded {\n                self.apply_wear(arc.time, arc.world());', '''            if folded { crate::tail::count(3, 1); }'''),
     after('        if hit.damaged || folded {', '            crate::tail::count(3, 1);'),
     before('                let paired = participants.contains(first + i);', '                crate::tail::slot(i);'),
     before('        let mut rest = &mut self.debris[..];', '        let total = self.debris.len();'),
     ('        for piece in rest {\n            piece.step_to(earliest, &self.terrain);', '''        let base = total - rest.len();
        for (i, piece) in rest.iter_mut().enumerate() {
            crate::tail::slot(base + i);
            piece.step_to(earliest, &self.terrain);'''))
edit('src/debris_parallel.rs',
     before('        step(i, piece);', '        crate::tail::slot(i);'),
     before('    rayon_core::scope(|scope| {', '''    let join = crate::tail::Join::default();
    let work = || join.worker(work);'''),
     after('    let (pending, stop) = jobs.into_inner().unwrap();',
           '    join.report(matches!(order, Order::Newest), original.len(), stop);'))

edit('src/intercraft.rs',
     before('                let mut probe = self.advance_trial(world, &mut trial, step, warp, check);',
            '''                crate::record!("A {} {} {}", start.to_bits(), proposed, count);'''),
     before('                let step = if rebound {\n                    VehicleStep::Rebound(&mut until)',
            '                let proposed = until.to_bits();'),
     before('            let earlier = if probe_floor', '''            let eligible = until == trial.time && trial.time > world.time
                && trial.debris.len() == world.debris.len() && !trial.has_docks()
                && !world.companions.is_empty();
            crate::record!("B {} {} {} {} {} {}", trial.time.to_bits(), until.to_bits(),
                eligible as u8, (probe_floor && eligible) as u8, world.debris.len(),
                (0..world.debris.len()).map(|i| if self.participants.contains(
                    1 + world.companions.len() + i) { '1' } else { '0' }).collect::<String>());'''),
     after('            let Some(earlier) = earlier else { break };',
           '            crate::record!("E {}", earlier.to_bits());'),
     after('                let mut probe = self.advance_trial(world, &mut trial, step, warp, check);',
           '                let floor_stop = probe.is_err();'),
     after('                if trial.debris.len() != count && dt > 1e-6 {',
           '                    crate::record!("D roster {}", trial.time.to_bits());'),
     after('                if dt <= 0. || trial.debris.len() != count {',
           '                    crate::record!("D direct {}", trial.time.to_bits());'),
     before('                            if !progress {\n                                self.stats.limited = true;', '''                            crate::record!("D {} {} {} {}", if floor_stop { "floor" } else if probe.is_err() {
                                "rebound" } else { "sweep" }, trial_end, retry.to_bits(), limit.to_bits());'''),
     after('                            let retry = start + shorter;',
           '                            let trial_end = trial.time.to_bits();'),
     before('                            if t >= dt {\n                                let first = trial.companions.len();',
            '''                            crate::record!("D {} {} {}", if t >= dt { "full" }
                                else if start + t > start { "prefix" } else { "zero" },
                                trial.time.to_bits(), (start+t).to_bits());'''),
     before('                                let first = trial.companions.len();\n                                let carried =',
            '                                assert_eq!(world.time, start);'),
     after('                                self.forward(world, step, warp);',
           '                                crate::record!("R {}", world.time.to_bits());'))
