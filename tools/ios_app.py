#!/usr/bin/env python3
"""Build/stage the single-scene iOS application; no automatic signing setup."""
import argparse
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGETS = {
    "aarch64-apple-ios": ("iphoneos", "iPhoneOS"),
    "aarch64-apple-ios-sim": ("iphonesimulator", "iPhoneSimulator"),
    "x86_64-apple-ios": ("iphonesimulator", "iPhoneSimulator"),
}
def run(*args, **kwargs):
    subprocess.run(args, check=True, **kwargs)

def copy_assets(root, content):
    original = root / "content"
    content.mkdir()
    # Keep resources byte-for-byte and their relative visual paths. Do not
    # include authoring scripts, unused previews or untrusted local imports.
    for name in ("parts.toml", "rocks.toml", "suit.toml"):
        source = original / name
        if name == "parts.toml" or source.is_file():
            shutil.copyfile(source, content / name)
    art = original / "art"
    manifest_source = art / "visuals.toml"
    if art.is_symlink() or not art.is_dir() or manifest_source.is_symlink() or not manifest_source.is_file():
        raise ValueError("Missing ordinary content/art/visuals.toml; use a full content/art checkout")
    for source in sorted(art.rglob("*")):
        if source.is_symlink() or not source.is_file():
            continue
        if source.name not in ("model.aem", "seams.toml", "visuals.toml") and not re.fullmatch(r"[0-9]+\.rgba", source.name):
            continue
        dst = content / "art" / source.relative_to(art)
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, dst)
    # An absent, empty or symlinked sidecar is not equivalent to a complete
    # stock art checkout. Check every mapped model in the copied bundle.
    import tomllib
    manifest = content / "art/visuals.toml"
    if not manifest.is_file() or manifest.is_symlink():
        raise ValueError("Missing ordinary bundled art/visuals.toml")
    parts = tomllib.loads(manifest.read_text()).get("parts")
    if not isinstance(parts, list) or not parts:
        raise ValueError("Expected a nonempty bundled art/visuals.toml parts list")
    for row in parts:
        relative = Path(row["model"])
        if relative.is_absolute() or ".." in relative.parts or not (manifest.parent / relative).is_file():
            raise ValueError(f"Missing bundled artwork {relative}; use a full content/art checkout")
        model = manifest.parent / relative
        # The AEM1 trailer identifies authored map IDs; copy rules
        # preserve all these relative pages, reject missing files.
        import struct
        with model.open("rb") as f:
            tag, vertices, indices, layers = struct.unpack("<4sIII", f.read(16))
            if tag != b"AEM1" or not vertices or not indices or indices % 3 or layers > 255 or model.stat().st_size != 16 + 36*vertices + 4*indices + 4*layers:
                raise ValueError(f"Invalid AEM header: {relative}")
            f.seek(16 + 36*vertices + 4*indices)
            for _ in range(layers):
                page, = struct.unpack("<I", f.read(4))
                image = model.parent / f"{page}.rgba"
                if not image.is_file() or image.stat().st_size != 512*512*4:
                    raise ValueError(f"Missing or invalid bundled page {relative}: {page}.rgba")

def validate_parameters(identifier, version):
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9.-]*", identifier):
        raise ValueError("Invalid explicit bundle identifier")
    if not re.fullmatch(r"[0-9]+(?:\.[0-9]+){1,2}", version) or tuple(map(int, version.split("."))) < (17, 0):
        raise ValueError("Minimum iOS version must be 17.0 or newer")

def stage(root, binary, destination, target, identifier, version):
    sdk, platform = TARGETS[target]
    validate_parameters(identifier, version)
    # An isolated fresh bundle prevents stale art from prior builds. The
    # published path is created only after resource verification succeeds.
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="ios-stage-", dir=destination.parent) as temporary:
        bundle = Path(temporary) / destination.name
        bundle.mkdir()
        plist = plistlib.loads((root / "native/Info-ios.plist").read_bytes())
        plist.update(CFBundleIdentifier=identifier, MinimumOSVersion=version,
                     CFBundleSupportedPlatforms=[platform], DTPlatformName=sdk)
        (bundle / "Info.plist").write_bytes(plistlib.dumps(plist))
        exe = bundle / "astral-explorers"
        shutil.copyfile(binary, exe)
        exe.chmod(0o755)
        copy_assets(root, bundle / "content")
        if destination.exists() or destination.is_symlink():
            # Never remove an arbitrary existing directory by guessing.
            raise FileExistsError(f"{destination} already exists; choose a fresh --output or remove the previous generated bundle")
        bundle.rename(destination)
    return destination

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--target", choices=TARGETS, default="aarch64-apple-ios-sim")
    p.add_argument("--output", type=Path, required=True)
    p.add_argument("--identifier", default="local.astralexplorers")
    p.add_argument("--minimum-os", default="17.0")
    p.add_argument("--identity", help="Existing signing identity for physical device (no automatic setup)")
    p.add_argument("--profile", type=Path, help="Existing matching development provisioning profile")
    p.add_argument("--entitlements", type=Path, help="Existing matching entitlements plist")
    args=p.parse_args()
    output=args.output.absolute()
    try:
        validate_parameters(args.identifier, args.minimum_os)
    except ValueError as error:
        p.error(str(error))
    if output.suffix != ".app":
        p.error("--output must name an .app directory")
    if output.exists() or output.is_symlink():
        p.error("Output already exists; choose a fresh --output")
    physical=args.target=="aarch64-apple-ios"
    signing=(args.identity,args.profile,args.entitlements)
    if physical and any(x is None for x in signing):
        p.error("Physical device requires --identity, --profile, and --entitlements")
    if not physical and any(x is not None for x in signing):
        p.error("Simulator uses ad-hoc signing; do not provide device signing arguments")
    if shutil.which("xcrun") is None:
        p.error("Full Xcode with iOS SDK and Rust target is required (macOS)")
    sdk=TARGETS[args.target][0]
    env=os.environ.copy()
    env["IPHONEOS_DEPLOYMENT_TARGET"]=args.minimum_os
    env["SDKROOT"]=subprocess.check_output(["xcrun","--sdk",sdk,"--show-sdk-path"],text=True).strip()
    # Resolve caller-relative overrides before switching to the workspace root.
    if "CARGO_TARGET_DIR" in env:
        env["CARGO_TARGET_DIR"]=str(Path(env["CARGO_TARGET_DIR"]).absolute())
    metadata=subprocess.check_output(
        ["cargo","metadata","--frozen","--no-deps","--format-version","1"],cwd=ROOT,env=env)
    target_dir=Path(json.loads(metadata)["target_directory"])
    # Match Rust and clang deployment targets; no automatic rustup download.
    run("cargo","build","--release","--locked","--target",args.target,"--bin","astral-explorers",cwd=ROOT,env=env)
    binary=target_dir/args.target/"release/astral-explorers"
    # Sign a private staged bundle, publish only when code signature verifies.
    output.parent.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="ios-sign-",dir=output.parent) as tmp:
        app=stage(ROOT,binary,Path(tmp)/output.name,args.target,args.identifier,args.minimum_os)
        if physical:
            shutil.copyfile(args.profile,app/"embedded.mobileprovision")
            run("codesign","--force","--sign",args.identity,"--entitlements",str(args.entitlements),str(app))
        else:
            run("codesign","--force","--sign","-",str(app))
        run("codesign","--verify","--strict",str(app))
        if output.exists() or output.is_symlink():
            raise FileExistsError(output)
        app.rename(output)
    print(output)
if __name__=="__main__":
    main()
