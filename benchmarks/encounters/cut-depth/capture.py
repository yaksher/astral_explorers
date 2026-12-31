"""Apply a supplemental observer to an archive of the dry model 457."""
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / 'impact-depth'))
import record

BASE = record.overlay
OUT = record.REPO / 'dist/21-cut-depth'


def change(code, old, new):
    assert code.count(old) == 1, (old, code.count(old))
    return code.replace(old, new)


def overlay(src):
    BASE(src)
    path = src / 'witness.rs'
    s = path.read_text()
    s = change(s, '    clock: Log,', '    audit: Log,\n    clock: Log,')
    s = change(s, '        clock: log(', '        audit: log("audit.csv",""),\n        clock: log(')
    s = change(s, 't.clock, t.shapes', 't.audit, t.clock, t.shapes')
    s = change(s, '        if phase == "accepted" || phase == "uncut" {', '''
        if (0.87..1.06).contains(&f.time) && (id==27 || id==29) {
            let entry=state(view.props.mass,view.pos,view.vel,view.spin,view.basis,
                            view.props.inertia.body,view.props.center);
            writeln!(s.audit,"{tick},{seq},pose,{},{phase},{id},{entry}",f.time).unwrap();
        }
        if phase == "accepted" || phase == "uncut" {''')
    s = change(s, '            for log in &view.hull.projections {', '''
            for log in &view.hull.projections {
                if let Some(entry)=log.strip_prefix('@') {
                    if phase=="accepted" && (id==27 || id==29) {
                        writeln!(s.audit,"{tick},{seq},step,{id},{entry}").unwrap();
                    }
                    continue;
                }
                if id!=27 && id!=29 { continue }''')
    s = change(s, '            if !detail {\n                continue;', '''
            if !detail || (tick >= 52 && id != 27 && id != 29) {
                continue;''')
    path.write_text(s + (HERE/'audit.rs').read_text())

    path = src/'debris.rs'
    s = path.read_text()
    s = change(s, '            let log_len = self.hull.projections.len();',
               (HERE/'steps.rs').read_text()+'\n            let log_len = self.hull.projections.len();')
    a = s.index('    if self.props.mass == 65936.37 && [')
    b = s.index('        for byte in full.encode()', a)
    s = s[:a]+'''    if audit_step && self.props.mass == 23450.73 {
''' + s[b:]
    anchor = '            // Only an unpublished sweep can stop here.'
    s = change(s,anchor,'''
            if audit_step {
                let ground=read_state(self,arc);
                self.hull.projections.push(format!("@ground,{},{dt},{high},{ground}",arc.time));
            }
''' + anchor)
    path.write_text(s)
    path = src/'contact.rs'
    s = change(path.read_text(), 'if gap < -0.001 || (local.r - unprojected).len() > 0.001 {',
               'if (0.87..1.06).contains(&time) {')
    path.write_text(s)

    path = src/'swing.rs'
    s=path.read_text()
    anchor='''                return if until < dt {
                    Cast::Clear
                } else {
                    Cast::Hit(Touch {
                        time: dt,
                        penetration: -gap,'''
    s=change(s,anchor,'''                witness::route("loaded",first.normal.dot(last.normal),
                                    initial(first).dot(first.normal),first.penetration);
'''+anchor)
    anchor='        if let Some(last) = slide_end(x, y, h, relative, dt) {'
    s=change(s,anchor,anchor+'''
            witness::route("curved-slide",h.normal.dot(last.normal),
                           relative.dot(h.normal),h.penetration);''')
    path.write_text(s)
    path=src/'intercraft.rs'
    s=path.read_text()
    for anchor, hook in [
        ('        if until < dt || (end(last).dot(last.normal) >= -1e-5 && last.penetration <= SLOP) {',
         '        witness::route("uniform-slide",h.normal.dot(last.normal),relative.dot(h.normal),h.penetration);'),
        ('                    let candidate = match approach {',
         '                    witness::route("ordinary",0.,0.,0.);'),
        ('                                if earliest < dt {\n                                    continue;\n                                }\n                                Touch { time: dt, ..last }',
         '                                witness::route("unresolved",first.normal.dot(last.normal),initial(first).dot(first.normal),-gap);'),
        ('                            match encounter::sweep(u, v, 0.) {',
         '                            witness::route("support-limit",0.,-speed,t.penetration);'),
        ('                    if hit.time < earliest - 1e-10 {',
         '''                    if ids==[27,29] {
                        witness::cast(start.time,dt,hit,supported,[one.projected,two.projected],
                            !previous.is_empty(),links.is_some(),earliest,support_limit,
                            -finish(hit).dot(hit.normal));
                    }'''),
        ('        witness::sample(world,"solve",dt,&self.contacts[..mutual]);',
         '''        witness::constraints(world,"velocity",dt,&self.contacts,mutual,
                             &self.motion,iterations,sustained);'''),
        ('        separation::preserve_spin(world, &self.contacts, mutual, &mut self.motion);',
         '''        witness::constraints(world,"split",0.,&self.contacts,mutual,
                             &self.motion,12,false);'''),
    ]:
        s=change(s,anchor,hook+'\n'+anchor)
    path.write_text(s)
    (path.parent.parent.parent.parent/'swing.sha256').write_text(
        record.sha(src/'swing.rs')+'  swing.rs\n')


def main():
    action,name=sys.argv[1:]
    folder=(OUT/name).resolve()
    assert folder.parent==OUT
    OUT.mkdir(parents=True,exist_ok=True)
    (OUT/'.gitignore').write_text('*\n')
    if action=='build':
        record.overlay=overlay
        record.build('after',folder)
    elif action=='run':
        record.run('after',folder,'0,27,28,29,30,31,32,33,34,52,53,54,55,56,57,58,59,60,61,62')
        for v in [250,500]:
            a,b=[folder/f'{v}-{n}'/'audit.csv' for n in [1,4]]
            assert record.sha(a)==record.sha(b)
    else:
        raise ValueError(action)


if __name__=='__main__':
    main()
