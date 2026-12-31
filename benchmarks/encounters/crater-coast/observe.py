"""Prepare an isolated Saturn driver or collect untimed accepted boundaries."""
import argparse
import os
import subprocess
from pathlib import Path


def prepare(example_dir, driver, markers):
    """Add a windows branch to the unmodified clock-free crash-records driver."""
    source = driver.read_text()
    assert "Instant" not in source and "elapsed" not in source
    for old, new in [
        ("../benchmarks/encounters/crash-records/markers.rs", "common/markers.rs"),
        ("fn main()", '#[path = "common/windows.rs"]\nmod windows;\nfn main()'),
        ("    let mut markers =", '''    if let Ok(mode) = env::var("CRATER_MODE") {
        let dir=std::path::PathBuf::from(env::var_os("CRATER_DIR").unwrap());
        windows::run(flight,pitch,ticks,&mode,&dir);
        return Ok(());
    }
    let mut markers ='''),
    ]:
        assert source.count(old) == 1
        source = source.replace(old, new)
    files = {
        "coast_counters.rs": source,
        "common/markers.rs": markers.read_text(),
        "common/windows.rs": Path(__file__).with_name("windows.rs").read_text(),
    }
    assert all(not (example_dir / name).exists() for name in files)
    for name, data in files.items():
        with (example_dir / name).open("x") as out:
            out.write(data)


def capture(pin, dest):
    """Use fresh processes on the ordinary clock and the fixed target grid."""
    dest.mkdir()
    for mode in ("natural", "common", "prefix"):
        for case in ("500", "250", "fly"):
            if mode == "prefix" and case == "fly":
                continue
            output = dest / f"{mode}-{case}"
            output.mkdir()
            ticks = 100 if mode == "prefix" else 1800
            args = ["fly", "120"] if case == "fly" else ["parked", case]
            env = dict(os.environ, CRATER_MODE=mode, CRATER_DIR=str(output),
                       ASTRAL_PHYSICS_THREADS="4")
            with (output / "windows.csv").open("xb") as out, (output / "stderr.log").open("xb") as err:
                result = subprocess.run([pin.resolve(), *args, str(ticks)], env=env,
                                        stdout=out, stderr=err, timeout=300)
            (output / "exit").write_text(f"{result.returncode}\n")
            result.check_returncode()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    prep = modes.add_parser("prepare")
    prep.add_argument("example_dir", type=Path)
    prep.add_argument("driver", type=Path)
    prep.add_argument("markers", type=Path)
    run = modes.add_parser("capture")
    run.add_argument("pin", type=Path)
    run.add_argument("dest", type=Path)
    args = parser.parse_args()
    if args.mode == "prepare":
        prepare(args.example_dir, args.driver, args.markers)
    else:
        capture(args.pin, args.dest)
