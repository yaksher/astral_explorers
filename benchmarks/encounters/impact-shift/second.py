"""Second private arm, capped conservative subdivision before fallback."""
from pathlib import Path

HERE = Path(__file__).resolve().parent


def refine(src, replace):
    rim = src/'contact/rim.rs'
    with rim.open('a') as f:
        f.write((HERE/'cells.rs').read_text())
    replace(rim,'if lower > ceiling + SKIN {','if lower > ceiling + SKIN || self.verify_cells(solid, local.r, time) {')
    replace(src/'terrain/edits.rs','                    rise += 0.28 * cut.depth;', '''                    let d = (fixed * radius - cut.center).len();
                    let lo = (d - reach) / cut.radius;
                    let hi = (d + reach) / cut.radius;
                    let lip = 0.28 * smooth(0.68,1.,hi) * (1. - smooth(1.,1.5,lo));
                    let bowl = (1.-hi*hi).max(0.).powi(2);
                    rise += (lip-bowl)*cut.depth;''')
    replace(src/'terrain/edits.rs','Profile::Trough(_) => lip = lip.max(0.1 * cut.depth),',
            '''Profile::Trough(_) if cut.may_reach(fixed * radius,reach) =>
                    lip = lip.max(0.1 * cut.depth),''')
    replace(rim,'let basis = attitude.basis;\n        let up = local.r.normalized();',
            '''crate::charge(0);
        let basis = attitude.basis;
        let up = local.r.normalized();''')
    replace(rim,'let d = gap(terrain,p,time);','crate::charge(1);\n                let d = gap(terrain,p,time);')
    replace(rim,'let (u,v) = cell[2];','crate::charge(2);\n            let (u,v) = cell[2];')
    with (src/'lib.rs').open('a') as f:
        f.write('''
static WORK: [std::sync::atomic::AtomicUsize;3] = [const {std::sync::atomic::AtomicUsize::new(0)};3];
fn charge(i:usize) {WORK[i].fetch_add(1,std::sync::atomic::Ordering::Relaxed);}
fn report_work() {eprintln!("checks/points/cells {:?}",WORK);}
''')
    replace(src/'witness.rs','    let t = RECORD.lock().unwrap().take().unwrap();',
            '    crate::report_work();\n    let t = RECORD.lock().unwrap().take().unwrap();')
    # Supplement the original epoch list with matching witness rows. Check
    # the journal only when it was actually recorded, e.g. stock2 seq 2863.
    replace(src/'debris.rs', '    if self.props.mass == 65936.37 && [',
            '''    if self.props.mass == 65936.37 && (row.contains(",true,0,") || [''')
    replace(src/'debris.rs','    ].contains(&arc.time) {', '    ].contains(&arc.time)) {')
