"""Fail-closed source edits, used exclusively in a new git archive."""
from pathlib import Path
from export import HERE, need


def patch(root):
    need(not (root/'.git').exists() and not (root/'target').exists(), 'use a fresh archive')
    def edit(file, *pairs):
        path=root/'src'/file
        s=path.read_text()
        for key,new in pairs:
            need(s.count(key)==1, f'unsupported source in {file}: {key!r}')
            s=s.replace(key,new)
        path.write_text(s)

    (root/'src/observer.rs').write_bytes((HERE/'observer.rs').read_bytes())
    edit('flight.rs',
         ('    pad_mass: f64,','    #[serde(skip)]\n    ledger_ship: usize,\n    pad_mass: f64,'),
         ('    pad_mass,\n','    ledger_ship,\n    pad_mass,\n'),
         ('            pad_mass: report.mass,','            ledger_ship: 0,\n            pad_mass: report.mass,'))
    edit('intercraft/rest.rs',('pub(super) fn involves(', 'pub(in crate::flight) fn involves('))
    edit('debris_parallel.rs',
         ('static POOL:', 'pub(super) static POOL:'),
         ('Order::Newest => pending.next_back(),',
          'Order::Newest => pending.next_back().inspect(|_| super::ledger::claim()),'),
         ('            let first = guard.1.unwrap_or(i);','''            if matches!(order,Order::Newest) { super::ledger::signal(i,guard.1.is_none()); }
            let first = guard.1.unwrap_or(i);'''),
         ('    // Restore precisely','    if matches!(order,Order::Newest) { super::ledger::join(); }\n    // Restore precisely'))
    edit('debris.rs',
         ('pub(super) use parallel::workers;', '''pub(super) use parallel::workers;
#[path = "observer.rs"]
pub(super) mod ledger;'''),
         ('    born_at: f64,','    #[serde(skip)]\n    ledger_tag: u64,\n    born_at: f64,'),
         ('    born_at,\n','    ledger_tag,\n    born_at,\n'),
         ('            born_at: p.time,','            ledger_tag: 0,\n            born_at: p.time,'),
         ('        Self::assemble(&parent, mask, feed, shared)', '''        let mut d = Self::assemble(&parent, mask, feed, shared);
        d.ledger_tag=ledger::cut(&d,f.ledger_ship,0,row,mask,shared,false);
        d'''),
         ('            others.push(piece);','''            piece.ledger_tag=ledger::cut(&piece,0,self.ledger_tag,0,mask,&cuts.shared,false);
            others.push(piece);'''),
         ('        survivor.born_at = self.born_at;', '''        survivor.born_at = self.born_at;
        survivor.ledger_tag=ledger::cut(&survivor,0,self.ledger_tag,0,&keep,&cuts.shared,true);'''),
         ('                piece.step_piece(self.time, &self.terrain, None, paired.then_some(self.time));',
          '''                ledger::job(i,piece,self.time,0,paired.then_some(self.time),
                    |piece| piece.step_piece(self.time, &self.terrain, None, paired.then_some(self.time)));'''),
         ('            if let Some(i) = stop {\n                let piece = &self.debris[i];',
          '            if let Some(i) = stop {\n                ledger::stop(i);\n                let piece = &self.debris[i];'),
         ('                piece.step_to(earliest, &self.terrain);\n                earliest = earliest.min(piece.time);',
          '''                ledger::job(i,piece,earliest,1,None,|p|p.step_to(earliest, &self.terrain));
                earliest = earliest.min(piece.time);'''),
         ('                piece.step_piece(self.time, &self.terrain, None, Some(limit));',
          '''                ledger::job(i,piece,self.time,2,Some(limit),
                    |p|p.step_piece(self.time, &self.terrain, None, Some(limit)));'''),
         ('                if accepted < dt {','                if accepted < dt {\n                    ledger::shortened();'),
         ('            let applied = burn.direction * burn.force;', '''            ledger::segment(changed,boundary==Some(Boundary::Ground));
            let applied = burn.direction * burn.force;'''),
         ('                self.plan_engines();\n                if dt == 0. {','''                self.plan_engines();
                ledger::replan();
                if dt == 0. {'''),
         ('                if self.destroyed() {\n                    self.body = arc.body;', '''                if self.destroyed() {
                    ledger::exit(1);
                    self.body = arc.body;'''),
         ('            if boundary == Some(Boundary::Pressure) {','            if boundary == Some(Boundary::Pressure) {\n                ledger::exit(2);'),
         ('                && self.strike_terrain(arc, terrain)\n            {', '''                && self.strike_terrain(arc, terrain)
            {
                ledger::exit(3);'''),
         ('                && (arc.time >= limit || self.hull.onset() == arc.time)\n            {', '''                && (arc.time >= limit || self.hull.onset() == arc.time)
            {
                ledger::exit(4);'''),
         ('                || (arc.time < target && self.open_releases() > burning)\n            {','''                || (arc.time < target && self.open_releases() > burning)
            {
                ledger::exit(if ground_damage::interrupts(&self.earthworks, target - self.time > CONTROL_DT + 1e-9) {5}
                    else if self.failed() {6} else {7});'''),
         ('            if settled {\n                self.body = arc.body;', '''            if settled {
                ledger::exit(8);
                self.body = arc.body;'''),
         ('            if self.breakup_due(arc, terrain) {','            if self.breakup_due(arc, terrain) {\n                ledger::exit(9);'))
    edit('intercraft.rs',
         ('                probe.step_to(time, &world.terrain);','''                probe.step_to(time, &world.terrain);
                debris::ledger::refine(id,time,probe);'''),
         ('                trial.probe_floor(world, &self.participants)?','''                debris::ledger::begin(world,trial,&self.participants);
                let observed=trial.probe_floor(world,&self.participants);
                debris::ledger::done(observed);
                observed?'''),
         ('                let step = if rebound {','''                debris::ledger::trial(start,until,self.stats.refinements>0);
                let step = if rebound {'''),
         ('                let mut probe = self.advance_trial(world, &mut trial, step, warp, check);','''                let mut probe = self.advance_trial(world, &mut trial, step, warp, check);
                debris::ledger::result(trial.time,probe);'''),
         ('                if trial.debris.len() != count && dt > 1e-6 {','''                if trial.debris.len() != count && dt > 1e-6 {
                    debris::ledger::outcome(1,dt*0.5);'''),
         ('                if dt <= 0. || trial.debris.len() != count {','''                if dt <= 0. || trial.debris.len() != count {
                    debris::ledger::outcome(2,trial.time);'''),
         ('                            if !progress {\n                                self.stats.limited = true;', '''                            debris::ledger::outcome(if !progress {3} else if probe.is_err(){4}else{5},limit);
                            if !progress {
                                self.stats.limited = true;'''),
         ('                        Ok(t) => {\n                            if t >= dt {','''                        Ok(t) => {
                            debris::ledger::outcome(if t>=dt {6} else if start+t>start {7} else {8},start+t);
                            if t >= dt {'''))
    # No changes to the canonical example. In a probe-only copy, bracket each
    # simulation call and remove its whole-step clock measurement.
    s=(root/'examples/saturn_crash.rs').read_text()
    key='''        let start = Instant::now();
        flight.step(DT);
        let ms = start.elapsed().as_secs_f64() * 1000.;'''
    need(s.count(key)==1 and s.count('    eprintln!(\n        "{mode} {value}')==1,'unsupported scene')
    s=s.replace(key,'''        flight.ledger_begin(tick);
        flight.step(DT);
        flight.ledger_world(1);
        let ms = 0.0_f64;''').replace('    eprintln!(\n        "{mode} {value}', '    Flight::ledger_flush();\n    eprintln!(\n        "{mode} {value}')
    (root/'examples/probe_ledger.rs').write_text(s)


