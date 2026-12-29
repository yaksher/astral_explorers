"""Check the selected game crate, executable inputs, native objects and untouched pilot controls."""
import csv
import hashlib
import json
from pathlib import Path
import sys

root = Path(sys.argv[1]).resolve()
pilot = Path(__file__).resolve().parent.parent / 'profile-crash'
assert __debug__


def sha(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def display(arm, key, artifact, flags, linked):
    print(arm, key, artifact.stat().st_size, sha(artifact), flags, linked, sep=',')


args = {}
binaries = set()
deps = {}
print("arm,target,bytes,sha256,normalized_arguments,linked_game_sha256")
for arm in ("train", "trial", "base"):
    folder = root / arm
    assert sha(folder / "source.sha") == "55e4435fa8cae0fa984c4f6a67a5ef6b9b5be7a67205c5a8617752ea95978368"
    build = [json.loads(line) for line in (folder / "build.jsonl").read_text().splitlines()]
    assert build[-1]["success"]
    artifacts = [m for m in build if m["reason"] == "compiler-artifact"]
    assert all(not m["fresh"] for m in artifacts)
    externals = sorted(json.dumps(m, sort_keys=True).replace(str(folder), 'ARM')
                       for m in artifacts if not m['package_id'].startswith("path+"))
    assert deps.setdefault('other', externals) == externals and externals
    targets = {"game": ("src/lib.rs", "lib"), "saturn_crash": ("examples/saturn_crash.rs", "example")}
    if arm != 'train':
        targets.update(desktop=("src/main.rs", "bin"), mission_replay=("examples/mission_replay.rs", "example"))
    assert {p.stem for p in folder.glob("*.args")} == {*targets, "build"}
    build_flags = (folder / "build.args").read_text().replace(str(folder), 'ARM')
    assert not any(f.startswith(('-Cprofile', 'profile-', '-Cllvm-args')) for f in build_flags.splitlines())
    assert args.setdefault('build', build_flags) == build_flags
    for key, (source, kind) in targets.items():
        m, = [m for m in artifacts if m["target"]["src_path"] == str(root / "source" / source)]
        t = m['target']
        assert m["features"] == ['default', 'desktop'] and m["profile"]["opt_level"] == '3'
        assert t['kind'] == [kind]
        flags = (folder / f"{key}.args").read_text().splitlines()
        assert flags[1:3] == ['--crate-name', t['name'].replace('-', '_')]
        assert flags[4] == source and flags[flags.index('--crate-type') + 1] == t['crate_types'][0]
        assert t['crate_types'] == (['lib'] if key == 'game' else ['bin'])
        assert ('linker-plugin-lto' if key == 'game' else 'lto=thin') in flags
        assert all(k in flags for k in ('opt-level=3', 'codegen-units=1', 'metal_host'))
        extra = []
        if arm == "train":
            extra = [f"-Cprofile-generate={root}/raw"]
        elif arm == "trial" and key == "game":
            extra = [f"-Cprofile-use={root}/train.profdata", "-Cllvm-args=-pgo-warn-missing-function",
                     "-Cllvm-args=-no-pgo-warn-mismatch=false"]
        if extra:
            assert flags[-len(extra):] == extra
            flags = flags[:-len(extra)]
        assert not any(f.startswith(('-Cprofile', 'profile-', '-Cllvm-args')) for f in flags)
        native = [Path(f.split("=", 1)[1]) for f in flags if f.startswith("link-arg=") and f.endswith(".o")]
        assert sorted(f.name for f in native) == ["audio.o", "host.o"]
        for obj in native:
            assert deps.setdefault(obj.name, sha(obj)) == sha(obj), obj
            if key == 'game':
                display(arm, obj.name, obj, '', '')
        normalized = "\n".join(flags).replace(str(folder), "ARM").replace(str(Path.home()), "$HOME")
        assert args.setdefault(key, normalized) == normalized, (arm, key)
        if key == "game":
            artifact, = (Path(f) for f in m["filenames"] if f.endswith(".rlib"))
            library, linked = artifact, sha(artifact)
        else:
            artifact = folder / "target/release" / (t['name'] if kind == "bin" else "examples/" + key)
            assert str(artifact) == m["executable"]
            assert [f for f in flags if f.startswith('astral_explorers=')] == [f'astral_explorers={library}']
            assert (b"__llvm_prf_cnts" in artifact.read_bytes()) == (arm == "train")
        assert sha(artifact) not in binaries
        binaries.add(sha(artifact))
        display(arm, key, artifact, hashlib.sha256(normalized.encode()).hexdigest(), linked)

with (pilot / "identity.csv").open() as f:
    frozen = {(r["arm"], r["name"]): r for r in csv.DictReader(f)}
for arm in ("base", "trial"):
    baseline = root / f"{arm}-small"
    path = baseline / "target/release/examples/fast_work"
    lib, = [Path(f.split("=", 1)[1]) for f in (baseline / "fast_work.args").read_text().splitlines()
            if f.startswith("astral_explorers=")]
    assert sha(lib) == frozen[arm, "astral_explorers"]["sha256"]
    assert sha(path) == frozen[arm, "fast_work"]["sha256"]
    assert sha(baseline / "content/parts.toml") == sha(root / "source/content/parts.toml")
    display(arm, "pilot-fast_work", path, '', sha(lib))
