"""Apply the experiment to the archived intercraft module only."""
from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()
assert root == Path(__file__).resolve().parents[3] / 'dist/20-cap-patch/source'
assert not (root / '.git').exists()
src = root / 'src/intercraft.rs'
code = src.read_text()


def insert(needle, extra, before=False):
    global code
    assert code.count(needle) == 1, needle
    code = code.replace(needle, (extra+'\n'+needle) if before else (needle+'\n'+extra))


# Piggyback only on an already-local pair and keep the ordinary phase transitions.
insert('            allow_apart = false;', '''
            if phase == Phase::Free && start == began && start == 0.
                && warp.is_none() && !linked && !firing && burning == 0
                && !long && until > start && probe::trial()
                && probe::closing_patch(self, world)
            {
                self.resolve(world, 0., false);
                phase = Phase::Supported;
                continue;
            }''')
insert('    let relative = initial(h);', '    probe::initial(h, &initial, *a, *b);')
insert('    if align > 0.95 {', '        probe::tag("parallel");')
insert('''        && let Some(last) = slide_end(a.at(dt), b.at(dt), h, relative, dt)
    {''', '        probe::tag("slide");')
insert('                    let mut links = None;', '''
                    probe::tag(match &approach {
                        SweepPlan::Uniform(_) => "uniform",
                        SweepPlan::Curved => "curved",
                        SweepPlan::Clear => "clear",
                    });
                    if slow { probe::tag("slow"); }
                    if supported { probe::tag("supported"); }
                    if prior().is_some() { probe::tag("prior"); }''')
insert('                    let mut hit = match candidate {',
       '                    probe::cast(start.time, dt, &candidate);', True)
insert('''                                    grow_from_prefix &= t < dt / 16.;
                                }
                            }''', '                            probe::state("commit", world);')
insert('    fn resolve(&mut self, world: &mut Flight, dt: f64, sustained: bool) {',
       '        probe::state("before", world);')
insert('        self.transmit(world, count);',
       '        probe::solved(world.time, &self.contacts);', True)
insert('        self.transmit(world, count);', '        probe::state("transmitted", world);')
insert('        self.settle(world, mutual);', '        probe::state("after", world);')
src.write_text(code+'\n#[cfg(test)]\n#[path = "intercraft/probe.rs"]\nmod probe;\n')
(src.parent / 'intercraft/probe.rs').write_bytes(Path(__file__).with_name('probe.rs').read_bytes())
