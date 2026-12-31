"""Instrument an isolated 525f8ccf source copy. No application timers."""
from pathlib import Path
import re
import shutil

HERE = Path(__file__).resolve().parent


def change(file, *changes):
    path = Path(file)
    data = path.read_text()
    for before, after, *count in changes:
        assert data.count(before) == (count or [1])[0], (path, before)
        data = data.replace(before, after)
    path.write_text(data)


def counted_clone(name, action):
    path = Path("src/terrain/edits.rs")
    text = path.read_text()
    start = text.index(f"struct {name} {{")
    fields = re.findall(r"^    (\w+): ", text[start:text.index("\n}", start)], re.M)
    assert fields
    begin = text.rindex("#[derive", 0, start)
    names = text[begin:start].replace(", Clone", "")
    assert names != text[begin:start]
    attrs = "".join(f"            {x}: self.{x}.clone(),\n" for x in fields)
    path.write_text(text[:begin] + names + text[start:] + f"""
impl Clone for {name} {{
    fn clone(&self) -> Self {{
        {action}
        Self {{
{attrs}        }}
    }}
}}
""")


def install():
    example = Path("examples/saturn_crash.rs").read_text().split("    let initial = flight.time;")[0]
    example = example.replace("    time::Instant,\n", "").replace("let trace =", "let _trace =")
    assert "Instant" not in example
    Path("examples/skid_copy.rs").write_text(example + (HERE / "driver.rs").read_text())
    shutil.copyfile(HERE / "probe.rs", "src/terrain/edits/probe.rs")
    change("src/terrain.rs", ("mod edits;", "mod edits;\npub use edits::probe;"))
    change("src/terrain/edits.rs",
           ("mod basins;", "mod basins;\npub mod probe;"),
           ("#[derive(Default, Clone, Debug)]\npub struct Terrain", "#[derive(Default, Debug)]\npub struct Terrain"),
           ("self.substrate = Some(Terrain(", "let _seed = probe::seed();\n                self.substrate = Some(Terrain("),
           ("Arc::make_mut(terrain.", "let _sub = probe::sub();\n            probe::write(terrain."),
           ("let journal = Arc::make_mut(self.", "let _edit = probe::edit(); probe::extend();\n            let journal = probe::write(self."),
           ("        Arc::make_mut(self.0.get_or_insert", "        let _edit = probe::edit(); probe::push();\n        probe::write(self.0.get_or_insert"),
           ("        data\n    }", "        probe::encoded(data.len());\n        data\n    }"))
    change("src/terrain/edits/basins.rs",
           ("let j = std::sync::Arc::make_mut(j);", "let _sub = super::probe::sub(); let j = super::probe::write(j);"))
    change("src/ground_damage.rs",
           ("let mut terrain = self.terrain.clone();", "let _zone = crate::terrain::probe::earth(); let mut terrain = self.terrain.clone();"),
           ("mark.apply(&mut terrain);", "crate::terrain::probe::mark(); mark.apply(&mut terrain);"))
    change("src/intercraft.rs", ("trial.clone_from(world);",
                                 "crate::terrain::probe::retry(|| trial.clone_from(world));", 2))
    counted_clone("Bucket", "probe::index(self);")
    if Path("src/terrain/edits/pages.rs").exists():
        counted_clone("Journal", "probe::cloned(self);")
        change("src/terrain/edits/pages.rs",
               ("let mut cuts = Vec::with_capacity", "super::probe::copied(&self.0); let mut cuts = Vec::with_capacity"),
               ("    pub(super) fn len(", "    pub(super) fn table_bytes(&self) -> usize { std::mem::size_of_val(self.pages.as_slice()) }\n    pub(super) fn len("))
        change("src/terrain/edits/probe.rs",
               ("([i32;4], Bucket)", "([i32;4], Arc<Bucket>)"),
               ("add(bucket, 1);", "add(bucket, 1); add(shallow_bytes, size_of::<Bucket>());"),
               ("add(chunks, 1);", "add(chunks, 1); add(shallow_bytes, size_of::<Vec<Cut>>());"),
               ("size_of_val(j) +", "size_of_val(j) + j.cuts.table_bytes() +"))
    else:
        counted_clone("Journal", "probe::cloned(self); probe::copied(&self.cuts);")


if __name__ == "__main__":
    install()
