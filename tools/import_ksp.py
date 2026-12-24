#!/usr/bin/env python3
"""Bake local KSP 1 stock and expansion parts for a private Astral Explorers build."""

import argparse
from collections import Counter
from hashlib import file_digest
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory

from ksp.catalogue import Unsupported, definition, distinguish_labels
from ksp.config import parse
from ksp.thumbnail import bake_thumbnail


DEFAULT_OUTPUT = Path(__file__).resolve().parents[1] / "target" / "ksp"
HEADER = "# Astral Explorers KSP import v1. Private local use only.\n"


def read_titles(roots):
    titles = {}
    for root in roots:
        for file in sorted((root / "Localization").glob("*.cfg")):
            # Localization text can contain braces and formatting instructions.
            for line in file.read_text(encoding="utf-8-sig").splitlines():
                key, _, value = line.strip().partition("=")
                if key.startswith("#") and value.strip():
                    titles[key.strip()] = value.strip()
    return titles


def literal(value):
    if isinstance(value, dict):
        return "{ " + ", ".join(f"{k} = {literal(v)}" for k, v in value.items()) + " }"
    return json.dumps(value, allow_nan=False, ensure_ascii=False)


def record(fields):
    lines = [f"{key} = {literal(value)}" for key, value in fields.items()]
    return "\n[[parts]]\n" + "\n".join(lines) + "\n"


def bake_model(game_data, cfg, part, fields, radial, output, read_model):
    model = read_model(game_data, cfg, part, radial=radial)

    # Thin plates still need a finite collision envelope.
    def dimension(span):
        if not 0 < span <= 650:
            raise ValueError(f"invalid model span {span} m")
        return max(0.051, round(span, 6))

    fields["height"] = dimension(model.height)
    if radial:
        fields["width"] = dimension(model.span)
        fields["mount_depth"] = dimension(model.depth)
    else:
        fields["width"] = dimension(model.width)
    shape = fields["profile"]["shape"]
    if shape in ("tank", "booster") or (shape == "module" and not radial):
        if profile := model.wall_profile(fields["height"], fields["width"], booster=shape == "booster"):
            fields["wall_profile"] = profile
    # Running sessions keep using their original files until exit. Give a
    # changed mesh a different name, just as textures have content-based IDs.
    mesh = output / "models" / f"{fields['code']}.aem"
    model.write(mesh)
    with mesh.open("rb") as stream:
        digest = file_digest(stream, "sha256").hexdigest()[:16]
    fields["model"] = f"models/{fields['code']}-{digest}.aem"
    mesh.rename(output / fields["model"])


def convert(game_data, output, read_model):
    roots = [game_data / "Squad", *sorted((game_data / "SquadExpansion").glob("*"))]
    titles = read_titles(roots)
    records, results, codes = [], [], {}
    (output / "models").mkdir()
    for root in roots:
        for cfg in sorted((root / "Parts").rglob("*.cfg")):
            path = cfg.relative_to(game_data).as_posix()
            try:
                parts = parse(cfg.read_text(encoding="utf-8-sig")).nodes("PART")
            except (OSError, ValueError) as error:
                results.append(dict(source=path, status="error", reason=str(error)))
                continue
            for part in parts:
                result = dict(source=path, name=part.get("name"))
                results.append(result)
                try:
                    fields, radial, notes = definition(part, titles)
                    code = fields["code"]
                    if code in codes:
                        raise ValueError(f"save code {code} conflicts with {codes[code]}")
                    bake_model(game_data, cfg, part, fields, radial, output, read_model)
                    result.update(kind=fields["kind"], notes=notes)
                    bake_thumbnail(game_data, cfg, part, output, fields, result)
                    records.append(fields)
                    codes[code] = path
                    result.update(status="imported", code=code)
                except Unsupported as reason:
                    result.update(status="skipped", reason=str(reason))
                except (OSError, ValueError, OverflowError) as error:
                    result.update(status="error", reason=str(error))
    if records:
        records.sort(key=lambda item: (item["kind"], item["title"], item["code"]))
        distinguish_labels(records)
        text = HEADER + "".join(record(item) for item in records)
        (output / "parts.toml").write_text(text, encoding="utf-8")
    (output / "report.json").write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")
    return results


def run(installation, output, read_model):
    installation = installation.expanduser().resolve()
    game_data = installation / "GameData"
    game_data = game_data.resolve() if game_data.is_dir() else installation
    if not (game_data / "Squad" / "Parts").is_dir():
        raise ValueError("expected a KSP 1 installation or GameData containing Squad/Parts")
    output = output.expanduser().resolve()
    if output.is_relative_to(game_data) or output.is_relative_to(installation):
        raise ValueError("output must be outside GameData and the KSP installation")
    output.mkdir(parents=True, exist_ok=True)
    catalogue = output / "parts.toml"
    if any(output.iterdir()) and not (
        catalogue.is_file() and catalogue.read_text(encoding="utf-8").startswith(HEADER)
    ):
        raise ValueError(f"choose an empty output directory or an earlier import, got {output}")
    with TemporaryDirectory(dir=output) as work:
        stage = Path(work)
        results = convert(game_data, stage, read_model)
        if not (stage / "parts.toml").exists():
            reasons = Counter(r["reason"] for r in results)
            raise ValueError(f"no compatible parts converted, previous import unchanged. {reasons.most_common(5)}")
        if any(record["status"] == "error" for record in results):
            return results
        # A custom output folder can be inside a checkout. Keep the
        # owner's assets out of ordinary git add operations there too.
        ignore = output / ".gitignore"
        if not ignore.exists() and not ignore.is_symlink():
            with ignore.open("x", encoding="utf-8") as stream:
                stream.write("# Private local KSP conversion\n*\n")
        # Never replace the catalogue before its referenced assets exist.
        models = output / "models"
        if models.is_symlink():
            raise ValueError("refusing to write models through a symlink")
        models.mkdir(exist_ok=True)
        for asset in (stage / "models").iterdir():
            destination = models / asset.name
            if destination.is_symlink():
                raise ValueError(f"refusing to use symlinked asset {destination}")
            if destination.exists():
                if destination.read_bytes() != asset.read_bytes():
                    raise ValueError(f"conflicting local asset {destination}")
            else:
                asset.rename(destination)
        (stage / "report.json").replace(output / "report.json")
        (stage / "parts.toml").replace(catalogue)
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("installation", type=Path, help="KSP root or GameData directory")
    parser.add_argument("--output", type=Path, default=DEFAULT_OUTPUT,
                        help="private output directory (default: target/ksp)")
    args = parser.parse_args()
    try:
        from ksp.mesh import read_model
        results = run(args.installation, args.output, read_model)
    except ModuleNotFoundError as error:
        if error.name != "PIL":
            raise
        parser.error("Pillow is required. Use a Python environment with Pillow installed.")
    except (OSError, ValueError) as error:
        parser.error(str(error))
    counts = Counter(result["status"] for result in results)
    if counts["error"]:
        for result in results:
            if result["status"] == "error":
                print(f"{result['source']}: {result['reason']}", file=sys.stderr)
        print(f"{counts['error']} conversion errors. No changes published.", file=sys.stderr)
        return 1
    print(f"{counts['imported']} imported, {counts['skipped']} skipped, 0 errors")
    print(f"{sum(bool(r.get('thumbnail')) for r in results)} editor thumbnails imported")
    print(f"Catalogue: {args.output / 'parts.toml'}")
    print(f"Details:   {args.output / 'report.json'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
