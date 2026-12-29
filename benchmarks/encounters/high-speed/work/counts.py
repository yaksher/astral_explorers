"""Record cache demand per outer step in an isolated source export."""
from pathlib import Path
import sys

root = Path(sys.argv[1])
if (root / ".git").exists():
    raise SystemExit("Use an archive, not the live checkout")


def before(source, marker, insertion):
    path = root / source
    s = path.read_text()
    if s.count(marker) != 1:
        raise ValueError((path, marker, s.count(marker)))
    path.write_text(s.replace(marker, insertion + "\n" + marker))


with (root / "src/lib.rs").open("a") as f:
    f.write("""
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
static WORK: [AtomicUsize; 6] = [const { AtomicUsize::new(0) }; 6];
fn count(i: usize) { WORK[i].fetch_add(1, Relaxed); }
pub fn dump() { eprintln!("work,{:?}", WORK.each_ref().map(|n| n.swap(0, Relaxed))); }
""")

edit = "src/terrain/edits.rs"
plane = "src/terrain/edits/patch.rs"
depth = "struct Table {" in (root / edit).read_text()
before(edit, "let depth = CACHE.with_borrow_mut", "crate::count(0);")
before(edit, "let (depth, _) = self.relief(body, unit, 0.);", "crate::count(1);")
before(edit, "table.snapshot = Arc::downgrade" if depth else "cache[i] = Some(Entry {",
       "crate::count(2);")
before("src/contact.rs", "let body = arc.body;\n        Self {\n            body,\n            offset: terrain.tangent_offset" if (root / plane).exists()
       else "let body = arc.body;\n        let up = arc.r.normalized();", "crate::count(3);")
if (root / plane).exists():
    before(plane, "return offset;", "crate::count(4);")
    before(plane, "table.snapshot = self.0.as_ref().map(Arc::downgrade);", "crate::count(5);")
before("examples/saturn_crash.rs", "let ms = start.elapsed()", "astral_explorers::dump();")
before("examples/fast_work.rs", "let ns = if trace", "astral_explorers::dump();")
