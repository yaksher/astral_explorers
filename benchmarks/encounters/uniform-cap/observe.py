"""Hook first witnesses and accepted rows in a private library-test archive."""
from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()
assert root == Path(__file__).resolve().parents[3] / 'dist/20-uniform-cap/source'
assert not (root/'.git').exists()
src = root / 'src/intercraft.rs'
code = src.read_text()


def after(pattern, probe):
    global code
    assert code.count(pattern) == 1, pattern
    code = code.replace(pattern, pattern+'\n'+probe)


after('    let relative = initial(h);',
      '''    rim_probe::initial(*a, *b, h, &initial);''')
after('    if align > 0.95 {', '        rim_probe::mark("parallel");')
after('''        && let Some(last) = slide_end(a.at(dt), b.at(dt), h, relative, dt)
    {''', '        rim_probe::mark("slide");')
after('                    let mut links = None;', '''
                    rim_probe::mark(match &approach {
                        SweepPlan::Uniform(_) => "uniform",
                        SweepPlan::Curved => "curved",
                        SweepPlan::Clear => "clear",
                    });
                    if slow { rim_probe::mark("slow"); }
                    if prior().is_some() { rim_probe::mark("prior"); }
                    if supported { rim_probe::mark("supported"); }
                    if one.projected || two.projected { rim_probe::mark("projected"); }''')
after('''                                hit => hit,
                            }
                        }
                    };''','                    rim_probe::cast(dt, &candidate);')
after('''                        Err(shorter) => {
                            self.stats.refinements += 1;''','''                            rim_probe::state("retry", world, dt, shorter);''')
after('''                                    grow_from_prefix &= t < dt / 16.;
                                }
                            }''','''                            rim_probe::state("commit", world, dt, t);''')
after('''        let before = self
            .stage_balance
            .as_ref()
            .map(|_| StageMotion::sample(world));''',
      '''        rim_probe::solved(world.time, &self.contacts);''')
after('                                self.resolve(world, world.time - start, t >= dt);',
      '''                                rim_probe::state("after", world, dt, t);''')
src.write_text(code+'\n#[cfg(test)]\n#[path="intercraft/rim_probe.rs"]\nmod rim_probe;\n')
(src.parent/'intercraft/rim_probe.rs').write_bytes(Path(__file__).with_name('rim_probe.rs').read_bytes())
