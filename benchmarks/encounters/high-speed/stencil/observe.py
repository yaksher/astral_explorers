"""Instrument a private export of the candidate. Never time this build."""
from pathlib import Path
import sys

root = Path(sys.argv[1])
if (root / ".git").exists():
    raise SystemExit("Use an archive outside the live source tree")


def edit(file, marker, addition):
    path = root / file
    s = path.read_text()
    if s.count(marker) != 1:
        raise ValueError((file, marker))
    path.write_text(s.replace(marker, addition))


with (root / "src/lib.rs").open("a") as f:
    f.write("""
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
static WORK: [AtomicUsize; 9] = [const { AtomicUsize::new(0) }; 9];
fn count(i: usize, n: usize) { WORK[i].fetch_add(n, Relaxed); }
pub fn tiles() { eprintln!("tiles,{:?}", WORK.each_ref().map(|n| n.swap(0, Relaxed))); }
""")
p = "src/terrain/edits/neighborhood.rs"
edit(p, "if !safe(p.x)", """crate::count(0, 1);
        let original = journal.nearby(body, p).count();
        crate::count(1, original);
        if !safe(p.x)""")
edit(p, "Some(tile) if tile.key == key => tile,", """Some(tile) if tile.key == key => {
            crate::count(2, 1);
            tile
        },""")
edit(p, "for grid in &journal.grids {", """for grid in &journal.grids {
            crate::count(3, 1);""")
edit(p, "let cut = journal.cuts[id as usize];", """crate::count(4, 1);
                let cut = journal.cuts[id as usize];""")
edit(p, "let mut relief = Relief::default();", """if tile.count > CAP {
            crate::count(5, 1);
            crate::count(6, original);
        } else {
            crate::count(7, tile.count);
            crate::count(8, (tile.count == 0) as usize);
        }
        let mut relief = Relief::default();""")
edit(p, "if !safe(p.x) || !safe(p.y) || !safe(p.z) {", """if !safe(p.x) || !safe(p.y) || !safe(p.z) {
            crate::count(5, 1);
            crate::count(6, original);""")
for example, mark in [("saturn_crash", "let ms = start.elapsed()"), ("fast_work", "let ns = if trace")]:
    edit(f"examples/{example}.rs", mark, "astral_explorers::tiles(); " + mark)
