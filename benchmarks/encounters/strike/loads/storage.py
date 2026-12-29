"""Count trial storage use in an isolated export. Never linked to the pilot."""
from pathlib import Path
import sys

root = Path(sys.argv[1])
if (root / ".git").exists():
    raise ValueError(root)
thermal = root / "src/thermal.rs"
example = root / "examples/saturn_crash.rs"


def insert(path, key, extra):
    text = path.read_text()
    if text.count(key) != 1:
        raise ValueError(key)
    path.write_text(text.replace(key, extra + "\n" + key))


with (root / "src/lib.rs").open("a") as f:
    f.write("""
pub mod storage_probe {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static COUNTS: [AtomicU64; 9] = [const { AtomicU64::new(0) }; 9];
    pub fn increment(i: usize) { COUNTS[i].fetch_add(1, Relaxed); }
    pub fn flush() -> [u64; 9] { COUNTS.each_ref().map(|v| v.swap(0, Relaxed)) }
}
""")
insert(thermal, "self.predict_with(0, fuel, exposure, window, |n| storage.buffer(n))",
       "crate::storage_probe::increment(0);")
insert(thermal, "if n <= self.small.len() {", """
    crate::storage_probe::increment(match n { 0..=4 => n+1, 5..=32 => 6, _ => 7 });
    if n > 32 && self.larger.as_ref().is_none_or(|t| t.len() < n) {
        crate::storage_probe::increment(8);
    }""")
insert(example, "for tick in 0..ticks {", """
    astral_explorers::storage_probe::flush();
    eprintln!("tick,calls,n0,n1,n2,n3,n4,n5_32,n33_plus,heap_buffers");""")
insert(example, "let ms = start.elapsed()", """
    let counts = astral_explorers::storage_probe::flush();
    eprint!("{tick}");
    for n in counts { eprint!(",{n}"); }
    eprintln!();""")
