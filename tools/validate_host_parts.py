#!/usr/bin/env python3
"""Source-only validation of benign fictional host power/decorative fragments."""
from pathlib import Path
import re
import struct
import tomllib

ROOT = Path(__file__).resolve().parents[1]
ART = ROOT / "content/art"


def rows(path):
    return tomllib.loads(path.read_text())["parts"]


def code(v):
    return ord(v) if isinstance(v, str) else v


def main():
    source = tomllib.loads((ROOT / "content/parts.toml").read_text())
    stock = source["parts"] + source.get("test_parts", [])
    specs = {p["name"]: p for p in stock}
    candidate = rows(ART / "gameplay-host-parts.toml")
    visuals = rows(ART / "gameplay-host-visuals.toml")
    # Exactly these existing generic roles and exterior art IDs. Passive
    # shells deliberately omit every active field, including chute/wheel.
    expected = {
        620: ("Battery", {"charge", "capacity"}, "32-perseverance-battery"),
        621: ("Solar", {"solar"}, "33-sojourner-deck"),
        622: ("Solar", {"solar"}, "34-hubble-sa3"),
        623: ("Generator", {"generator"}, "35-mmrtg"),
        624: ("Battery", set(), "31-mercury-ringsail"),
        625: ("Battery", set(), "31-apollo-ringsail"),
        626: ("Battery", set(), "36-hubble-wheels"),
    }
    assert len(candidate) == len(visuals) == len(expected)
    assert len({code(p["code"]) for p in stock}) == len(stock)
    assert len(specs) == len(stock)
    # The same checker works before append and on the fully merged stock
    # manifest; partial or altered copies must fail rather than look unique.
    names_to_add = {p["name"] for p in candidate}
    present = [p for p in stock if code(p["code"]) in expected or p["name"] in names_to_add]
    if present:
        assert len(present) == len(candidate)
        assert {code(p["code"]): p for p in present} == {p["code"]: p for p in candidate}
    existing = [p for p in stock if p not in present]
    used_codes = {code(p["code"]) for p in existing}
    used_names = {p["name"] for p in existing}
    maps = {p["code"]: p for p in visuals}
    assert set(maps) == set(expected) and len(maps) == len(visuals)
    identity = {"name", "code", "label", "title", "kind", "category"}
    shell = {"profile", "height", "width", "dry", "impact"}
    seen = set()
    for p in candidate:
        c, name = p["code"], p["name"]
        assert type(c) is int and 620 <= c <= 639 and c not in used_codes
        assert name not in used_names and re.fullmatch(r"[A-Z][A-Za-z0-9_]*", name)
        used_codes.add(c); used_names.add(name); seen.add(c)
        generic, active, art_id = expected[c]
        baseline = specs[generic]
        geometry = shell | ({"mount_depth"} if "mount_depth" in baseline else set())
        assert set(p) == identity | geometry | active, (c, set(p))
        assert all(p[k] == baseline[k] for k in geometry | active), c
        assert p["profile"]["shape"] == "module"
        assert p["category"] == ("electrical" if active else "utility")
        assert all(p[k] for k in ("label", "title", "kind"))
        if not active:
            assert "Decorative" in p["kind"] and ("no deployment" in p["kind"] or "no control" in p["kind"])
        mapping = maps[c]
        assert set(mapping) == {"code", "model"}
        assert mapping["model"] == f"catalogue/{art_id}/model.aem"
        asset = ART / mapping["model"]
        assert asset.resolve().is_relative_to(ART.resolve()) and asset.is_file()
        raw = asset.read_bytes()
        tag, vertices, indices, maps_count = struct.unpack_from("<4sIII", raw)
        assert tag == b"AEM1" and vertices > 0 and indices > 0 and indices % 3 == 0 and maps_count == 1
        assert len(raw) == 16 + vertices * 36 + indices * 4 + maps_count * 4
        assert struct.unpack_from("<I", raw, len(raw)-4) == (1,)
        assert (asset.parent / "1.rgba").stat().st_size == 512*512*4
        print(f"{c}: {name} — {'generic ' + generic if active else 'passive decorative shell'}; {art_id}")
    assert seen == set(expected)
    print("7 unique stock candidates and matching art rows; exact existing generic values only")

if __name__ == "__main__":
    main()
