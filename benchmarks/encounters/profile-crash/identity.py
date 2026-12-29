"""Verify compiler provenance and actual linked outputs before and after each run."""
import hashlib
import json
from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


seen = set()
args = {}
print("arm,name,bytes,sha256,source_manifest,normalized_arguments")
for arm in ("train", "trial", "base"):
    folder = root / arm
    src = sha(folder / "source.sha")
    assert src == sha(root / "train/source.sha")
    builds = list(map(json.loads, (folder / "build.jsonl").read_text().splitlines()))
    assert builds[-1]["success"]
    for name in ["astral_explorers", "saturn_crash"] + ([] if arm == "train" else ["fast_work", "mission_replay"]):
        lib = name == "astral_explorers"
        flags = (folder / f"{name}.args").read_text().replace(str(folder), "ARM").splitlines()
        assert ("linker-plugin-lto" if lib else "lto=thin") in flags
        assert "opt-level=3" in flags and "codegen-units=1" in flags
        extra = []
        if arm == "train":
            extra = [f"-Cprofile-generate={root}/raw"]
        elif arm == "trial" and lib:
            extra = [f"-Cprofile-use={root}/train.profdata", "-Cllvm-args=-pgo-warn-missing-function",
                     "-Cllvm-args=-no-pgo-warn-mismatch=false"]
        if extra:
            assert flags[-len(extra):] == extra
            flags = flags[:-len(extra)]
        assert "profile-" not in " ".join(a for a in flags if a.startswith("-C"))
        assert args.setdefault(name, flags) == flags, (arm, name)
        build, = [b for b in builds if b["reason"] == "compiler-artifact" and b["target"]["name"] == name]
        assert not build["features"] and not build["fresh"] and build["profile"]["opt_level"] == "3"
        if lib:
            artifact, = (Path(f) for f in build["filenames"] if f.endswith(".rlib"))
        else:
            artifact = folder / "target/release/examples" / name
            assert str(artifact) == build["executable"]
            assert f"astral_explorers={library}" in flags
            data = artifact.read_bytes()
            assert (b"__llvm_prf_cnts" in data) == (arm == "train")
        if lib:
            library = str(artifact).replace(str(folder), "ARM")
        h = sha(artifact)
        assert h not in seen
        seen.add(h)
        print(arm, name, artifact.stat().st_size, h, src,
              hashlib.sha256("\n".join(flags).encode()).hexdigest(), sep=",")
