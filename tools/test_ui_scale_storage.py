#!/usr/bin/env python3
"""Compile the actual preference storage source, without desktop or game code."""
import os
from pathlib import Path
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
source = (root / "src/ui_scale.rs").read_text()
source = source.split("// The current frame keeps its original transform.", 1)[0]
source = source.replace("use crate::draw::*;\n", "")
with tempfile.TemporaryDirectory(prefix="astral-ui-scale-test-") as scratch:
    directory = Path(scratch)
    (directory / "ui_scale.rs").write_text(
        source + "\n#[cfg(test)]\n#[path = \"ui_scale_storage_tests.rs\"]\nmod storage_tests;\n"
    )
    (directory / "ui_scale_storage_tests.rs").write_bytes(
        (root / "src/ui_scale_storage_tests.rs").read_bytes()
    )
    harness = directory / "main.rs"
    harness.write_text(r'''
mod platform {
    pub fn data_dir() -> Option<std::path::PathBuf> {
        std::env::var_os("NEUTRAL_UI_SETTINGS_DIR").map(Into::into)
    }
}
mod ui_scale;
use ui_scale::UiScale;
fn main() {
    let mode = std::env::args().nth(1).unwrap();
    match mode.as_str() {
        "persist" => UiScale::startup(false).unwrap().persist().unwrap(),
        "interactive" | "capture" => match UiScale::startup(mode == "interactive") {
            Ok(scale) => println!("{:.0}", scale.factor() * 120.),
            Err(error) => { eprintln!("{error}"); std::process::exit(1); }
        },
        _ => panic!("unexpected mode"),
    }
}
''')
    tests = directory / "tests"
    binary = directory / "entry"
    subprocess.run(["rustc", "--edition=2024", "--test", str(harness), "-o", str(tests)], check=True)
    subprocess.run([str(tests)], check=True)
    subprocess.run(["rustc", "--edition=2024", str(harness), "-o", str(binary)], check=True)
    env = os.environ.copy()
    env["NEUTRAL_UI_SETTINGS_DIR"] = str(directory / "prefs")
    env.pop("ASTRAL_EXPLORERS_UI_SCALE", None)

    def invoke(mode, expected, override=None):
        e = env.copy()
        if override is not None:
            e["ASTRAL_EXPLORERS_UI_SCALE"] = override
        result = subprocess.run([str(binary), mode], env=e, text=True, capture_output=True)
        assert (result.returncode, result.stdout.strip()) == expected, result

    invoke("interactive", (0, "100"))
    invoke("capture", (0, "100"))
    invoke("persist", (0, ""), "80")
    assert (directory / "prefs/ui.settings").read_bytes() == b"1 80\n"
    invoke("interactive", (0, "80"))
    invoke("capture", (0, "100"))
    invoke("interactive", (0, "120"), "120")
    invoke("capture", (0, "70"), "70")
    invoke("interactive", (1, ""), "95")
    (directory / "prefs/ui.settings").write_bytes(b"1 95")
    invoke("interactive", (0, "100"))
    invoke("interactive", (0, "90"), "90")
    print("Preference startup/persist/default/environment precedence: PASS")
