"""Single-job private observer of the original, unshortened fast_ground tests."""
import os
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
BASE = '04ffed92d58354c07bd4daaa8f0612dd26bc92c1'
sys.path.insert(0, str(HERE.parents[1] / 'strike/bed'))
import run_bed

def export(folder, observed, patch):
    base = folder / 'source'
    base.mkdir(parents=True)
    files = ['src', 'build.rs', 'Cargo.toml', 'Cargo.lock']
    archive = subprocess.check_output(['git', 'archive', BASE, *files], cwd=ROOT)
    subprocess.run(['tar', '-xf', '-'], cwd=base, input=archive, check=True)
    for name in ['benchmarks', 'content', 'examples', 'tests', 'native']:
        (base / name).symlink_to(ROOT / name, target_is_directory=True)
    call = 'let (response, accepted) = self.structure.respond('
    run_bed.edit(base / 'src/flight.rs', (call, """
                eprintln!("@arc {} {} {} {} {:?}", old.time, arc.time, old.body.mu(), force,
                    [old.local.r, old.local.v, self.attitude.basis.right,
                     self.attitude.basis.nose, props.center, torque, arc.local.r, self.attitude.momentum,
                     props.inertia.inverse.apply(Vec3::X), props.inertia.inverse.apply(Vec3::Y),
                     props.inertia.inverse.apply(Vec3::Z)]);
                """ + call),
        ('self.stress = response;\n                if accepted < elapsed {', """
                eprintln!("@end {}", accepted);
                self.stress = response;
                if accepted < elapsed {"""))
    step = 'stress.damping_loss += step.commit(h, x, v, a);'
    run_bed.edit(base / 'src/transient.rs', (step, """
            for i in 0..n {
                eprintln!("@flex {} {} {} {:?}", elapsed, h, i, [stack.members[i].center,
                    x[i].translation, x[i].rotation, v[i].translation, v[i].rotation,
                    a[i].translation, a[i].rotation]);
            }
            """ + step))
    close = 'self.apply_failures(&burned);\n        if burned != 0 {'
    wake = 'pub(super) fn wake(&mut self) {'
    run_bed.edit(base / 'src/ground.rs',
        (close, """eprintln!("@park {} {} {} {:?}", parked.epoch, target, burned != 0,
                [parked.position, parked.basis.right, parked.basis.nose, basis.right, basis.nose]);
        """ + close),
        (wake, wake + ' eprintln!("@wake {}", self.time);'))
    return base

if __name__ == '__main__':
    folder = Path(sys.argv[1]).resolve()
    os.environ['BED_OPT'] = '0'
    run_bed.export = export
    run_bed.build(folder, False, None)
    for case in ['slow', 'landing']:
        run_bed.capture(folder, folder / 'raw', case)
