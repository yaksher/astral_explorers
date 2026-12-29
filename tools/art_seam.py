"""Authoring bridge to the Rust visual-only AEM1 seam morph.

Never change the original mesh file. Return transient AEM bytes for a
decorative preview or art-owned draw mesh. Compile tools/art_seam.rs first:
    rustc --edition 2024 -O tools/art_seam.rs -o target/art-seam/morph
"""
from __future__ import annotations

import math
import os
from pathlib import Path
import struct
import subprocess
import tomllib
from typing import Mapping


def _end(data: Mapping) -> tuple[float, list[bytes]]:
    if not isinstance(data, dict) or set(data) != {"radius", "runs"}:
        raise ValueError("invalid end metadata fields")
    radius = data["radius"]
    if isinstance(radius, bool) or not isinstance(radius, (int, float)) or not math.isfinite(radius) or not 0 < radius <= 10000:
        raise ValueError("invalid art radius")
    rows = data["runs"]
    if not isinstance(rows, list) or len(rows) > 100_000:
        raise ValueError("invalid art runs")
    encoded = []
    for r in rows:
        if not isinstance(r, dict) or set(r) != {"first", "count", "weight", "normal"}:
            raise ValueError("invalid art run fields")
        first, count, weight = r["first"], r["count"], r["weight"]
        if type(first) is not int or type(count) is not int or not 0 <= first < 2**32 or not 0 < count < 2**32:
            raise ValueError("invalid art vertex span")
        if isinstance(weight, bool) or not isinstance(weight, (int, float)) or not math.isfinite(weight) or not 0 <= weight <= 1:
            raise ValueError("invalid art weight")
        mode = {"keep": 0, "radial": 1, "cap": 2}.get(r["normal"]) if isinstance(r["normal"], str) else None
        if mode is None:
            raise ValueError("invalid art normal target")
        encoded.append(struct.pack("<IIfB3x", first, count, weight, mode))
    return radius, encoded


def _ends(metadata):
    if not isinstance(metadata, dict) or set(metadata) != {"version", "lower", "upper"} or type(metadata["version"]) is not int or metadata["version"] != 1:
        raise ValueError("invalid art metadata version/fields")
    lo_r, lo = _end(metadata["lower"])
    hi_r, hi = _end(metadata["upper"])
    if len(lo) + len(hi) > 100_000:
        raise ValueError("too many art runs")
    return (lo_r, lo), (hi_r, hi)


def encode_seams(metadata: Mapping) -> bytes:
    """Emit deterministic UTF-8 TOML for the two validated end tables."""
    _ends(metadata)  # Also limits normal names to the three literal tokens.
    lines = ["version = 1"]
    for name in ("lower", "upper"):
        end = metadata[name]
        lines.extend(("", f"[{name}]", f"radius = {end['radius']}"))
        if not end["runs"]:
            lines.append("runs = []")
            continue
        lines.append("runs = [")
        for run in end["runs"]:
            lines.append('  {{ first = {first}, count = {count}, weight = {weight}, '
                         'normal = "{normal}" }},'.format(**run))
        lines.append("]")
    return ("\n".join(lines) + "\n").encode("utf-8")


def morph_aem(blob: bytes, metadata: Mapping | str | Path,
              lower_flush: bool = False, upper_flush: bool = False,
              *, binary: str | Path | None = None) -> bytes:
    """Morph a fresh copy of the art AEM; state is externally decided.

    metadata is a parsed TOML table or path to a TOML file. Radius and
    sparse run index ranges refer only to the exported art mesh. No contact
    detection, physical catalogue, selection or simulation is involved.
    """
    if not isinstance(blob, bytes):
        raise TypeError("authored AEM must be immutable bytes")
    if isinstance(metadata, (str, Path)):
        with Path(metadata).open("rb") as source:
            metadata = tomllib.load(source)
    if type(lower_flush) is not bool or type(upper_flush) is not bool:
        raise TypeError("art seam flags must be booleans")
    (lo_r, lo), (hi_r, hi) = _ends(metadata)
    mode = int(lower_flush) | int(upper_flush) << 1
    request = struct.pack("<4sB3xIIff", b"MOR1", mode, len(lo), len(hi), lo_r, hi_r)
    request += b"".join(lo + hi) + blob
    if binary is None:
        binary = os.environ.get("ASTRAL_ART_SEAM_BIN") or Path(__file__).resolve().parents[1] / "target/art-seam/morph"
    run = subprocess.run([str(binary)], input=request, capture_output=True, check=False)
    if run.returncode:
        raise ValueError(run.stderr.decode("utf-8", "replace").strip() or "art morph failed")
    if len(run.stdout) != len(blob):
        raise ValueError("art morph changed AEM size")
    return run.stdout
