"""Additional non-clock parity and arm64 release executable identity checks."""
import csv
from hashlib import sha256
import os
from pathlib import Path
import subprocess
import sys

from driver import ARMS, CASES


def require(condition, name):
    if not condition:
        raise ValueError(name)


def identity(binary, arm):
    source = binary.parents[2] / (arm + ("-small" if binary.name == "fast_work" else "-saturn"))
    built = source / "target/release/examples" / binary.name
    data = binary.read_bytes()
    require(built.read_bytes() == data, built)
    deps = built.with_suffix(".d").read_text()
    for f in ["src/terrain.rs", "src/terrain/edits.rs", "src/terrain/edits/neighborhood.rs"]:
        require(f in deps, f)
    libs = subprocess.check_output(["otool", "-L", binary], text=True).splitlines()[1:]
    require(len(libs) == 1 and "libSystem.B.dylib" in libs[0], binary)
    text = subprocess.check_output(["otool", "-l", binary], text=True)
    section = text.split("sectname __text\n", 1)[1].split("align", 1)[0]
    base = int(section.split("addr ")[1].split()[0], 16)
    offset = int(section.split("offset ")[1].split()[0])
    tls = int(text.split("sectname __thread_data\n", 1)[1].split("size ")[1].split()[0], 16)
    symbols = subprocess.check_output(["nm", "-n", binary], text=True)
    require(("6flight7fixture" in symbols and "6flight5scene" in symbols) ==
            (binary.name == "fast_work"), binary)
    require("5edits5patch5CACHE" in symbols and "8observer" not in symbols, binary)
    require(("13edited_floors" in symbols) == (arm == "batch"), binary)
    require(("12edited_floor5CACHE" in symbols) == (arm == "stock"), binary)
    code = [s.split() for s in symbols.splitlines()
            if len(s.split()) == 3 and s.split()[1] in ("t", "T")]
    normal, = [data[int(a, 16) - base + offset:int(b, 16) - base + offset]
               for (a, _, name), (b, _, _) in zip(code, code[1:]) if name.endswith("Terrain6normal")]
    require(len(normal) > 0, binary)
    return [arm, binary.name, sha256(data).hexdigest(), len(normal), sha256(normal).hexdigest(),
            tls, *(sha256((source / f).read_bytes()).hexdigest()
                   for f in ("src/terrain.rs", "src/terrain/edits.rs"))]


def payloads(out):
    folder = out / "payload"
    folder.mkdir()
    ref = {}
    for arm in ARMS:
        for n in (1, 4, 2, 5):
            for case, args in CASES.items():
                binary = out / "bin" / arm / "saturn_crash"
                run = subprocess.run([binary, *args], text=True, check=True, timeout=40,
                                     capture_output=True, env=dict(os.environ, ASTRAL_PHYSICS_THREADS=str(n)))
                rows = list(csv.DictReader(run.stdout.splitlines()))
                for row in rows:
                    del row["step_ms"]
                require(len(rows) == int(args[-1]) and ref.setdefault(case, rows) == rows,
                        (arm, n, case))
                with (folder / f"{arm}-{n}-{case}.csv").open("x") as f:
                    writer = csv.DictWriter(f, rows[0], lineterminator="\n")
                    writer.writeheader()
                    writer.writerows(rows)


if __name__ == "__main__":
    root = Path(sys.argv[1])
    output = csv.writer(sys.stdout, lineterminator="\n")
    output.writerow("arm binary sha256 normal_bytes normal_sha256 thread_data terrain_sha256 edits_sha256".split())
    for exe in ("saturn_crash", "fast_work"):
        x, y = (identity(root / "bin" / a / exe, a) for a in ARMS)
        require(x[2] != y[2] and x[4] != y[4] and x[6:] != y[6:], exe)
        output.writerows((x, y))
    if len(sys.argv) == 2:
        payloads(root)
