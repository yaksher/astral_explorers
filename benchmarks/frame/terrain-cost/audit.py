"""Check the source actually pinned under the Cargo lock for all four executables."""
from pathlib import Path
import subprocess
import tempfile

BASE = "517a4c4ca2449ec38bd4ee71caa8ef3e54038478"
here = Path(__file__).resolve().parent
repo = here.parents[2]
inputs = ["Cargo.lock", "Cargo.toml", "build.rs", "content", "native", "src", "examples"]
files = ["src/landscape.rs", "src/mission_profile.rs", "src/platform.rs",
         "src/terrain/edits.rs", "src/terrain/edits/neighborhood.rs", "src/terrain/vale.rs"]


def sources(root):
    # Only six small source files are needed to reconstruct either patch.
    with tempfile.TemporaryDirectory(dir=root) as name:
        scratch = Path(name).relative_to(repo)

        def materialize(label, patches):
            folder = scratch / label
            for file in files:
                path = repo / folder / file
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(subprocess.check_output(["git", "show", f"{BASE}:{file}"], cwd=repo))
            for patch in patches:
                if patch.stat().st_size:
                    subprocess.run(["git", "apply", f"--directory={folder}", patch], cwd=repo, check=True)
            return {file: (repo / folder / file).read_bytes() for file in files}

        for arm in ("base", "trial", "observe-base", "observe-trial"):
            path = root / arm
            recorded = path / "source.patch"
            assert all(line[6:] in files for line in recorded.read_text().splitlines()
                       if line.startswith("+++ b/"))
            expected = []
            if "trial" in arm:
                expected.append(here / "candidate.patch")
            if arm.startswith("observe-"):
                expected.append(here / "observer.patch" if arm == "observe-base" else root / "observe-trial.patch")
            assert materialize(arm, expected) == materialize(arm + "-recorded", [recorded]), arm
            log = (path / "build.log").read_text()
            for src in ("lib", "main"):
                cmd, = [line for line in log.splitlines() if "Running " in line and f" src/{src}.rs " in line]
                assert "-C opt-level=3" in cmd and "-C codegen-units=1" in cmd
                assert "profile-use" not in cmd and "profile-generate" not in cmd
                if src == "main":
                    assert "-C lto=thin" in cmd
            dep = (path / "astral-explorers.d").read_text().replace("\\ ", " ")
            assert all(str(repo / file) in dep for file in files)
    subprocess.run(["git", "diff", "--exit-code", BASE, "--", *inputs], cwd=repo, check=True)
    assert not subprocess.check_output(
        ["git", "ls-files", "--others", "--exclude-standard", "--", *inputs], cwd=repo)
