"""Check fitted bevels in actual editor captures and native frame replay.

Keep the model mapping and craft fixed. A sidecar with empty runs leaves
both ends free, providing a rounded control independent of the missing
and malformed metadata fallbacks.
"""
import argparse
import os
from pathlib import Path
import shutil
import struct
import tempfile
import tomllib

from art_seam import encode_seams
from test_visual_art_route import STRIDES, parse, run


CODES = {608, 680, 682}
ELECTRON = "~02A8a[1.2:1.2:2:M]"
FALCON = "~02AAa[1.2:1.2:2:M]"
DESIGNS = {
    "chain": ELECTRON + FALCON + ELECTRON,
    "mismatch": ELECTRON + "~0260a",  # wider ATR cabin
    "gap": ELECTRON + FALCON + ";1,-1,0,-20,0,0,0,0",
    "single": ELECTRON,
}


def frame_count(value):
    try:
        count = int(value)
    except ValueError as error:
        raise argparse.ArgumentTypeError("expected an integer") from error
    if not 2 <= count <= 36000:
        raise argparse.ArgumentTypeError("must be between 2 and 36000")
    return count


def replay_chains(binary, out, captures, stock, env, frames):
    for mode, (kfr, png) in captures.items():
        settings = dict(env, ASTRAL_STOCK_PARTS=str(stock[mode]),
                        ASTRAL_EXPLORERS_VERIFY_REPLAY=str(frames))
        settings.pop("ASTRAL_EXPLORERS_RECORD_FRAME", None)
        settings.pop("ASTRAL_EXPLORERS_VERIFY_CAPTURE", None)
        replay = out / f"chain-{mode}-replay.png"
        run([str(binary), "--replay-frame", str(kfr), str(replay)], settings,
            out / f"chain-{mode}-replay.log", [replay], frames)
        if replay.read_bytes() != png.read_bytes():
            raise ValueError(f"{mode} native replay differs")


def changed_slots(before, after):
    header, a = parse(before)
    other, b = parse(after)
    if header != other or any(x != y for i, (x, y) in enumerate(zip(a, b)) if i != 2):
        raise ValueError("a non-vertex frame batch changed")
    # The shared frame parser includes the count in each batch.
    if a[2][:4] != b[2][:4]:
        raise ValueError("vertex topology changed")
    changed = set()
    stride = STRIDES[2]
    for k in range(4, len(a[2]), stride):
        x, y = a[2][k:k + stride], b[2][k:k + stride]
        if x == y:
            continue
        if x[24:] != y[24:] or x[4:8] != y[4:8]:
            raise ValueError("cosmetic morph changed height, material or slot")
        flags, = struct.unpack_from("<I", x, 28)
        if not flags & (1 << 24):
            raise ValueError("non-art vertex changed")
        changed.add(struct.unpack_from("<I", x, 36)[0])
    return changed


def prepare_content(dest, stock, mode):
    dest.mkdir()
    manifest = dest / "parts.toml"
    shutil.copyfile(stock, manifest)
    art = dest / "art"
    art.mkdir()
    if mode == "noart":
        return manifest
    original = stock.parent / "art"
    rows = tomllib.loads((original / "visuals.toml").read_text())["parts"]
    rows = [r for r in rows if r["code"] in CODES and r.get("assembly")]
    if {r["code"] for r in rows} != CODES:
        raise ValueError("missing stock seam fixture")
    with (art / "visuals.toml").open("w") as f:
        for row in rows:
            model = row["model"]
            f.write(f'[[parts]]\ncode={row["code"]}\nassembly=true\nmodel="{model}"\n')
            if mode == "missing-art":
                continue
            source = (original / model).parent
            folder = (art / model).parent
            folder.mkdir(parents=True)
            for src in source.iterdir():
                if src.name == "model.aem" or src.suffix == ".rgba":
                    shutil.copyfile(src, folder / src.name)
            metadata = folder / "seams.toml"
            if mode == "on":
                shutil.copyfile(source / metadata.name, metadata)
            elif mode == "off":
                free = tomllib.loads((source / metadata.name).read_text())
                for end in ("lower", "upper"):
                    free[end]["runs"] = []
                metadata.write_bytes(encode_seams(free))
            elif mode == "invalid":
                metadata.write_text("version = 1\n[lower]\n")
    return manifest


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--stock", type=Path, default=Path("content/parts.toml"))
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--frames", type=frame_count, default=5,
                        help="repetitions for replay and Vulkan capture, 2..36000 (default: 5)")
    args = parser.parse_args()
    binary = args.binary.resolve()
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env.pop("ASTRAL_KSP_PARTS", None)
    env.pop("ASTRAL_EXPLORERS_RECORD_FRAME", None)
    env.pop("ASTRAL_EXPLORERS_VERIFY_REPLAY", None)
    env.update(SDL_VIDEODRIVER="offscreen", SDL_AUDIODRIVER="dummy",
               ASTRAL_EXPLORERS_VULKAN_DEBUG="1")
    # Use the native sample count unless ASTRAL_EXPLORERS_VULKAN_MSAA is set.
    with tempfile.TemporaryDirectory(dir=out) as temp:
        root = Path(temp)
        modes = ("on", "off", "missing", "invalid", "noart", "missing-art")
        stock = {m: prepare_content(root / m, args.stock.resolve(), m) for m in modes}

        def capture(case, mode):
            craft = root / (case + ".craft")
            craft.write_text("KSP15 0 " + DESIGNS[case] + "\n")
            tag = out / f"{case}-{mode}"
            png, kfr = tag.with_suffix(".png"), tag.with_suffix(".kfr")
            settings = dict(env, ASTRAL_STOCK_PARTS=str(stock[mode]),
                            ASTRAL_EXPLORERS_VERIFY_CAPTURE=str(args.frames),
                            ASTRAL_EXPLORERS_RECORD_FRAME=str(kfr))
            run([str(binary), "--capture", str(png), "bay", "--craft", str(craft)],
                settings, tag.with_suffix(".log"), [png, kfr], args.frames)
            return kfr, png

        def identical(first, second, message):
            if any(x.read_bytes() != y.read_bytes() for x, y in zip(first, second)):
                raise ValueError(message)

        off = capture("chain", "off")
        on = capture("chain", "on")
        slots = changed_slots(off[0], on[0])
        if slots != {0, 1, 2} or off[1].read_bytes() == on[1].read_bytes():
            raise ValueError(f"expected two visible cosmetic joins, got slots {slots}")
        for mode in ("missing", "invalid"):
            identical(off, capture("chain", mode), f"{mode} metadata changed rounded art")
        identical(capture("chain", "noart"), capture("chain", "missing-art"),
                  "missing art changed procedural fallback")
        replay_chains(binary, out, {"off": off, "on": on}, stock, env, args.frames)
        print("chain: only cosmetic positions/normals changed on slots 0,1,2, "
              "fallback controls exact, both replay PNGs exact")
        for case in ("mismatch", "gap", "single"):
            identical(capture(case, "off"), capture(case, "on"),
                      f"{case}: unexpected cosmetic morph")
            print(f"{case}: complete on/off KFR and PNG byte-identical")


if __name__ == "__main__":
    main()
