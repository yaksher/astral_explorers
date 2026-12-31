"""Install only into a fresh git archive of the pinned physics source."""
from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()
if root != Path(__file__).resolve().parents[3] / 'dist/20-rest-pair/source' or (root / '.git').exists():
    raise SystemExit('The observer requires the isolated source archive made by build.sh')
src = root / 'src'

def replace(file, old, new):
    path = src / (file + '.rs')
    full = path.read_text()
    assert full.count(old) == 1, old
    path.write_text(full.replace(old, new))

def append(file, text):
    with (src / (file + '.rs')).open('a') as f:
        f.write(text)

append('ground', '\n#[path="ground/crater_coast.rs"]\nmod crater_coast;\n')
append('intercraft', '\n#[path="intercraft/observer.rs"]\npub(super) mod observer;\n')
(src / 'intercraft/observer.rs').write_bytes(Path(__file__).with_name('observer.rs').read_bytes())
(src / 'intercraft/trace.rs').write_text(
    (root / 'examples/common/crash_trace.rs').read_text().replace('astral_explorers::', 'crate::'))

# Copy the observation history with each trial and discard it with that trial.
# A test tags the two fragments only after the last roster change.
replace('debris', '    quiet: f64,', '''    quiet: f64,
    #[serde(skip)]
    pub(super) trace: Option<Vec<intercraft::observer::Record>>,''')
replace('debris', '    quiet,\n});', '    quiet,\n    trace,\n});')
replace('debris', '            quiet: 0.,', '            quiet: 0.,\n            trace: None,')
replace('debris', '            let terrain = terrain.for_contact(self.high_energy(arc));', '''
            let journal = terrain;
            let high = self.high_energy(arc);
            let terrain = journal.for_contact(high);''')
point = '            let settled = self.contact(&mut arc, dt, terrain, applied, measured, rim.as_ref());'
def record(phase):
    return '''            if self.trace.is_some() {
                let mut view = self.collider();
                view.pos = arc.world().r;
                view.vel = arc.world().v;
                let sample = intercraft::observer::sample("%s", &view, arc.time, terrain);
                let grid = intercraft::observer::grid("%s", &view, arc.time, journal);
                self.trace.as_mut().unwrap().push(sample);
                self.trace.as_mut().unwrap().extend(grid);
            }''' % (phase, phase)
selection = '''            if let Some(log) = self.trace.as_mut() {
                // The direct query inside solve_from is valid only on the full journal.
                log.push(intercraft::observer::Record::Selection(format!(
                    "{start},{},{high},{},{},{},{}", arc.time, journal.same_snapshot(terrain),
                    journal.same_snapshot(journal.for_contact(true)),
                    journal.revision(), journal.for_contact(true).revision())));
            }'''
replace('debris', point, '\n'.join([selection, record('free'), point, record('bed')]))
replace('contact', '    pub touching: bool,', '''    pub touching: bool,
    pub restitution: f64,
    pub diagnostic: Option<String>,''')
replace('contact', '        let mut result = Contact {', '''        let diagnostic = (time>=10. && body==Body::Earth).then(|| {
            // GroundPatch uses a tangent near the centre. Check the actual
            // cut under each material site returned by the contact traversal.
            let mut direct = f64::INFINITY;
            let mut substrate = f64::INFINITY;
            let mut tangent = f64::INFINITY;
            for point in &self.points {
                let at = local.r + basis.world(point.arm);
                let h = at.len() - body.radius();
                let n = at.normalized();
                direct = direct.min(h - terrain.levels(body,n,time).floor);
                substrate = substrate.min(h - terrain.for_contact(true).levels(body,n,time).floor);
                tangent = tangent.min((at - patch.offset).len() - body.radius());
            }
            format!("{},{},{continuous},{slow},{},{},{gap},{},{direct},{substrate},{tangent}",
                self.points.len(), self.points.iter().filter(|p| p.separating).count(),
                wall.is_some(), buildings.len(), (position-local.r).len())
        });
        let mut result = Contact {
            diagnostic,
            restitution: self.points.iter().map(|p| p.rebound).fold(0., f64::max),''')
point = '            hit.touching.then_some((patch, hit))'
replace('debris', point, '''            if let Some(trace) = &mut self.trace {
                trace.push(intercraft::observer::Record::Ground(format!(
                    "{},{},{},{},{},{},{}", arc.time, dt, hit.touching, hit.speed, hit.restitution, hit.supported,
                    hit.diagnostic.as_deref().unwrap_or("0,0,false,false,false,0,inf,0,inf,inf,inf")
                )));
            }
''' + point)
point = '        self.transmit(world, count);'
replace('intercraft', point, '''        let measured = observer::before(self, world, mutual, dt, sustained);
''' + point + '''
        if measured { observer::after(world, "kick"); }''')
point = '        self.settle(world, mutual);'
replace('intercraft', point, point + '''
        if measured { observer::after(world, "split"); }''')
point = '            let supported = self.contacts[mutual..real].iter().any(|c| c.ids[1] == id);'
replace('intercraft', point, point + '''
            let limit_log = if matches!(id, 10 | 11) && world.ship(id).is_none()
                && world.piece(id).trace.is_some() {
                Some(observer::limit(&view, arc, supported, &world.terrain))
            } else { None };''')
point = '                .wall_limits(arc, view.basis, center, view.gears, MAX_SHIFT, limit);'
replace('intercraft', point, point + '''
            if let Some(r) = limit_log { world.piece_mut(id).trace.as_mut().unwrap().push(r); }''')
