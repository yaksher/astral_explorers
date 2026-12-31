"""Private f34db77e archive. Complete the stock sweep before selecting an earlier row."""
import sys
from pathlib import Path

here=Path(__file__).resolve().parent
root=Path(sys.argv[1]).resolve()
assert root==here.parents[2]/'dist/20-rim-tick/source' and not (root/'.git').exists()
src=root/'src/intercraft.rs'
text=src.read_text()


def replace(old,new):
    global text
    assert text.count(old)==1,old
    text=text.replace(old,new)


def append(old,extra):
    replace(old,old+'\n'+extra)


shape=root/'src/encounter.rs'
shape.write_text(shape.read_text()+"""
#[cfg(test)]
impl Piece {
    pub(crate) fn arrival_disk(self) -> Option<(Vec3, f64, f64)> {
        let c = self.cylinder()?;
        (self.offset.len() < 1e-12).then_some((c.axis, c.half, c.radius))
    }
}
""")
append('                    let mut links = None;', '''
                    probe::tag(match &approach {
                        SweepPlan::Uniform(_) => "uniform",
                        SweepPlan::Curved => "curved",
                        SweepPlan::Clear => "clear",
                    });''')
append('                        SweepPlan::Uniform(pair) => {', '''
                            probe::observe(ids, x, y);''')
replace('                    let mut hit = match candidate {','''                    probe::cast(ids,start.time, dt, &candidate);
                    let mut hit = match candidate {''')
replace('                    match probe.and_then(|()| {','''                    probe::begin();
                    let stock = probe.and_then(|()| {''')
replace('''                    }) {
                        Err(shorter) => {''','''                    });
                    let mut verified = None;
                    let decision = if let Ok(first) = stock
                        && phase == Phase::Free && !long && !linked && !firing
                        && !rebound && warp.is_none() && burning==0
                        && let Some((row,prefix)) = probe::choose(self,world,&trial,dt,first)
                    {
                        let earlier = row.hit.time;
                        self.contacts.clear();
                        self.contacts.push(row);
                        verified = prefix;
                        Ok(earlier)
                    } else {
                        stock
                    };
                    match decision {
                        Err(shorter) => {''')
replace('''                                self.forward(world, step, warp);
                                trial = self.trial.take().unwrap();''','''
                                if let Some(prefix) = verified {
                                    *world = *prefix;
                                } else {
                                    self.forward(world, step, warp);
                                }
                                trial = self.trial.take().unwrap();''')
append('''                                    grow_from_prefix &= t < dt / 16.;
                                }
                            }''','''                            if world.time>start { probe::state("commit",world); }''')
append('    fn resolve(&mut self, world: &mut Flight, dt: f64, sustained: bool) {',
       '        probe::state("before", world);')
replace('        self.transmit(world, count);','''        probe::solved(world.time, &self.contacts);
        self.transmit(world, count);
        probe::state("transmitted", world);''')
append('        self.settle(world, mutual);', '        probe::state("after", world);')
src.write_text(text+'\n#[cfg(test)]\n#[path = "intercraft/probe.rs"]\nmod probe;\n')

# Reuse the earlier trace columns and dimension-free rotating-plane math only.
old=(root.parent/'probe.rs').read_text()
math=(here.parent/'rim-arrival/arrival.rs').read_text()
body=(here/'trial.rs').read_text()
code=(old[:old.index('// Reject a known')]+
      old[old.index('fn log('):old.index('fn point(')]+
      old[old.index('pub(super) fn state('):old.index('fn pause(')]
      .replace('    log(2, values.join', '    add_third(f,&mut values);\n    log(2, values.join')+
      math[math.index('fn clean('):math.index('pub(super) fn offer(')]+body)
header=next(s for s in old.splitlines() if '("poses","phase,' in s).strip()
code=code.replace('// POSE_HEADER',header.replace('iboz"', 'iboz,dcx,dcy,dcz,vcx,vcy,vcz,ncx,ncy,ncz,wcx,wcy,wcz,lcx,lcy,lcz"'))
(root/'src/intercraft/probe.rs').write_text(code)
