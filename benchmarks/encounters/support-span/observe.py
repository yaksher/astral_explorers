"""Add read-only observations to an isolated source archive."""
from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()
if root != Path(__file__).resolve().parents[3] / 'dist/20-support-span/source' or (root/'.git').exists():
    raise SystemExit('Use build.sh to prepare an isolated test archive')
src = root/'src'


def hook(file, pattern, after):
    code = (src/file).read_text()
    assert code.count(pattern)==1, pattern
    (src/file).write_text(code.replace(pattern,pattern+'\n'+after))


(src/'intercraft/span.rs').write_bytes(Path(__file__).with_name('span.rs').read_bytes())
with (src/'intercraft.rs').open('a') as f:
    f.write('\n#[cfg(test)]\n#[path="intercraft/span.rs"]\nmod span;\n')

# Record actual early return sites. Leave predicates, casts, trial geometry and decisions intact.
hook('swing.rs','''                && finish(last).dot(last.normal) < 0.
            {''','''                span::mark("aligned");
                span::path(self, dt, first, last, initial(first), finish(last),
                    [b.proxy.path.velocity - a.proxy.path.velocity, self.drift, self.cubic, self.quartic]);''')
hook('swing.rs','''        if let Some(last) = slide_end(x, y, h, relative, dt) {''',
     '''            span::mark("curved-slide");
            span::path(self, dt, h, last, relative, finish(last),
                [v, self.drift, self.cubic, self.quartic]);''')
hook('intercraft.rs','''    if align > 0.95 {''','''        span::mark("parallel");''')
hook('intercraft.rs','''        && let Some(last) = slide_end(a.at(dt), b.at(dt), h, relative, dt)
    {''','''        span::mark("uniform-slide");''')
hook('intercraft.rs','''                    let mut links = None;''',
     '''                    span::mark(match &approach {
                            SweepPlan::Curved => "curved", SweepPlan::Uniform(_) => "uniform",
                            SweepPlan::Clear => "clear",
                        });
                        if prior().is_some() { span::mark("prior"); }
                        if supported { span::mark("supported"); }
                        if one.projected || two.projected { span::mark("projected"); }''')
hook('intercraft.rs','''                                support_limit = support_limit.min(0.000119 / speed);''',
     '''                                span::mark("cap");''')
hook('intercraft.rs','''                        Cast::Hit(t) if t.time == 0. => {''',
     '''                            span::mark("simultaneous");''')
hook('intercraft.rs','''                        Err(shorter) => {
                            self.stats.refinements += 1;''',
     '''                            span::outer("retry", world, self, dt, shorter);''')
hook('intercraft.rs','''                                self.resolve(world, world.time - start, t >= dt);''',
     '''                                span::outer("after", world, self, dt, t);''')
hook('intercraft.rs','''                                // A new touch ends the unloaded motion. It cannot
                                // spend the motor's torque for the preceding gap.''',
     '''                                span::outer("accepted", world, self, dt, t);''')
