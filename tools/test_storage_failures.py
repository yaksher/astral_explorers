#!/usr/bin/env python3
"""Exercise desktop file publication on POSIX without touching the user's data.

Use a child-only file-size limit for short writes. Intercept just the sync
call in private copies of the two publishers for failure and abrupt exit.
The desktop tests cover real craft encoding and the native data path.
"""
import os
from pathlib import Path
import resource
import signal
import stat
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def publisher(source):
    if source.count("file.sync_all()") != 1:
        raise ValueError("expected one file sync in the publisher")
    return source.replace("file.sync_all()", "crate::sync(&file)")


def compile_probe(directory):
    source = (ROOT / "src/editor/files.rs").read_text()
    # Supply the encoded bytes directly, excluding the unrelated decoder.
    source = source[:source.index("    pub(super) fn load(")] + source[
        source.index("    pub(super) fn save("):source.index("#[cfg(test)]\nmod tests")
    ]
    source = source.replace("use astral_explorers::craft::Craft;", "use crate::Craft;")
    (directory / "files.rs").write_text(publisher(source))
    scale = (ROOT / "src/ui_scale.rs").read_text()
    scale = scale[:scale.index("// The current frame keeps its original transform.")]
    (directory / "ui_scale.rs").write_text(publisher(scale.replace("use crate::draw::*;", "")))
    (directory / "probe.rs").write_text(r'''
mod files;
mod ui_scale;
use std::{env, fs, io, process};

mod platform {
    pub fn data_dir() -> Option<std::path::PathBuf> {
        Some(std::env::current_dir().unwrap())
    }
}
struct Craft(String);
impl Craft {
    fn encode(&self) -> &str { &self.0 }
}

fn sync(file: &fs::File) -> io::Result<()> {
    let staged = file.metadata()?.len();
    assert_eq!(staged, env::var("EXPECTED_BYTES").unwrap().parse::<u64>().unwrap());
    match env::args().nth(2).unwrap().as_str() {
        "sync" => Err(io::Error::other("injected sync failure")),
        "exit" => process::exit(73),
        "rename" | "recover" => file.sync_all(),
        _ => panic!("a failed write must not reach sync"),
    }
}

fn main() {
    let mode = env::args().nth(2).unwrap();
    if env::args().nth(1).unwrap() == "craft" {
        let craft = Craft(env::var("DESIGN").unwrap());
        let result = files::Library::default().save("Flight", &craft, true);
        match mode.as_str() {
            "recover" => result.unwrap(),
            "rename" => assert_eq!(result, Err(files::SaveError::Other("Cannot replace craft"))),
            _ => assert_eq!(result, Err(files::SaveError::Other("Cannot save craft"))),
        }
    } else {
        let result = ui_scale::UiScale::MAX.persist();
        match mode.as_str() {
            "recover" => result.unwrap(),
            "write" => assert_eq!(result.unwrap_err().kind(), io::ErrorKind::FileTooLarge),
            "rename" => assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied),
            _ => assert_eq!(result.unwrap_err().kind(), io::ErrorKind::Other),
        }
    }
}
''')
    probe = directory / "probe"
    subprocess.run(["rustc", "--edition=2024", "-A", "unused", "probe.rs", "-o", probe],
                   cwd=directory, check=True)
    return probe


def limit_child():
    signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
    _, hard = resource.getrlimit(resource.RLIMIT_FSIZE)
    resource.setrlimit(resource.RLIMIT_FSIZE, (2, hard))


def check(probe, kind, name, original, replacement):
    directory = probe.parent / kind
    directory.mkdir()
    path = directory / name
    path.write_bytes(original)
    env = dict(os.environ, EXPECTED_BYTES=str(len(replacement)), DESIGN=replacement.decode())
    # On macOS lock just the synthetic destination, leaving staging and cleanup writable.
    rename = ["rename"] if sys.platform == "darwin" else []
    for mode in ("write", "sync", *rename, "exit", "recover"):
        if mode == "rename":
            flags = path.stat().st_flags
            os.chflags(path, flags | stat.UF_IMMUTABLE)
        try:
            result = subprocess.run([probe, kind, mode], cwd=directory, env=env,
                                    preexec_fn=limit_child if mode == "write" else None,
                                    capture_output=True, text=True)
        finally:
            if mode == "rename":
                os.chflags(path, flags)
        assert result.returncode == (73 if mode == "exit" else 0), result
        assert path.read_bytes() == (replacement if mode == "recover" else original)
        other = [entry for entry in directory.iterdir() if entry != path]
        if mode == "exit":
            partial, = other
            assert partial.name.startswith(name + ".") and partial.suffix == ".tmp"
        if mode in ("exit", "recover"):
            assert other == [partial] and partial.read_bytes() == replacement
        else:
            assert not other
        print(kind, mode, "PASS")


with tempfile.TemporaryDirectory(prefix="astral-storage-faults-") as scratch:
    probe = compile_probe(Path(scratch))
    check(probe, "scale", "ui.settings", b"1 70\n", b"1 120\n")
    check(probe, "craft", "Flight.craft", (ROOT / "examples/rendezvous.craft").read_bytes(),
          (ROOT / "examples/saturn-v.craft").read_bytes())
