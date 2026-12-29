"""Optional arm64 Mac experiment. Build from a pinned local commit into a new directory."""
import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
TRIPLE = "aarch64-apple-darwin"
SOURCES = ["Cargo.toml", "Cargo.lock", "build.rs", "src", "examples", "native", "content",
           "tools/vulkan_shaders.py", "tests", "benchmarks/mission", "benchmarks/frame/contract.metal"]
SPEEDS = (350, 450)


def require(ok, error):
    if not ok:
        raise ValueError(error)


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def command(*args):
    return subprocess.check_output(args, text=True, cwd=REPO).strip()


def check_versions(rust, llvm):
    require(f"host: {TRIPLE}\n" in rust, "Use native Apple silicon rustc")
    version = re.search(r"^LLVM version: (\S+)$", rust, re.M)[1]
    release = re.search(r"^release: (\S+)$", rust, re.M)[1]
    for text in llvm:
        require(f"LLVM version {version}-rust-{release}-stable" in text,
                "Use the matching stable Rust llvm-tools component")


def manifest(folder):
    result = {}
    for path in sorted(folder.rglob("*")):
        require(not path.is_symlink(), f"Unexpected source symlink {path}")
        if path.is_file():
            result[str(path.relative_to(folder))] = sha(path)
    return result


def reserve(path):
    require(not path.is_symlink(), "Output cannot be a symlink")
    path = path.absolute()
    require(not any(c in str(path) for c in "\n\r%"), "Unsafe LLVM profile filename pattern")
    require(shutil.disk_usage(path.parent).free >= 3 * 1024**3, "Need 3 GiB free")
    path.mkdir(mode=0o700)
    return path.resolve()


def check_snapshot(source, files, tools):
    require(manifest(source) == files, "Build source changed")
    for path, expected in tools.items():
        require(sha(path) == expected, f"Tool changed: {path}")


def train(root):
    raw = root/"raw"
    require(not list(raw.iterdir()), "Refusing previous profile data")
    app = root/"train/target/release/examples/saturn_crash"
    for speed in SPEEDS:
        prof = raw/f"{speed}.profraw"
        require(not os.path.lexists(prof), "Unexpected input profile")
        env = dict(HOME=str(root/"home"), TMPDIR=str(root/"tmp"), ASTRAL_PHYSICS_THREADS="4",
                   ASTRAL_STOCK_PARTS=str(root/"source/content/parts.toml"), ASTRAL_KSP_PARTS="",
                   LLVM_PROFILE_FILE=str(prof))
        result = subprocess.run([app, "parked", str(speed), "181"], cwd=root, env=env,
                                capture_output=True, timeout=120, text=True)
        (raw/f"{speed}.err").write_text(result.stderr)
        result.check_returncode()
        require("LLVM Profile Error" not in result.stderr and prof.stat().st_size > 0,
                "Training failed to produce counters")
        data = list(csv.reader(result.stdout.splitlines()))
        require(len(data) == 182 and [r[0] for r in data[1:]] == list(map(str, range(181))),
                "Incomplete training")
        with (raw/f"{speed}.csv").open("x") as out:
            csv.writer(out, lineterminator="\n").writerows(r[:2]+r[3:] for r in data)
    inputs = [raw/f"{i}.profraw" for i in SPEEDS]
    require(set(raw.glob("*.profraw")) == set(inputs), "Extraneous training counts")
    merge = root/"tool/bin/llvm-profdata"
    target = root/"train.profdata"
    require(not os.path.lexists(target), "Refusing to replace a profile")
    subprocess.run([merge, "merge", "--failure-mode=any", *inputs, "-o", target], check=True)
    with (root/"counts.txt").open("xb") as f:
        subprocess.run([merge, "show", "--all-functions", "--counts", target], check=True, stdout=f)
    require("Instrumentation level: IR" in (root/"counts.txt").read_text(), "Expected IR counters")
    return {p:sha(p) for p in [*inputs, target, root/"counts.txt"]}


