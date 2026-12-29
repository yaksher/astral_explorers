#!/usr/bin/env python3
"""Asset-specific checks and compact preview using the shared art morph.

No join selection or morph algorithm is duplicated here. Four explicit
visual flag modes test the single authored AEM through tools/art_seam.py.
"""
import argparse
import hashlib
import importlib.util
import tomllib
import math
from pathlib import Path
import struct
import sys
import tempfile

sys.dont_write_bytecode = True
import generate as art


def load_helper(path):
    spec = importlib.util.spec_from_file_location("astral_shared_art_seam", path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot import shared seam helper: {path}")
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


def check(condition, message):
    if not condition:
        raise ValueError(message)


def record(data, index):
    return data[16 + 36*index:16 + 36*(index+1)]


def metadata_indices(metadata, end):
    runs = metadata[end]["runs"]
    return {i for run in runs for i in range(run["first"], run["first"]+run["count"])}


def verify(blob, metadata, rgba, helper, envelope):
    original_vertices, indices = art.validate(blob, rgba, envelope)
    lower_ids = metadata_indices(metadata, "lower")
    upper_ids = metadata_indices(metadata, "upper")
    check(not lower_ids.intersection(upper_ids), "overlapping end ranges")
    check(metadata["lower"]["radius"] != metadata["upper"]["radius"], "ends must remain distinct visual circles")
    modes = {
        "Mismatch / unattached": (False, False),
        "Lower visual match": (True, False),
        "Upper visual match": (False, True),
        "Both visual matches": (True, True),
    }
    results = {}
    for label, (lower, upper) in modes.items():
        result = helper.morph_aem(blob, metadata, lower_flush=lower, upper_flush=upper)
        vertices, actual_indices = art.validate(result, rgba, envelope)
        check(actual_indices == indices, f"{label}: indices changed")
        check(result[:16] == blob[:16] and result[16+36*len(vertices):] == blob[16+36*len(vertices):],
              f"{label}: AEM framing, indices or map IDs changed")
        if not lower and not upper:
            check(result == blob, "mismatched or unattached mode must be byte-identical")
        changed_ids = (lower_ids if lower else set()) | (upper_ids if upper else set())
        for i, (old, new) in enumerate(zip(original_vertices, vertices)):
            if i not in changed_ids:
                check(record(result, i) == record(blob, i), f"{label}: untouched vertex {i} changed")
            check(old[1] == new[1] and old[6:] == new[6:], f"{label}: height, UV or material changed")
            if i in changed_ids:
                check(abs(sum(n*n for n in new[3:6])-1.) < 2e-6, f"{label}: invalid normal {i}")
        # At each matched contact, both the shell and the duplicate flat
        # end perimeter must reach this end's independent visual circle.
        width, height = envelope
        for end, active, y in (("lower", lower, 0.), ("upper", upper, height)):
            if not active:
                continue
            target = metadata[end]["radius"]
            contact = [i for i in metadata_indices(metadata, end)
                       if abs(original_vertices[i][1]-y) <= height*1e-6]
            check(len(contact) == 2*art.SEGMENTS+1, f"{label}: incomplete {end} contact")
            for i in contact:
                x, _, z, nx, ny, nz, *_ = vertices[i]
                check(abs(math.hypot(x,z)-target) <= width*2e-6,
                      f"{label}: {end} radius not flush at {i}")
                if i < len(art.RINGS)*(art.SEGMENTS+1):
                    check(abs(ny) < 2e-6, f"{label}: contact side normal not radial")
                else:
                    check(abs(nx) < 2e-6 and abs(nz) < 2e-6, f"{label}: cap normal not axial")
        results[label] = (result, vertices)
        print(f"{label}: {sum(record(result,i)!=record(blob,i) for i in range(len(vertices)))} changed vertices, sha256={hashlib.sha256(result).hexdigest()}")

    both = results["Both visual matches"][0]
    for label, affected in (("Lower visual match", lower_ids), ("Upper visual match", upper_ids)):
        single = results[label][0]
        for i in affected:
            check(record(both,i) == record(single,i), f"opposite end unexpectedly changes {label} vertex {i}")
    return results, indices


def comparison(results, indices, rgba, envelope, output):
    from PIL import Image, ImageDraw, ImageFont

    title = "LunarTaper - one AEM, optional visual end morphs"
    labels = tuple(results)
    cell = 384
    gap = 12
    title_height = 38
    label_height = 27
    image = Image.new("RGB", (2*cell+3*gap, title_height+2*(cell+label_height)+3*gap), (25,32,42))
    draw = ImageDraw.Draw(image)
    try:
        font = ImageFont.load_default(size=16)
        heading = ImageFont.load_default(size=18)
    except TypeError:
        font = heading = ImageFont.load_default()
    draw.text((gap, 10), title, font=heading, fill=(235,238,241))
    with tempfile.TemporaryDirectory(prefix="lunartaper-seam-preview-") as tmp:
        for i, label in enumerate(labels):
            x = gap+(i%2)*(cell+gap)
            y = title_height+gap+(i//2)*(cell+label_height+gap)
            if i == 0:
                still = Image.open(art.HERE / "preview.png")
            else:
                p = Path(tmp) / f"mode-{i}.png"
                art.preview(results[label][1], indices, rgba, envelope, p)
                still = Image.open(p)
            with still:
                image.paste(still.resize((cell,cell), Image.Resampling.LANCZOS), (x,y))
            draw.text((x+8,y+cell+5), label, font=font, fill=(222,226,230))
    image.save(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--helper", type=Path, default=art.HERE.parents[2] / "tools/art_seam.py")
    parser.add_argument("--preview", action="store_true")
    args = parser.parse_args()
    helper = load_helper(args.helper)
    blob = (art.HERE/"model.aem").read_bytes()
    rgba = (art.HERE/"1.rgba").read_bytes()
    metadata = tomllib.loads((art.HERE/"seams.toml").read_text())
    envelope = art.visual_envelope()
    check(metadata == art.seam_metadata(envelope), "metadata no longer matches author source")
    results, indices = verify(blob, metadata, rgba, helper, envelope)
    if args.preview:
        comparison(results, indices, rgba, envelope, art.HERE/"seam-preview.png")
    print("Single original AEM validated; independent visual end flags, untouched body and UV/material verified.")


if __name__ == "__main__":
    main()
