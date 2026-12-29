"""Private counters only. Never use this source in timing comparisons."""
from pathlib import Path
import sys

root = Path(sys.argv[1])
if (root / ".git").exists():
    raise SystemExit("Use a diagnostic export")


def sub(file, marker, updated):
    p = root / file
    s = p.read_text()
    if s.count(marker) != 1:
        raise ValueError((file, marker, s.count(marker)))
    p.write_text(s.replace(marker, updated))


def pre(file, marker, code):
    sub(file, marker, code + "\n" + marker)


def wrap(file, marker, start, finish):
    p = root / file
    s = p.read_text()
    i = s.index("{", s.index(marker)) + 1
    j = s.index("\n    }", i)
    p.write_text(s[:i] + "\n" + start + "\nlet observed = (||{" + s[i:j] + "\n})();\n"
                 + finish + "\nobserved" + s[j:])


with (root / "src/lib.rs").open("a") as f:
    f.write("""
pub mod observer {
    use std::sync::{Mutex, Arc, atomic::{AtomicU64, Ordering::Relaxed}};
    use std::cell::Cell;
    type Row = [AtomicU64; 22];
    static ROWS: Mutex<Vec<Arc<Row>>> = Mutex::new(Vec::new());
    thread_local! {
        static COUNTS: Arc<Row> = {
            let a = Arc::new([const { AtomicU64::new(0) }; 22]);
            ROWS.lock().unwrap().push(a.clone());
            a
        };
        pub static STENCIL: Cell<bool> = const { Cell::new(false) };
        pub static SAME_EPOCH: Cell<Option<u64>> = const { Cell::new(None) };
    }
    pub fn add(n:usize, value:u64) {
        COUNTS.with(|r| r[n].store(r[n].load(Relaxed) + value, Relaxed));
    }
    pub fn flush() {
        let mut result = [0; 22];
        for row in ROWS.lock().unwrap().iter() {
            for (r,x) in result.iter_mut().zip(row.iter()) {
                *r += x.swap(0,Relaxed);
            }
        }
        eprintln!("calls,{:?}", result);
    }
}
""")
t = "src/terrain.rs"
e = "src/terrain/edits.rs"
p = "src/terrain/edits/patch.rs"
n = "src/terrain/edits/neighborhood.rs"
wrap(t, "pub(crate) fn normal(&self", """
    crate::observer::STENCIL.set(true);
    let begin = std::time::Instant::now();""", """
    crate::observer::add(0,1);
    crate::observer::add(1,begin.elapsed().as_nanos() as u64);
    crate::observer::STENCIL.set(false);
    if body==Body::Earth {
        crate::observer::add(2,1);
        let apron = Self::on_apron(body.rotation().carry(up,-time), 2.) && self.apron_edited();
        if apron {
            crate::observer::add(3,1);
            if observed==up.normalized() { crate::observer::add(4,1); }
        }
    }""")
wrap(t, "pub(crate) fn levels(&self", """
    let outer = !crate::observer::STENCIL.get();
    let begin = outer.then(std::time::Instant::now);""","""
    if let Some(begin) = begin {
        crate::observer::add(5,1);
        crate::observer::add(6,begin.elapsed().as_nanos() as u64);
        if crate::observer::SAME_EPOCH.replace(Some(time.to_bits()))==Some(time.to_bits()) {
            crate::observer::add(7,1);
        }
    }""")
pre(p,"let key = Key {", "crate::observer::add(8,1);")
pre(p,"return offset;", "crate::observer::add(9,1);")
pre(p,"table.snapshot = self.0.as_ref()", "crate::observer::add(10,1);")
batch = "fn edited_floors" in (root/e).read_text()
pre(e, "let mut depth = || {" if batch else "let bits = [unit.x, unit.y, unit.z]", "crate::observer::add(11+crate::observer::STENCIL.get() as usize,1);")
pre(e, "entry.depth" if batch else "return entry.depth;", "crate::observer::add(13+crate::observer::STENCIL.get() as usize,1);")
pre(e,"table.tiles.clear();", "crate::observer::add(15,1);")
pre(n,"let Some(bucket) = grid.cells", "crate::observer::add(16,1);")
pre(n,"let cut = journal.cuts[id as usize];", "crate::observer::add(17,1);")
pre(n,"let mut relief = Relief::default();", """
    let stencil = crate::observer::STENCIL.get() as usize;
    if tile.count==0 { crate::observer::add(18+stencil,1); }
    if tile.count>CAP { crate::observer::add(20,1); }
    else { crate::observer::add(21,tile.count as u64); }""")
for name, mark in [("saturn_crash","let ms = start.elapsed()"),("fast_work","let ns = if trace")]:
    pre("examples/"+name+".rs",mark,"astral_explorers::observer::flush();")