def build(root, arm, rustc):
    out = root/arm
    out.mkdir()
    (out/"content").symlink_to("../source/content")
    targets = ["--example", "saturn_crash"]
    if arm != "train":
        targets += ["--bin", "astral-explorers"]
    args = [rustc.with_name("cargo"), "build", "--release", "--offline", "--frozen", "-j1",
            *targets, "--message-format=json-render-diagnostics"]
    env = {k:os.environ[k] for k in ("PATH","HOME","CARGO_HOME","DEVELOPER_DIR") if k in os.environ}
    env.update(CARGO_NET_OFFLINE="true", CARGO_INCREMENTAL="0", CARGO_TARGET_DIR=str(out/"target"),
               RUSTC=str(rustc), RUSTC_WORKSPACE_WRAPPER=str(HERE/"rustc.sh"),
               RUSTC_WRAPPER="", CARGO_ENCODED_RUSTFLAGS="", TMPDIR=str(root/"tmp"),
               PGO_ROOT=str(root), PGO_ARM=arm)
    (out/"command.json").write_text(json.dumps(list(map(str,args))))
    with (out/"build.log").open("xb") as err, (out/"build.jsonl").open("xb") as log:
        subprocess.run(args, cwd=root/"source", env=env, check=True, stderr=err, stdout=log)
    subprocess.run(["/bin/bash", HERE/"ir.sh", root, arm], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--revision", required=True, help="Full local commit hash")
    parser.add_argument("--output", type=Path, required=True, help="New directory with existing parent")
    parser.add_argument("--rustc", type=Path, required=True, help="Real rustc with adjacent cargo")
    parser.add_argument("--llvm-bin", type=Path, required=True, help="Matching Rust llvm-tools bin")
    a = parser.parse_args()
    require(__debug__, "Run with Python assertions enabled")
    require(re.fullmatch("[a-f0-9]{40}", a.revision) and
            command("git", "rev-parse", "--verify", a.revision+"^{commit}") == a.revision,
            "Specify the full source commit")
    rustc, llvm = a.rustc.resolve(strict=True), a.llvm_bin.resolve(strict=True)
    cargo = rustc.with_name("cargo")
    require(rustc.name == "rustc" and llvm.name == "bin", "Pass actual toolchain paths")
    programs = [llvm/("llvm-"+name) for name in ["profdata","ar","dis"]]
    info = [command(p, "--version") for p in programs]
    rust = command(rustc, "-vV")
    check_versions(rust, info)
    tools = {p:sha(p) for p in [rustc,cargo,*programs,*sorted((llvm.parent/"lib").glob("*LLVM*.dylib")),
                               *sorted(HERE.glob("*.sh")), *sorted(HERE.glob("*.py"))]}
    root = reserve(a.output)
    source = root/"source"
    for subdir in ["source","home","raw","tmp"]:
        (root/subdir).mkdir()
    (root/"tool").symlink_to(llvm.parent)
    (root/"versions.txt").write_text("\n".join([a.revision,rust,command(cargo,"-V"),*info])+"\n")
    (root/"tool.json").write_text(json.dumps({str(k):v for k,v in tools.items()},indent=2))
    with subprocess.Popen(["git","archive",a.revision,*SOURCES],cwd=REPO,stdout=subprocess.PIPE) as p:
        subprocess.run(["tar","-xf","-","-C",source],stdin=p.stdout,check=True)
        require(p.wait()==0, "Export failed")
    files = manifest(source)
    (root/"source.json").write_text(json.dumps(files,indent=2))
    for arm in ("train","trial","base"):
        start = time.monotonic()
        check_snapshot(source, files, tools)
        print("Building",arm,flush=True)
        build(root, arm, rustc)
        check_snapshot(source, files, tools)
        if arm=="train":
            tools.update(train(root))
            (root/"profile.json").write_text(json.dumps({str(k.relative_to(root)):v for k,v in
                                                         tools.items() if root in k.parents},indent=2))
        print(arm, round(time.monotonic()-start,1), "seconds",command("du","-sk",root/arm),flush=True)
    with (root/"identity.csv").open("x") as f:
        subprocess.run([sys.executable,"-B",HERE/"audit.py",root],check=True,stdout=f)
    with (root/"coverage.txt").open("x") as f:
        subprocess.run([sys.executable,"-B",HERE/"coverage.py",root],check=True,stdout=f)
    check_snapshot(source, files, tools)
    print("Verified build",root/"trial/target/release/astral-explorers")


if __name__ == "__main__":
    main()
