"""Apply count-only hooks to an isolated archive of the pinned game."""
from pathlib import Path
import shutil
import sys

here = Path(__file__).resolve().parent
src = Path("src")
edits = src / "terrain/edits"
probe = "crate::terrain::probe::"


def patch(file, changes):
    text = file.read_text()
    for a, b in changes:
        if text.count(a) != 1:
            raise ValueError((file, a, text.count(a)))
        text = text.replace(a, b)
    file.write_text(text)


shutil.copyfile(here / "probe.rs", edits / "probe.rs")
patch(src / "terrain.rs", [("mod edits;", "mod edits;\npub(crate) use edits::probe;")])
file = edits.with_suffix(".rs")
old = file.read_text().split("    fn candidates(", 1)[1].split("\n}", 1)[0]
patch(file, [
    ("mod basins;", "mod basins;\npub(crate) mod probe;"),
    ("struct Bucket {", "struct Bucket {\n    probe_key: [i32; 3],"),
    ("cell.push(&self.cuts);", """cell.probe_key = [i,j,k];
                    cell.push(&self.cuts);
                    probe::pushed(cell);"""),
    ("    fn candidates(" + old, ""),
    ("b.candidates(p, 0.)", "probe::walk(b, p, 0., probe::Kind::Point, &self.cuts)"),
    ("journal.cuts[i] = merged;", "probe::add(|r| r.extensions += 1); journal.cuts[i] = merged;"),
    ("Arc::make_mut(self.0.get_or_insert_with(Arc::default)).push(cut);",
     "probe::add(|r| r.pushes += 1); Arc::make_mut(self.0.get_or_insert_with(Arc::default)).push(cut);"),
    ("out: &mut Relief) {", "out: &mut Relief, cached: bool) {"),
    ("!self.may_reach(p, 0.)", "!probe::reach(self, p, 0., cached)"),
    (".sample(p, spacing, &mut relief)", ".sample(p, spacing, &mut relief, false)"),
    ("let edit = CACHE.with_borrow_mut", "probe::add(|r| r.levels += 1); let edit = CACHE.with_borrow_mut"),
    ("return *entry;", "probe::add(|r| r.level_hits += 1); return *entry;"),
    (".unwrap_or_else(|| self.relief(body, unit, 0.))",
     ".unwrap_or_else(|| { probe::add(|r| r.fallback += 1); self.relief(body, unit, 0.) })"),
])
patch(edits / "basins.rs", [
    ("b.candidates(self.center, reach)", "super::probe::walk(b, self.center, reach, super::probe::Kind::Flood, &[])"),
])
patch(edits / "neighborhood.rs", [
    ("use super::{Body,", "use super::{probe, Body,"),
    ("let [_, x, y, z] = key;", "probe::add(|r| r.tile_gathers += 1); let [_, x, y, z] = key;"),
    ("bucket.candidates(center, PAD)", "probe::walk(bucket, center, PAD, probe::Kind::Tile, &journal.cuts)"),
    ("cut.may_reach(center, PAD)", "probe::reach(cut, center, PAD, false)"),
    ("if tile.count > CAP {", "if tile.count > CAP { probe::add(|r| r.overflow += 1);"),
    ("|| !safe(p.z) {", "|| !safe(p.z) { probe::add(|r| r.unsafe_point += 1);"),
    ("journal.cuts[id as usize].sample(p, 0., &mut relief);", """probe::add(|r| r.cached_ids += 1);
            journal.cuts[id as usize].sample(p, 0., &mut relief, true);"""),
])
patch(edits / "sweep.rs", [
    ("use super::{Body,", "use super::{probe, Body,"),
    ("if self.0.is_none() {", "probe::add(|r| r.slopes += 1); if self.0.is_none() {"),
    ("if travel > 0.5 ||", "probe::add(|r| r.bends += 1); if travel > 0.5 ||"),
    ("bucket.candidates(p, reach)", "probe::walk(bucket, p, reach, probe::Kind::Slope, cuts)"),
    ("bucket.candidates(p, span + 2.)", "probe::walk(bucket, p, span + 2., probe::Kind::Bend, cuts)"),
    ("cut.may_reach(p, reach)", "probe::reach(cut, p, reach, false)"),
    ("cut.may_reach(p, travel + 2.)", "probe::reach(cut, p, travel + 2., false)"),
    ("let d2 = cut.distance2(p);", "probe::add(|r| r.slope_distances += 1); let d2 = cut.distance2(p);"),
    (".all(|&q| cut.distance2(q) > (extent + span).powi(2))",
     ".all(|&q| { probe::add(|r| r.slope_distances += 1); cut.distance2(q) > (extent + span).powi(2) })"),
    ("let d2 = cut.distance2(probe);", "probe::add(|r| r.bend_distances += 1); let d2 = cut.distance2(probe);"),
])
patch(src / "flight.rs", [
    ("pool.install(|| self.advance_interval(target, warp_band));",
     "pool.install(|| { self.advance_interval(target, warp_band); " + probe + "flush(); });"),
])
patch(src / "debris_parallel.rs", [
    ("let work = || loop {", """use crate::terrain::probe;
    let last = Mutex::new(probe::Row::default());
    let work = || probe::worker(&last, || loop {"""),
    ("step(i, piece);", "probe::add(|r| r.claims += 1); step(i, piece);"),
    ("};\n    rayon_core::scope", "});\n    rayon_core::scope"),
    ("// Restore precisely", "probe::joined(last);\n    // Restore precisely"),
])
patch(src / "ground/fast_ground.rs", [
    ("let stopped = run.tick();", probe + "begin(); let stopped = run.tick(); " +
     probe + "end(path.as_ref().unwrap(), tick, 0);"),
])
patch(src / "intercraft/fast_pair.rs", [
    ("let target = request(&mut f, &case, step);", probe + "begin(); let target = request(&mut f, &case, step); " +
     probe + "end(&out, step, 0);"),
])