def census(root):
    """One append after each parallel probe. No hook in a worker or claim."""
    path=root/'src/debris_parallel.rs'
    key='    let (pending, stop) = jobs.into_inner().unwrap();'
    s=path.read_text()
    need(s.count(key)==1,'unsupported join point')
    s=s.replace(key,key+'''
    if matches!(order, Order::Newest) {
        AUDIT.lock().unwrap().push((target.to_bits(), original.len(), pending.len(), stop));
    }''')
    path.write_text(s+'''
static AUDIT: Mutex<Vec<(u64, usize, usize, Option<usize>)>> = Mutex::new(Vec::new());
impl super::Flight {
    pub fn dump_counts() {
        use std::io::Write;
        let path=std::env::var_os("PROBE_ROWS").unwrap();
        let mut w=std::io::BufWriter::new(std::fs::File::create_new(path).unwrap());
        for &(target,n,left,stop) in AUDIT.lock().unwrap().iter() {
            writeln!(w,"{target},{n},{left},{}",stop.map_or(-1,|i|i as i64)).unwrap();
        }
        w.flush().unwrap();
    }
}
''')
    s=(root/'examples/saturn_crash.rs').read_text()
    key='''        let start = Instant::now();
        flight.step(DT);
        let ms = start.elapsed().as_secs_f64() * 1000.;'''
    end='    eprintln!(\n        "{mode} {value}'
    need(s.count(key)==s.count(end)==1,'unsupported scene')
    s=s.replace(key,'        flight.step(DT);\n        let ms = 0.0_f64;').replace(end,'    Flight::dump_counts();\n'+end)
    (root/'examples/probe_ledger.rs').write_text(s)
