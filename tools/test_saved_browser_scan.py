#!/usr/bin/env python3
"""Lightweight source-linked actual saved-name directory scan and tests.
No craft decoding, simulation, desktop build or UI/native timing involved.
"""
import argparse
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BASES = {
    "main": "4e660edcfc1531e5226d099940eec57502ec855e",
    "prior": "8fecb315b4b907772c6a161f12f6e4e214f4cf68",
}


def module(source):
    def between(a, b):
        i = source.index(a)
        return source[i:source.index(b, i)]
    validation = between("pub(super) const MAX_NAME_CHARS", "#[derive(Debug, PartialEq, Eq)]")
    folder = between("    fn folder(", "    fn path(")
    names = between("    pub(super) fn names(", "    pub(super) fn load(")
    sort = between("fn sort_names(", "// Create the new directory entry atomically") if "fn sort_names(" in source else ""
    at = between("    #[cfg(test)]\n    pub(super) fn at(", "    fn folder(")
    return ("use std::{fs::{self,File},io::{self,Write},path::{Path,PathBuf}};\n" + validation
            + "pub(super) struct Library(pub(super) Option<PathBuf>);\nimpl Library {\n"
            + at + folder + names + "}\n" + sort)


def tests(source):
    start = source.index("    fn check(label:")
    check = source[start:source.index("    #[test]", start)]
    start = source.index("    #[test]\n    fn cached_and_small_name_orders_match_exact_spelling_reference")
    end = source.index("    #[test]\n    fn unsafe_names_and_unreadable_designs_fail_closed", start)
    return "\n#[cfg(test)] mod tests {\n    use super::*;\n" + check + source[start:end] + "\n}\n"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--baseline", choices=BASES, default="main")
    parser.add_argument("--candidate", help="commit instead of current checkout")
    parser.add_argument("--tests-only", action="store_true")
    parser.add_argument("--cpu", help="Linux taskset affinity for timed probe")
    args = parser.parse_args()
    path = "src/editor/files.rs"
    def old(ref):
        return subprocess.check_output(["git", "show", f"{ref}:{path}"], cwd=ROOT, text=True)
    candidate = old(args.candidate) if args.candidate else (ROOT / path).read_text()
    with tempfile.TemporaryDirectory() as tmp:
        p = Path(tmp)
        if args.tests_only:
            (p / "main.rs").write_text("mod candidate {\n" + module(candidate) + tests(candidate) + "\n}\n")
            subprocess.run(["rustc", "--edition", "2024", "--test", "-C", "opt-level=1", "main.rs", "-o", "probe"], cwd=p, check=True)
            subprocess.run([str(p / "probe"), "--test-threads=1"], check=True)
            return
        (p / "before.rs").write_text(module(old(BASES[args.baseline])))
        (p / "after.rs").write_text(module(candidate))
        shutil.copy(ROOT / "benchmarks/mission/browser_scan_probe.rs", p / "main.rs")
        shutil.copy(ROOT / "examples/common/thread_clock.rs", p / "thread_clock.rs")
        subprocess.run(["rustc", "--edition", "2024", "-O", "-A", "unused_imports", "main.rs", "-o", "probe"], cwd=p, check=True)
        subprocess.run((["taskset", "-c", args.cpu] if args.cpu else []) + [str(p / "probe")], check=True)

if __name__ == "__main__":
    main()
