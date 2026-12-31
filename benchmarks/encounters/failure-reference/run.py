"""Build the private observer from the recorded game source and pin it under the shared lock."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
BASE = "e786fb056daa8ca78d78e76975ad0bc963f1855e"
WORK = REPO / "dist/14-failure-reference"
if not __debug__:
    raise RuntimeError("Assertions required")


def pin():
    root = Path.cwd()
    out = Path(os.environ["FAILURE_RUN"])
    items = [json.loads(line) for line in (out / "build.jsonl").read_text().splitlines()]
    [artifact] = [a for a in items if a.get("executable") and a["target"]["name"] == "astral_explorers"]
    assert not artifact["fresh"] and Path(artifact["manifest_path"]).parent == root
    assert Path(artifact["target"]["src_path"]) == root / "src/lib.rs"
    binary = Path(artifact["executable"])
    assert binary.is_relative_to(Path(os.environ["CARGO_TARGET_DIR"]))
    assert b"src/observer.rs" in binary.read_bytes()
    shutil.copy2(binary, out / "tests")
    with (out / "pins.txt").open("w") as f:
        print(BASE, root, file=f)
        for p in [out / "tests", root / "src/observer.rs", root / "src/ladder.rs", root / "build.rs"]:
            print(hashlib.sha256(p.read_bytes()).hexdigest(), p.name, file=f)


def isolated(root, out):
    env = {k:v for k, v in os.environ.items() if not k.startswith(("ASTRAL_", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"))}
    env.setdefault("CARGO_HOME", str(Path.home()/".cargo"))
    env.setdefault("RUSTUP_HOME", str(Path.home()/".rustup"))
    for key in ("HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "TMPDIR"):
        (root / key).mkdir()
        env[key] = str(root / key)
    env.update(RUSTC_WRAPPER="", FAILURE_RUN=str(out), ASTRAL_STOCK_PARTS=str(REPO / "content/parts.toml"))
    return env


def build(out):
    common = sp.check_output(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"], cwd=REPO, text=True).strip()
    target = Path(common).parent / "target"
    assert Path(os.environ["CARGO_TARGET_DIR"]) == target
    sp.run(["git", "diff", "--exit-code", BASE, "--", "content", "native", "examples"], cwd=REPO, check=True)
    with TemporaryDirectory(dir=WORK) as tmp:
        root = Path(tmp)
        env = isolated(root, out)
        with sp.Popen(["git", "archive", BASE, "src", "Cargo.toml", "Cargo.lock", "build.rs"], cwd=REPO, stdout=sp.PIPE) as archive:
            sp.run(["tar", "-xf", "-"], stdin=archive.stdout, cwd=root, check=True)
            assert archive.wait() == 0
        for name in ("content", "examples", "native", "benchmarks", "tests"):
            (root / name).symlink_to(REPO / name, target_is_directory=True)
        shutil.copyfile(HERE / "observer.rs", root / "src/observer.rs")
        with (root / "src/ladder.rs").open("a") as f:
            f.write('\n#[path = "observer.rs"] mod failure_observer;\n')
        commands = """
touch build.rs src/lib.rs src/ladder.rs src/observer.rs src/structure.rs src/transient.rs
cargo test --no-default-features --frozen --lib --no-run --message-format=json > "$FAILURE_RUN/build.jsonl" ||
  { grep compiler-message "$FAILURE_RUN/build.jsonl"; exit 1; }
python3 -B "$SCRIPT" pin
"""
        sp.run(["/usr/bin/lockf", "-k", str(target/"astral-flight-round.lock"), "sh", "-eu", "-c", commands],
               cwd=root, env=dict(env, SCRIPT=str(Path(__file__).resolve())), check=True)


def exercise(out, binary):
    with TemporaryDirectory(dir=WORK) as tmp:
        env = isolated(Path(tmp), out)
        with (out / "controls.log").open("w") as log:
            sp.run([binary, "--test-threads=1", "--nocapture", "structure::ladder::",
                    "free_fall_local_force", "cantilever_displacement_slope", "plastic_return_keeps_work",
                    "contact_pulses_cannot_spend_more", "--skip", "failure_observer"],
                   cwd=REPO, env=env, stdout=log, stderr=sp.STDOUT, check=True)
        assert "10 passed" in (out/"controls.log").read_text()
        sp.run([binary, "failure_observer::failure_reference", "--test-threads=1", "--nocapture"],
               cwd=REPO, env=env, check=True)


if __name__ == "__main__":
    if sys.argv[1:] == ["pin"]:
        pin()
    else:
        action, name = sys.argv[1:]
        WORK.mkdir(parents=True, exist_ok=True)
        (WORK/".gitignore").write_text("*\n")
        out = (WORK / name).resolve()
        assert out.parent == WORK
        if action == "build":
            out.mkdir()
            build(out)
        elif action == "exercise":
            exercise(out, out/"tests")
        else:
            raise SystemExit("Use build NAME or exercise NAME")
