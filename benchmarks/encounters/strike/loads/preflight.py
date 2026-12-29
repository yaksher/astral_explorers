"""Additional non-clock parity and arm64 release executable identity checks."""
import csv
from hashlib import sha256
import os
import re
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
    for f in ["src/thermal.rs", "src/debris.rs", "src/thermal/exchange.rs"]:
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
    require("5probe5Piece" not in symbols and "5probe5flush" not in symbols, binary)
    for variant, method in (("stock", "7predict"), ("trial", "16predict_fragment")):
        matching = any("7Thermal" + method in line and "ReleasedFeed6masses" in line
                       for line in symbols.splitlines())
        require(matching == (arm == variant), (binary, method))
    code = [s.split() for s in symbols.splitlines()
            if len(s.split()) == 3 and s.split()[1] in ("t", "T")]
    piece, = [data[int(a, 16) - base + offset:int(b, 16) - base + offset]
               for (a, _, name), (b, _, _) in zip(code, code[1:]) if name.endswith("6Debris10step_piece")]
    require(len(piece) > 0, binary)
    section_name, = [name for _, _, name in code if name.endswith("6Debris10step_piece")]
    assembly = subprocess.check_output(["xcrun", "llvm-objdump", "--disassemble-symbols=" + section_name,
                                        "--no-show-raw-insn", binary], text=True)
    frame = 0
    # Include the pre-indexed register save and every immediate stack allocation.
    for line in assembly.splitlines()[6:]:
        if m := re.search(r"\[sp, #-(0x[0-9a-f]+)\]!", line):
            frame += int(m[1], 16)
        elif m := re.search(r"sub\s+sp, sp, #(0x[0-9a-f]+)(, lsl #12)?", line):
            frame += int(m[1], 16) << (12 if m[2] else 0)
        if "ldr" in line and "[x0," in line:
            break
    require(frame > 0, binary)
    return [arm, binary.name, sha256(data).hexdigest(), len(piece), sha256(piece).hexdigest(),
            tls, frame, *(sha256((source / f).read_bytes()).hexdigest()
                   for f in ("src/thermal.rs", "src/debris.rs"))]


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
    output.writerow("arm binary sha256 piece_bytes piece_sha256 thread_data frame_bytes thermal_sha256 debris_sha256".split())
    for exe in ("saturn_crash", "fast_work"):
        x, y = (identity(root / "bin" / a / exe, a) for a in ARMS)
        require(x[2] != y[2] and x[4] != y[4] and x[7:] != y[7:], exe)
        output.writerows((x, y))
    if len(sys.argv) == 2:
        payloads(root)
