"""Extend the approved observer in private scratch. Preserve its first-sweep and solve hooks."""
from pathlib import Path
import subprocess
import sys

here = Path(__file__).resolve().parent
old = here.parent/'rim-tick'
s = Path(sys.argv[1]).resolve()
assert s == here.parents[2]/'dist/20-rim-coast/source'
d = s.parent
helper = (old/'observe.py').read_text().replace('20-rim-tick','20-rim-coast')
helper = helper.replace('here=Path(__file__).resolve().parent', 'here=Path(sys.argv[2]).resolve()')
helper = helper.replace("body=(here/'trial.rs')", "body=(root.parent/'trial.rs')")
(d/'compose.py').write_text(helper)
code = (old/'trial.rs').read_text()


def swap(before, after):
    global code
    assert code.count(before) == 1, before
    code = code.replace(before, after)


swap('    f.contacts = Workspace::default();\n', '')
swap('span + 0.00005', 'span + CONTROL_DT + 0.00005')
swap('    let pair = UniformSweep::new', '''    // Bound the change in either centre projection, the moving rim and
    // the receiving plane. A certified gap needs no additional cast.
    let drift = (arc.mover.velocity - arc.target.velocity).len();
    let length = (arc.target.center - arc.mover.center).len() + drift * span;
    let radius = arc.height + arc.radius;
    let speed = drift + radius * arc.mover.spin.len()
        + (radius + length) * arc.target.spin.len();
    if gap > speed * span + 0.5e-5 * span * span + encounter::TOL {
        return Err("far");
    }
    let pair = UniformSweep::new''')
swap('for _ in 0..2 {\n        if let Some(restore) = resume {', '''for k in 0..3 {
        TRACE.with_borrow_mut(|t| t.used = false);
        if k == 1 && let Some(restore) = resume {''')
swap('    records: Vec<(usize, String)>,','''    records: Vec<(usize, String)>,
    saved: Vec<u8>,''')
swap('                run = session.run().clone();', '''                TRACE.with_borrow_mut(|t| t.saved = bytes);
                run = session.run().clone();''')
swap('            for (name, offset, gap, speed, axis, sign) in [', '''            let g = 0.01039585;
            for (name, offset, gap, speed, axis, sign) in [''')
i = code.index('                ("center",')
j = code.index('            ] {',i)
code = code[:i]+'''                ("center", 0., g, 0., Vec3::Z, direction),
                ("toward", 0.00025, g, 0., Vec3::Z, direction),
                ("reverse", -0.00025, g, 0., Vec3::Z, direction),
                ("outside", -0.0146405, g, 0., Vec3::Z, direction),
                ("opening", 0., g, 1., Vec3::Z, direction),
                ("still", 0., g, 0., Vec3::Z, 0.),
                ("axial", 0., g, 0., Vec3::X, direction),
                ("third", 0., g, 0., Vec3::Z, direction),
''' + code[j:]
swap('let mut reference = None;', '''let mut reference = None;
                let mut clear_save = Vec::new();''')
swap('"center" | "toward" | "flush"', '"center" | "toward" | "reverse"')
swap('base.time + 2. * CONTROL_DT','base.time + 3. * CONTROL_DT')
swap('                    let identical = reference', '''                    if arm == "stock" {
                        clear_save = resumed.saved.clone();
                        let saved = out.join(format!("{name}-{id}-{sign}.kss"));
                        File::create_new(saved).unwrap().write_all(&clear_save).unwrap();
                    }
                    let clear = reference.as_ref().is_none_or(|bytes: &Vec<Vec<u8>>| bytes[0] == states[0]);
                    let identical = reference''')
swap('stock_bytes,paused_bytes,uninterrupted_trace','stock_bytes,paused_bytes,uninterrupted_trace,clear_bytes,clear_save')
swap('"{key},{},{},{},{}"', '"{key},{},{},{},{},{},{}"')
swap('usize::from(same)\n','''usize::from(same),
                        usize::from(clear),
                        usize::from(!clear_save.is_empty() && resumed.saved == clear_save)
''')
# Record stock prefixes and the actual support and TOL searches separately
# from game counter charges. A query at skin TOL need not be a true hit.
swap('    saved: Vec<u8>,','''    saved: Vec<u8>,
    support: usize,
    exact: usize,
    forwards: usize,''')
swap('pub(super) fn begin() {', '''pub(super) fn query(skin:f64) {
    TRACE.with_borrow_mut(|t| {
        if skin == encounter::TOL { t.exact += 1; } else { t.support += 1; }
    });
}
pub(super) fn prefix() {
    TRACE.with_borrow_mut(|t| t.forwards+=1);
}
pub(super) fn begin() {''')
swap('t.used = false','{t.used = false; t.exact=0; t.support=0; t.forwards=0;}')
swap('        let s = sim.encounters;', '''        let (support,exact,forwards) = TRACE.with_borrow(|t| (t.support,t.exact,t.forwards));
        let s = sim.encounters;''')
swap('{},{}",\n                sim.time,\n                sim.contacts.first_push','{},{},{support},{exact},{forwards}",\n                sim.time,\n                sim.contacts.first_push')
swap('stop,events,bytes"', 'stop,events,bytes,support,exact,forwards"')
(d/'trial.rs').write_text(code)
subprocess.run([sys.executable,'-B',str(d/'compose.py'),str(s),str(here)],check=True)
p = s/'src/intercraft.rs'
code = p.read_text()
swap('let sweep = |skin| pair.cast(until, skin);','let sweep = |skin| {probe::query(skin); pair.cast(until, skin)};')
swap('self.forward(world, step, warp);','probe::prefix(); self.forward(world, step, warp);')
p.write_text(code)
# Check the sampled face against its actual nose. An unimpeded opening
# control rotates 0.05 rad in three ticks while the world axes stay fixed.
p = s/'src/intercraft/probe.rs'
code = p.read_text()
swap('axis.dot(n) > 0.999', 'axis.dot(n)>0. && (axis-v.basis.nose).len()<1e-12')
p.write_text(code)
