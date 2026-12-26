"""Build a local terrain atlas with native frames and browsable game grids."""

import argparse
import base64
import csv
import json
import os
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
from urllib.parse import urlparse

from PIL import Image

import find
import provenance
import stats


ROOT = find.ROOT
STATIC = Path(__file__).with_name("gallery")
VIEWS = ROOT / "benchmarks/frame/terrain_views.csv"
GROUPS = {
    "Inner system": "Mercury Venus Earth Moon Mars Phobos Deimos",
    "Asteroid belt": "Ceres Vesta",
    "Jupiter": "Io Europa Ganymede Callisto",
    "Saturn": "Enceladus Titan Iapetus",
    "Uranus": "Miranda Titania",
    "Neptune": "Triton",
    "Pluto system": "Pluto Charon",
}


def inventory():
    """Match camera and guide records to the exact packed products."""
    with VIEWS.open(encoding="utf-8", newline="") as src:
        cameras = list(csv.DictReader(src))
    order = [name for group in GROUPS.values() for name in group.split()]
    if (order != [c["body"] for c in cameras] or len(order) != len(set(order))
            or set(order) != set(find.WORLDS)
            or {p.stem for p in find.DATA.glob("*.dem")} != {n.lower() for n in order}):
        raise ValueError("Expected one camera and one grid per solid world")
    worlds = {r["body"]: r for r in find.game_rows()}
    for cam in cameras:
        world = worlds[cam["body"]]
        world["camera"] = [float(cam[k]) for k in ("latitude", "east", "light")]
        if not all(abs(v) <= limit for v, limit in zip(world["camera"], [90, 180, 90])):
            raise ValueError(f"Bad camera for {world['body']}")
        world["group"] = next(g for g, names in GROUPS.items() if world["body"] in names.split())
        world["source"] = Path(world["source"]).name
        world["layers"] = list(provenance.SOURCES.get(world["body"].lower(), ("Published model",)))
    with (find.DATA / "catalog.csv").open(encoding="utf-8", newline="") as src:
        records = list(csv.DictReader(src))
    if any(urlparse(r[k]).scheme not in ("https", "http")
           for r in records for k in ("source", "download")):
        raise ValueError("Unexpected archive URL")
    for r in records:
        r["names"] = sorted(set.union(*(find.aliases(n) for n in r["body"].split(" and "))))
    return {"worlds": [worlds[n] for n in order], "records": records}


def write_page(data, out):
    """Inline the interface, keep the 21 larger DEM payloads lazy."""
    index = json.dumps(data, separators=(",", ":"), ensure_ascii=False, allow_nan=False)
    template = (STATIC / "index.html").read_text(encoding="utf-8")
    for label, content in (
        ("{{STYLE}}", (STATIC / "atlas.css").read_text(encoding="utf-8")),
        ("{{SCRIPT}}", (STATIC / "atlas.js").read_text(encoding="utf-8")),
        ("{{INVENTORY}}", index.replace("<", r"\u003c")),
    ):
        if template.count(label) != 1:
            raise ValueError(f"Missing or duplicate {label} in atlas page")
        template = template.replace(label, content)
    (out / "index.html").write_text(template, encoding="utf-8")


def write_grid(world, out):
    # Browsers restrict file: fetch. A classic local script can deliver a
    # byte-exact DEM without a web server. Never execute text from a survey.
    source = (ROOT / world["download"]).read_bytes()
    magic, width, flags, scale = stats.HEADER.unpack_from(source)
    if magic != b"DEM\x01" or width != world["width"] or flags not in (0, 1) or not scale > 0:
        raise ValueError("Terrain changed while building atlas")
    name = world["body"]
    weights = provenance.read_weights(name.lower(), source)
    if flags and not weights:
        raise ValueError(f"Missing source masks for partial terrain on {name}")
    with (out / f"{name}.js").open("wb") as stream:
        stream.write(f'loadTerrain("{name}","'.encode("ascii"))
        stream.write(base64.b64encode(source))
        stream.write(b'","')
        stream.write(base64.b64encode(weights))
        stream.write(b'");\n')


def check_view(path, dimensions):
    with Image.open(path) as image:
        if image.format != "PNG" or image.size != dimensions or image.mode not in ("RGB", "RGBA"):
            raise ValueError(f"Unexpected capture format or dimensions for {path}")
        w, h = image.size
        bg = image.getpixel((0, 0))
        samples = [(0, h-1), (w-1, h-1), (w-1, 0), (w//2, 0), (w//2, h-1)]
        if (any(image.getpixel(point) != bg for point in samples)
                or max(image.getpixel((w//2, h//2))[:3]) <= max(bg[:3]) + 8):
            raise ValueError(f"Expected an isolated terrain view in {path}")


def build(out, binary=None, panel=False, frames=None):
    """Prepare all files before publishing a new index. Leave unrelated files alone."""
    if (binary is None) == (frames is None):
        raise ValueError("Supply either a game binary or an existing frame directory")
    data = inventory()
    out.parent.mkdir(parents=True, exist_ok=True)
    dimensions = (3456, 2234) if panel else (1440, 900)
    with TemporaryDirectory(dir=out.parent) as tmp:
        work = Path(tmp) / "atlas"
        work.mkdir()
        env = {k: v for k, v in os.environ.items() if not k.startswith("ASTRAL_EXPLORERS_")}
        env.update(ASTRAL_EXPLORERS_TERRAIN="0.35", XDG_DATA_HOME=str(Path(tmp) / "data"))
        if panel:
            env["ASTRAL_EXPLORERS_PANEL"] = "1"
        for world in data["worlds"]:
            name = world["body"]
            png = work / f"{name}.png"
            if frames is not None:
                shutil.copyfile(frames / png.name, png)
            else:
                args = [f"{v:g}" for v in world["camera"]]
                subprocess.run([binary, "--capture", png, "terrain", name, *args],
                               cwd=ROOT, env=env, check=True)
            check_view(png, dimensions)
            write_grid(world, work)
        # Include the complete source notes and credits with any copied atlas.
        for path in find.DATA.glob("*.md"):
            shutil.copyfile(path, work / (path.name + ".txt"))
        write_page(data, work)
        out.mkdir(parents=True, exist_ok=True)
        for path in sorted(work.iterdir(), key=lambda p: p.name == "index.html"):
            path.replace(out / path.name)
    return out / "index.html"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--binary", type=Path, help="desktop game executable")
    source.add_argument("--frames", type=Path, help="verified reference captures named BODY.png")
    parser.add_argument("--out", type=Path, default=ROOT / "target/terrain-gallery")
    parser.add_argument("--panel", action="store_true", help="use 3456 × 2234 stills")
    args = parser.parse_args()
    print(build(args.out.resolve(), args.binary.resolve() if args.binary else None,
                args.panel, args.frames))


if __name__ == "__main__":
    main()
