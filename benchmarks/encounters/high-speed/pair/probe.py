"""Copy a clean source tree and add test-only observations. Never edit the source tree."""
from pathlib import Path
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
BASE = HERE.parents[3]


def replace(path, before, after):
    text = path.read_text()
    if text.count(before) != 1:
        raise ValueError(f"Expected exactly one {before!r} in {path}")
    path.write_text(text.replace(before, after))


def prepare(dest):
    dest.mkdir(parents=True)
    paths = subprocess.check_output(["git", "ls-files", "-z", "--cached", "--others",
                                     "--exclude-standard", "--", "src", "examples", "content",
                                     "native", "tests", "Cargo.lock", "Cargo.toml", "build.rs",
                                     "benches", "assets", "res"], cwd=BASE).decode().split("\0")
    for name in filter(None, paths):
        path = dest / name
        path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(BASE / name, path)

    (dest / "benchmarks").symlink_to(BASE / "benchmarks", target_is_directory=True)
    src = dest / "src"
    pair = src / "intercraft/fast_pair.rs"
    shutil.copyfile(HERE / "observe.rs", src / "intercraft/observe.rs")
    replace(pair, "use super::*;", 'use super::*;\n#[path = "observe.rs"]\npub(super) mod observe;')
    replace(pair, "// Observer starts here in a disposable test export only.",
            'assert!(!timed);\n    observe::begin(&f);')
    replace(pair, "// Observer publishes here.", 'observe::tick(&f);')
    replace(pair, "// Observer flushes here.", 'observe::finish(&out, &case);')

    # The practice target is the only unfired assembly in these scenes.
    # A private, nonserialized bit follows every subsequent fracture.
    debris = src / "debris.rs"
    replace(debris, "    born_at: f64,", "    #[serde(skip)]\n    pub(super) from_target: bool,\n    born_at: f64,")
    replace(debris, "    born_at,", "    from_target,\n    born_at,")
    replace(debris, "            born_at: p.time,", "            from_target: false,\n            born_at: p.time,")
    replace(debris, "        piece.attitude.basis = basis;", "        piece.from_target = true;\n        piece.attitude.basis = basis;")
    stmt = "let mut piece = Self::assemble(&p, mask, self.feed.subset(mask), &cuts.shared);"
    replace(debris, stmt, stmt + "\n            piece.from_target = self.from_target;")
    stmt = "survivor.born_at = self.born_at;"
    replace(debris, stmt, stmt + "\n        survivor.from_target = self.from_target;")
    replace(debris, "    pub fn instances(&self)", """    pub(super) fn observed_dry(&self, slot: usize) -> f64 {
        self.feed.dry_mass(slot)
    }

    pub fn instances(&self)""")

    inter = src / "intercraft.rs"
    record = 'fast_pair::observe::sample(world, self, '
    def before(needle, statement):
        replace(inter, needle, '#[cfg(test)]\n        ' + statement + '\n        ' + needle)
    before("// Only a clean first touch between two intact port faces can", record + '"arrival", &[]);')
    before("// All rows from one body pair are contiguous. Keep a single", record + '"response", &self.contacts[..mutual]);')
    marker = "        self.settle(world, mutual);"
    replace(inter, marker, marker + '\n        #[cfg(test)]\n        ' + record + '"corrected", &[]);')
    marker = "            world.commit_piece_cuts();\n            // If an event consumed"
    replace(inter, marker, '''            #[cfg(test)]
            fast_pair::observe::sample(world, self, "advanced", &[]);
            world.commit_piece_cuts();
            #[cfg(test)]
            fast_pair::observe::sample(world, self, "accepted", &[]);
            // If an event consumed''')
    # A private pieces-only sweep can be discarded. Count it separately,
    # never mix its speculative epochs into the accepted timeline.
    marker = "        if complete {\n            std::mem::swap(world, &mut next);"
    replace(inter, marker, marker + '\n            #[cfg(test)]\n            fast_pair::observe::sample(world, self, "private", &[]);')
    return dest


if __name__ == "__main__":
    prepare(Path(sys.argv[1]))
