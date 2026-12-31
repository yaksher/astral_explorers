"""Install the arrival experiment only in the archived f34db77e test tree."""
from pathlib import Path
import sys

here = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()
assert root == here.parents[2]/'dist/20-rim-arrival/source' and not (root/'.git').exists()
src = root/'src/intercraft.rs'
code = src.read_text()


def change(old, new):
    global code
    assert code.count(old)==1, old
    code = code.replace(old,new)


def append(old, extra):
    change(old,old+'\n'+extra)


# Read actual finite cylinders without exposing their internals to production.
shape = root/'src/encounter.rs'
shape.write_text(shape.read_text()+"""
#[cfg(test)]
impl Piece {
    pub(crate) fn arrival_disk(self) -> Option<(Vec3, f64, f64)> {
        let c = self.cylinder()?;
        (self.offset.len() < 1e-12).then_some((c.axis, c.half, c.radius))
    }
}
""")
append('                let dt = trial.time - start;', '''
                probe::permit(phase == Phase::Free && !linked && !firing
                    && burning==0 && warp.is_none() && !long && !rebound);''')
append('                        SweepPlan::Uniform(pair) => {', '''
                            if probe::permitted()
                                && !supported && previous.is_empty() && earliest == dt
                                && self.pairs.len()==1 && self.loaded.is_empty()
                                && self.pressures.is_empty() && self.reserved.is_none()
                                && !self.has_fold && self.contacts.is_empty()
                                && turns.iter().all(|s| !s.projected && !s.folded && !s.unloads
                                   && s.free.is_none() && s.flex_jump==0. && s.excursion==0.
                                   && s.air_dv.is_none() && s.burn==Vec3::ZERO)
                                && let Some(h) = probe::offer(start,end,ids,&pair,dt,&mut self.stats)
                            {
                                self.contacts.push(Constraint {
                                    features:[x.feature,y.feature],
                                    ..Constraint::new(ids,[x.slot,y.slot],h)
                                });
                                return Ok(h.time);
                            }''')
change('''                                self.forward(world, step, warp);
                                trial = self.trial.take().unwrap();''','''
                                if probe::pending() {
                                    let mut prefix = world.clone();
                                    self.forward(&mut prefix, step, warp);
                                    probe::confirm(world, &prefix, &mut self.contacts);
                                    *world = prefix;
                                } else {
                                    self.forward(world, step, warp);
                                }
                                trial = self.trial.take().unwrap();''')
append('''                                    grow_from_prefix &= t < dt / 16.;
                                }
                            }''','                            probe::state("commit", world);')
append('    fn resolve(&mut self, world: &mut Flight, dt: f64, sustained: bool) {',
       '        probe::state("before", world);')
append('                    let mut links = None;', '''
                    probe::tag(match &approach {
                        SweepPlan::Uniform(_) => "uniform",
                        SweepPlan::Curved => "curved",
                        SweepPlan::Clear => "clear",
                    });''')
change('                    let mut hit = match candidate {',
       '                    probe::cast(start.time, dt, &candidate);\n                    let mut hit = match candidate {')
change('        self.transmit(world, count);','''        probe::solved(world.time, &self.contacts);
        self.transmit(world, count);
        probe::state("transmitted", world);''')
append('        self.settle(world, mutual);','        probe::state("after", world);')
src.write_text(code+'\n#[cfg(test)]\n#[path = "intercraft/probe.rs"]\nmod probe;\n')

# Reuse only the earlier telemetry, checkpoint helper and CSV headers.
old = (root.parent/'probe.rs').read_text()


def extract(start, end):
    i = old.index(start)
    return old[i:old.index(end,i)]


helpers = (extract('//! Child','// Reject a known') +
           extract('#[derive(Default)]\nstruct Trace', 'pub(super) fn initial')
           .replace('    rim: bool,','    free: bool,\n    pending: bool,') +
           extract('pub(super) fn solved','fn launch(')
           .replace('if time == 0.','if time > 0.')
           .replace('TRACE.with_borrow(|l| l.anchor)','TRACE.with_borrow_mut(|l| l.anchor.take())'))
headers = extract('    let mut files=', '    let tank =').replace(
    '    ].map', '        ("proof","decision,start,dt,lower_mps,seed_s,seed_depth,lo_s,hi_s,lo_m,hi_m,margin_m,checks"),\n    ].map')
body = (here/'arrival.rs').read_text().replace('    // HEADERS', headers)
(root/'src/intercraft/probe.rs').write_text(helpers+body)