# Reuse the exact 525f8ccf fixture, digest and 565f9873 common-target logic.
example = Path("examples/saturn_crash.rs").read_text().split("    let initial = flight.time;")[0]
example = example.replace("astral_explorers::", "crate::").replace("    time::Instant,", "")
example = example.replace('#[path = "common/crash_trace.rs"]', '#[path = "skid_trace.rs"]')
example = example.replace("fn main()", "#[test]\n#[ignore]\nfn observe()")
example = example.replace("env::args().skip(1).peekable()", 'env::var("SCENE").unwrap().split_whitespace().map(str::to_owned).collect::<Vec<_>>().into_iter().peekable()')
example = example.replace('let trace =', 'let _trace =')
example += """
    assert_eq!(crate::recording::STOCK_MODEL, 457);
    let dir = std::path::PathBuf::from(env::var_os("OUT").unwrap());
    windows::run(flight, pitch, ticks, &env::var("GRID").unwrap(), &dir);
    Ok(())
}
#[path = "windows.rs"]
mod windows;
"""
assert "Instant" not in example
(src / "skid_cost.rs").write_text(example)
(src / "skid_trace.rs").write_text(Path("examples/common/crash_trace.rs").read_text().replace("astral_explorers::", "crate::"))
with (src / "lib.rs").open("a") as out:
    out.write("\n#[cfg(test)]\nmod skid_cost;\n")
file = src / "windows.rs"
shutil.copyfile(sys.argv[1], file)
text = file.read_text()
text = text.replace("use std::{fs,", "use std::{io::Write, fs,").replace("fn log(f:", "fn log(file: &mut fs::File, f:")
text = text.replace("println!(", "writeln!(file,")
text = text.replace("digest(f)\n    );", "digest(f)\n    ).unwrap();").replace('status,state"\n    );', 'status,state"\n    ).unwrap();')
text = text.replace("    writeln!(file,\n        \"tick,call", """    let file = &mut fs::File::create_new(folder.join("windows.csv")).unwrap();
    writeln!(file,
        "tick,call""")
text = text.replace("log(&probe,", "log(file, &probe,").replace("log(&f,", "log(file, &f,")
text = text.replace("f.step_to(target);", "crate::terrain::probe::begin(); f.step_to(target); crate::terrain::probe::end(folder, tick, call);")
file.write_text(text)
