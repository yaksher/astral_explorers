#!/usr/bin/env python3
"""Lightweight source-linked texture retirement diagnostic (no Cargo build).

Compile the actual generic artwork loader and thumbnail source with only a
minimal neutral render type bridge. Extract the production roster test;
compare prior capacity observations to the candidate's asserted policy.
This measures Vec capacity, not native renderer lifetime or process RSS.
"""
import argparse
from pathlib import Path
import subprocess
import tempfile

BASE = "4e660edcfc1531e5226d099940eec57502ec855e"
ROOT = Path(__file__).resolve().parents[1]
BRIDGE = """extern crate self as astral_explorers;
pub mod render { pub const ALBEDO_BYTES: usize = 512 * 512 * 4; }
#[repr(C)] #[derive(Debug,Clone,Copy,PartialEq)]
pub struct Vertex { pub pos:[f32;3], pub normal:[f32;3], pub color:u32,
    pub part:u32, pub logical:u32, pub slot:u32 }
const HULL: u32 = 0xebece6ff;
mod imported_mesh;
"""


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--candidate", help="exact pre-integration candidate commit, instead of working tree")
    args = parser.parse_args()
    def old(ref, path):
        return subprocess.check_output(["git", "show", f"{ref}:{path}"], cwd=ROOT, text=True)
    source = old(args.candidate, "src/imported_mesh.rs") if args.candidate else (ROOT / "src/imported_mesh.rs").read_text()
    baseline = old(BASE, "src/imported_mesh.rs")
    thumbnail = old(args.candidate, "src/thumbnail_mesh.rs") if args.candidate else (ROOT / "src/thumbnail_mesh.rs").read_text()
    start = source.index("    fn triangle()")
    triangle = source[start:source.index("    #[test]", start)]
    start = source.index("    #[test]\n    fn visual_roster_reuses_small_buffers")
    end = source.index("    #[test]", start + 10)
    test = source[start:end]
    with tempfile.TemporaryDirectory() as tmp:
        for name, text in [("before", baseline), ("after", source)]:
            folder = Path(tmp) / name
            folder.mkdir()
            production = text[:text.index("\n#[cfg(test)]\nmod tests {")]
            case = test
            if name == "before":
                # Keep all exact data, roster and revision checks. Only
                # replace the candidate-specific capacity assertions with
                # observations of the original behavior.
                case = case.replace("            assert!(assets.pixels.capacity() >= 4 * ALBEDO_BYTES);",
                                    '            eprintln!("small revision={revision}: capacity={} bytes", assets.pixels.capacity());')
                case = case.replace("            assert_eq!(*reusable.get_or_insert(current), current);",
                                    "            reusable.get_or_insert(current);")
                case = case.replace("        assert!(retired <= 6 * ALBEDO_BYTES && retired < peak);", "")
                assert case != test
            (folder / "main.rs").write_text(BRIDGE)
            (folder / "thumbnail_mesh.rs").write_text(thumbnail)
            (folder / "imported_mesh.rs").write_text(production + "\n#[cfg(test)]\nmod tests {\n    use super::*;\n    use std::fs;\n" + triangle + case + "\n}\n")
            subprocess.run(["rustc", "--edition", "2024", "--test", "-C", "opt-level=1", "-A", "dead_code", "main.rs", "-o", "probe"], cwd=folder, check=True)
            print(name, flush=True)
            subprocess.run([str(folder / "probe"), "visual_roster_reuses", "--nocapture", "--test-threads=1"], check=True)

if __name__ == "__main__":
    main()
