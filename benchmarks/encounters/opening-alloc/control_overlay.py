"""Add an independent test-only switch and exact per-step terrain exports."""
from pathlib import Path
from overlay import edit, before, require_private_source

require_private_source()

# One process per arm. No observer callbacks in this test binary.
edit("crumple", before("        if !source.travel.is_empty() && self.travel.capacity() == source.travel.len() {", """
        if std::env::var_os("OPENING_CONTROL").is_some() {
            self.clone_from(source);
            return;
        }"""))
edit("lib", before("mod airframe;", "#[cfg(test)]\nmod control_digest;"))
digest = Path("examples/common/crash_trace.rs").read_text()
assert digest.count("use astral_explorers::") == 1
Path("src/control_digest.rs").write_text(digest.replace("use astral_explorers::", "use crate::") + """
pub fn append(f: &Flight, path: &std::path::Path) {
    use std::io::Write;
    let mut out = std::fs::OpenOptions::new().create(true).append(true)
        .open(path.join("extra.bin")).unwrap();
    let mut ships = Vec::new();
    for ship in f.ships() {
        let mut h = DefaultHasher::new();
        bincode::serialize(ship).unwrap().hash(&mut h);
        ships.push((h.finish(),digest(ship)));
    }
    let terrain = f.terrain().encode();
    assert_eq!(crate::terrain::Terrain::decode(&terrain).unwrap().encode(),terrain);
    bincode::serialize_into(&mut out, &(ships, terrain)).unwrap();
    out.flush().unwrap();
}
""")
edit("ground/fast_ground", before('                fs::write(\n                    path.join(format!("tick-{tick}.bin")),',
                                '                crate::control_digest::append(f, path);'))
edit("intercraft/fast_pair", ("        // Observer publishes here.", "        crate::control_digest::append(&f, &out);"),
     ("    let timed = std::env::var_os(\"FAST_TIME\").is_some();", "    let timed = false;"))
