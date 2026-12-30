"""Run the pulse reference in a disposable copy of the requested checkout."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("expect", choices=("baseline", "candidate"))
    parser.add_argument("source", type=Path, default=Path.cwd(), nargs="?")
    parser.add_argument("--patch", type=Path,
                        help="apply the offline pulse-tree trial to the private copy")
    parser.add_argument("--pair", nargs=2, type=Path, action="append",
                        help="two pre-balance bincode snapshots in contact order")
    args = parser.parse_args()
    if args.patch and args.expect != "candidate":
        parser.error("--patch requires candidate mode")
    source = args.source.resolve()
    here = Path(__file__).resolve().parent
    job = here.parents[2] / "dist" / "21-pulse-reference"
    job.mkdir(parents=True, exist_ok=True)
    common = subprocess.check_output(
        ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
        cwd=source, text=True,
    ).strip()
    target = Path(common).parent / "target"
    env = os.environ.copy()
    env.pop("CARGO_BUILD_TARGET_DIR", None)
    env.pop("CARGO_BUILD_BUILD_DIR", None)
    env.pop("ASTRAL_KSP_PARTS", None)
    env["ASTRAL_STOCK_PARTS"] = str(source / "content" / "parts.toml")
    env.update(CARGO_TARGET_DIR=str(target), PULSE_CHECK=args.expect)
    env.setdefault("CARGO_HOME", str(Path.home() / ".cargo"))
    env.setdefault("RUSTUP_HOME", str(Path.home() / ".rustup"))
    include = ""
    if args.pair:
        inputs = [p.resolve(strict=True) for pair in args.pair for p in pair]
        for path in inputs:
            print(hashlib.sha256(path.read_bytes()).hexdigest(), path)
        env["PULSE_INPUTS"] = os.pathsep.join(map(str, inputs))
        include = " --include-ignored"
    with TemporaryDirectory(dir=job) as directory:
        root = Path(directory)
        (root / "home").mkdir()
        env["HOME"] = str(root / "home")
        for path in ("Cargo.toml", "Cargo.lock", "build.rs"):
            shutil.copyfile(source / path, root / path)
        shutil.copytree(source / "src", root / "src")
        if args.patch:
            patch = args.patch.resolve(strict=True)
            print(hashlib.sha256(patch.read_bytes()).hexdigest(), patch)
            # Keep git apply inside the disposable copy even under a worktree.
            subprocess.run(
                ["git", "apply", "--include=src/*.rs", str(patch)],
                cwd=root, check=True, env=dict(env, GIT_CEILING_DIRECTORIES=str(job)),
            )
        for path in ("native", "content", "examples", "benchmarks", "tests"):
            (root / path).symlink_to(source / path, target_is_directory=True)
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=source, text=True)
        print(args.expect, source, head.strip())
        for name in ("intercraft", "crumple", "transient", "debris", "ladder", "tree_solve"):
            data = (root / "src" / f"{name}.rs").read_bytes()
            print(hashlib.sha256(data).hexdigest(), name, flush=True)
        for parent, test in (("ladder", "dense"), ("impact_fixture", "contact")):
            shutil.copyfile(here / f"{test}.rs", root / "src" / f"pulse_reference_{test}.rs")
            with (root / "src" / f"{parent}.rs").open("a") as append:
                append.write(f'\n#[path = "pulse_reference_{test}.rs"]\nmod pulse_reference;\n')
        # The two revisions differ by one argument to the method under test.
        extra = ", _recover" if args.expect == "candidate" else ""
        with (root / "src/ladder.rs").open("a") as append:
            append.write("""
impl Structure {
    pub(crate) fn checked_estimate(&mut self, row: usize, fuel: &[f64],
        source: &mut [Loads], _recover: bool) -> Option<f64> {
        self.pulse_work(row, fuel, source%s)
    }
}
""" % extra)
        subprocess.run([
            "/usr/bin/lockf", "-k", str(target / "astral-flight-round.lock"), "sh", "-ec",
            'touch src/lib.rs && cargo test --frozen --no-default-features --lib '
            'pulse_reference -- --nocapture --test-threads=1' + include,
        ], cwd=root, env=env, check=True)


if __name__ == "__main__":
    run()
