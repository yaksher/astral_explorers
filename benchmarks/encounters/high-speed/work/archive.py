"""Package unmodified release CSVs, step digests, run order and executable IDs."""
from pathlib import Path
import sys
from zipfile import ZIP_DEFLATED, ZipFile

target, output = map(Path, sys.argv[1:])
with ZipFile(output, "x", compression=ZIP_DEFLATED, compresslevel=9) as z:
    z.write(target / "arm-sha.csv", "arm-sha.csv")
    for name in ("base", "cache", "patch", "both"):
        for size in ("one", "trace"):
            for case in ("500", "250", "fly"):
                file = f"{name}-{size}/{case}.trace"
                z.write(target / file, file)
        source = {"base": "small-trace/00-stock.csv", "cache": "small-trace/00-cache.csv"}.get(
            name, f"small-{name}-trace/00-cache.csv"
        )
        z.write(target / source, f"{name}-small-1.csv")
        z.write(target / f"{name}-small-4.csv", f"{name}-small-4.csv")
    for folder in ("paired-1", "small-1", "four-1"):
        z.write(target / f"{folder}-order.txt", f"{folder}-order.txt")
        for file in sorted((target / folder).glob("*.csv")):
            name = file.name
            if folder == "small-1":
                name = name.replace("-", "-small-", 1)
            z.write(file, ("four/" if folder == "four-1" else "first/") + name)
