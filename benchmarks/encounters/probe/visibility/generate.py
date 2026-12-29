"""Create only a small, pinned overlay. No build, launch, or checkout mutation."""
import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
LEDGER = HERE.parent / 'ledger'
sys.path.insert(0, str(LEDGER))
from export import digest, need, source_id
from inject import patch

BASE = 'cf31ab1f2d39a854722c9e3f9229cc919b75b7a0'
SECOND = '11aca6172303521c064a8cff9a5b953b8a1c4ba4'
PLAN = '31f3925a71636216f538e054e9ced043fb52ef585266c67d8503b6423e5c6831'
FILES = ('src/debris_parallel.rs', 'src/debris.rs', 'src/intercraft.rs',
         'src/flight.rs', 'src/intercraft/rest.rs', 'examples/saturn_crash.rs',
         'examples/common/crash_trace.rs')


def blob(rev, path):
    return subprocess.check_output(['git', 'show', rev + ':' + path])


def pins(rev):
    need(rev == BASE, 'unexpected source')
    need(digest(HERE/'plan.md') == PLAN, 'protocol drift')
    for name in ('inject.py', 'observer.rs', 'export.py', 'reader.py'):
        need((LEDGER/name).read_bytes() == blob(BASE, 'benchmarks/encounters/probe/ledger/'+name),
             'ledger drift')
    for path in FILES:
        need(blob(BASE, path) == blob(SECOND, path), 'hooks changed: '+path)


def edit(path, *pairs):
    s = path.read_text()
    for old, new in pairs:
        need(s.count(old) == 1, f'unsupported anchor in {path}: {old}')
        s = s.replace(old, new)
    path.write_text(s)


def overlay(out):
    for name in FILES:
        need((out/name).read_bytes() == blob(BASE, name), 'modified export '+name)
    patch(out)
    src = out/'src'
    # Keep old hooks on source roster, cuts, decisions and refinements. Replace
    # only the old signal and join instrumentation. Oldest still has no report.
    edit(src/'debris_parallel.rs',
         ('if matches!(order,Order::Newest) { super::ledger::signal(i,guard.1.is_none()); }',
          'let was_empty = guard.1.is_none();'),
         ('            });\n            break;', '''            });
            if matches!(order, Order::Newest) {
                super::ledger::publish(i, was_empty, guard.1.unwrap());
            }
            break;'''),
         ('    if matches!(order,Order::Newest) { super::ledger::join(); }\n', ''),
         ('    let i = stop?;', '''    if matches!(order, Order::Newest) { super::ledger::join(pending.len()); }
    let i = stop?;'''))
    edit(src/'debris.rs',
         ('        while arc.time < target {', '        while arc.time < target {\n            ledger::entry();'),
         ('                ledger::replan();\n                if dt == 0. {',
          '                ledger::replan();\n                if dt == 0. {\n                    ledger::zero_replan();'),
         ('            if let Some(i) = stop {\n                ledger::stop(i);',
          '''            if parallel::active() { ledger::cleaned(); }
            if let Some(i) = stop {
                ledger::stop(i);'''))
    # Count and stamp use exactly the same source and the same data layout.
    path = src/'observer.rs'
    edit(path,
         ('Vec::with_capacity(1<<18)', 'Vec::with_capacity(1<<23)'),
         ('static CLAIM: Cell<u64> = const {Cell::new(0)};',
          'static CLAIM: Cell<Option<u64>> = const {Cell::new(None)};'),
         ('fn clock() -> u64 { EPOCH', '''fn clock() -> u64 {
    if !*STAMP.get().expect("missing observer mode") { return 0; }
    1 + EPOCH'''),
         ('        buffer.extend([code', '''        assert!(buffer.len()+5+values.len() <= buffer.capacity(), "ledger capacity");
        buffer.extend([code'''),
         ('        TICK.store(tick as u64,Relaxed);', '''        STAMP.get_or_init(|| match std::env::var("VIS_MODE").as_deref() {
            Ok("stamp") => true, Ok("count") => false, _ => panic!("bad VIS_MODE"),
        });
        TICK.store(tick as u64,Relaxed);'''),
         ('        for buf in logs {', '''        let mut records = 0_u64;
        for buf in logs {'''),
         ('                r=&r[n..];','                records += 1;\n                r=&r[n..];'),
         ('        w.flush().unwrap();', '''        writeln!(w,"Z,1,{},{},{}",u8::from(*STAMP.get().unwrap()),BATCH.load(Relaxed),records).unwrap();
        w.flush().unwrap();'''),
         ('    BATCH.fetch_add(1,Relaxed);','    open_batch(BATCH.fetch_add(1,Relaxed)+1);'),
         ('pub fn claim() {CLAIM.set(clock());}', '''pub fn claim() {
    assert!(CLAIM.replace(Some(clock())).is_none());
}'''),
         ("pub fn signal(i:usize,first:bool) {record(b'H', &[i as u64,clock(),first as u64]);}", ''),
         ("pub fn join() {record(b'Q', &[clock()]);}",
          "pub fn join(left:usize) {record(b'Q', &[clock(),left as u64]);}"),
         ('struct Detail {segments:', 'struct Detail {watch:Option<Watch>, segments:'),
         ('''    DETAIL.set(Some(Detail::default()));
    let claim=CLAIM.take();''', '''    let claimed = CLAIM.take();
    let watch = claimed.map(|_| {
        OUTPUT.with(|_| ()); // allocate once outside the queue lock and step loop
        assert!(pass == 0 && worker > 0 && i < 65535);
        Watch {generation:BATCH.load(Relaxed), slot:i as u64, ..Watch::default()}
    });
    DETAIL.set(Some(Detail {watch, ..Detail::default()}));
    let claim = claimed.unwrap_or(0);'''),
         ('        d.ground,d.reason,d.replan,limit.unwrap_or(0.).to_bits()]);', '''        d.ground,d.reason,d.replan,limit.unwrap_or(0.).to_bits()]);
    if let Some(w) = d.watch {
        assert_eq!(w.entries,d.segments);
        record(b'V', &[w.slot,w.entries,w.zero,w.at,w.token,w.seen]);
    }'''))
    with path.open('a') as f:
        f.write((HERE/'visibility.rs').read_text())
    # Keep the ordinary work output with an additional state column per tick.
    edit(out/'examples/probe_ledger.rs',
         ('surface_m_s,status"', 'surface_m_s,status,state"'),
         ('{:.3},{:.3},{:?}"', '{:.3},{:.3},{:?},{:016x}"'),
         ('            flight.status\n', '            flight.status, digest(&flight)\n'))


def generate(out, rev=BASE):
    pins(rev)
    need(shutil.disk_usage(out.parent).free > 1024**3 + 2*1024**2, 'disk reserve')
    out.mkdir()
    for name in FILES:
        path = out/name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(blob(BASE, name))
    overlay(out)
    data = dict(revision=BASE, comparison=SECOND, source=source_id(BASE), plan=PLAN,
                schema=1, files={str(p.relative_to(out)): digest(p)
                                 for p in sorted(out.rglob('*.rs'))})
    (out/'overlay.json').write_text(json.dumps(data, sort_keys=True, indent=2)+'\n')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('out', type=Path)
    generate(parser.parse_args().out)
