#!/usr/bin/env python3
"""Exercise the production capture, KFR replay and swapchain entry points.

No game/imported assets are required for the independent tiny depth/HUD
oracle. This script uses stock parts for the other captures.
"""
import argparse
import os
from pathlib import Path
import struct
import subprocess
import zlib

def fixture(path):
    s=[0.0]*92
    s[0:2]=[64.,64.]
    s[23:26]=[0.,0.,1.]
    s[26:29]=[1.,0.,0.]
    s[29:32]=[0.,1.,0.]
    s[32:35]=[32.,32.,32.]
    s[39:42]=[0.,0.,-1.]
    s[59:68]=[1.,0.,0.,0.,1.,0.,0.,0.,1.]
    s[11]=s[69]=s[70]=-1.
    header=b"KFR\x0f"+struct.pack("<IIffQII92f",64,64,64.,64.,1,6,0,*s)
    # A near red triangle is submitted first, then a farther blue one.
    # Both occupy the same central region. The far triangle also extends
    # further to the left. A green HUD quad must cover both at the center.
    def tri(coords,z,color):
        return b"".join(struct.pack("<6f4I",(x-32)*z/32,(32-y)*z/32,z,0.,0.,-1.,color,0,0,0)
                        for x,y in coords)
    near=tri([(20,16),(44,16),(32,48)],2.,0xff0000ff)
    far=tri([(10,10),(54,10),(32,60)],4.,0x0000ffff)
    hud=b"".join(struct.pack("<ffI",x,y,0x00ff00ff) for x,y in
                 [(28,29),(36,29),(36,36),(28,29),(36,36),(28,36)])
    # Asymmetric diagnostic quad, away from the central HUD and both
    # triangles. Test its center and the two singly mirrored centers.
    hud+=b"".join(struct.pack("<ffI",x,y,0xd82ab4ff) for x,y in
                  [(6,46),(13,46),(13,53),(6,46),(13,53),(6,53)])
    def batch(n,data=b""):return struct.pack("<I",n)+data
    record=header+batch(12,hud)+batch(0)+batch(6,near+far)+batch(6,struct.pack("<6I",0,1,2,3,4,5))
    record+=batch(0)*11
    path.write_bytes(record+struct.pack("<I",zlib.crc32(record)))

MARK = (180, 42, 216, 255)  # BGRA, RGBA fixture 0xd82ab4ff
MARK_X, MARK_Y = 9, 49
SIZE = 64


def check_depth_hud(raw, samples):
    """Reject horizontal and vertical flips even with python -O."""
    if len(raw) != SIZE * SIZE * 4:
        raise AssertionError(f"MSAA {samples}: incorrect BGRA size {len(raw)}")

    def pixel(x, y):
        offset = 4 * (y * SIZE + x)
        return tuple(raw[offset:offset + 4])

    center = pixel(MARK_X, MARK_Y)
    if center != MARK:
        raise AssertionError(f"MSAA {samples}: asymmetric HUD mark at {(MARK_X, MARK_Y)}: expected {MARK}, got {center}")
    for x, y in ((SIZE - 1 - MARK_X, MARK_Y), (MARK_X, SIZE - 1 - MARK_Y)):
        if pixel(x, y) == MARK:
            raise AssertionError(f"MSAA {samples}: unexpected mirrored HUD mark at {(x, y)}")
    b,g,r,a = pixel(32,20)
    if not (r > b + 80 and r > g + 80):
        raise AssertionError(f"MSAA {samples}: near depth color {pixel(32,20)}")
    b,g,r,a = pixel(14,14)
    if not (b > r + 80 and b > g + 80):
        raise AssertionError(f"MSAA {samples}: far depth color {pixel(14,14)}")
    if pixel(32,32) != (0,255,0,255):
        raise AssertionError(f"MSAA {samples}: HUD center {pixel(32,32)}")


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("binary",type=Path)
    parser.add_argument("--out",type=Path,default=Path("target/vulkan-check"))
    parser.add_argument("--window",action="store_true",help="also acquire and submit three swapchain images")
    parser.add_argument("--fixture-only",action="store_true",help="only the independent 1x/4x depth, HUD and orientation fixture")
    args=parser.parse_args()
    if args.fixture_only and args.window:
        parser.error("--fixture-only excludes --window")
    out=args.out.resolve();out.mkdir(parents=True,exist_ok=True)
    env={**os.environ}
    env.pop("ASTRAL_EXPLORERS_RECORD_FRAME",None)
    env.pop("ASTRAL_EXPLORERS_VERIFY_REPLAY",None)
    env.pop("ASTRAL_EXPLORERS_FIRST_FRAME",None)
    env.pop("ASTRAL_EXPLORERS_PANEL",None)
    env.pop("ASTRAL_EXPLORERS_PROFILE",None)
    env["ASTRAL_EXPLORERS_VULKAN_DEBUG"]="1"
    def run(*argv,extra=None,success=True):
        result=subprocess.run([str(args.binary.resolve()),*map(str,argv)],env={**env,**(extra or {})},capture_output=True,timeout=180)
        err=result.stderr.decode(errors="replace")
        # The SDK may send validation messages to stdout, even when it
        # also carries the raw BGRA readback. Check both streams.
        if b"Validation Error" in result.stdout:
            raise AssertionError(result.stdout[:4096].decode(errors="replace"))
        if "Validation Error" in err or "Assertion failure" in err or "[mvk-error]" in err:
            raise AssertionError(err)
        if (result.returncode==0)!=success:
            raise AssertionError((argv,result.returncode,err))
        if success and "SDL GPU driver: vulkan" not in err:
            raise AssertionError("Expected a Vulkan build. On macOS build with --features vulkan.")
        if success and extra and "ASTRAL_EXPLORERS_VULKAN_MSAA" in extra:
            requested = extra["ASTRAL_EXPLORERS_VULKAN_MSAA"]
            if f"Vulkan MSAA: {requested}" not in err:
                raise AssertionError(f"Expected MSAA {requested}: {err}")
        if success and not argv and "Presented 3 Vulkan smoke frames" not in err:
            raise AssertionError("Vulkan window closed before presenting three frames")
        if success and extra and extra.get("ASTRAL_EXPLORERS_VULKAN_WINDOW_TIMINGS"):
            rows=[line.split(",")[1:] for line in err.splitlines() if line.startswith("window_ns,")]
            assert len(rows)==int(extra["ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES"]),err
            for i,row in enumerate(rows):
                frame,w,h,scene,total,acquire,cb,enc,sub=map(int,row)
                assert frame==i and min(w,h)>0 and total>=acquire+cb+enc+sub,row
        print(err.strip())
        return result.stdout
    record=out/"depth.kfr";fixture(record)
    for samples in ("1","4"):
        png=out/f"depth-{samples}.png"
        raw=run("--replay-frame",record,png,extra={"ASTRAL_EXPLORERS_FIRST_FRAME":"bgra","ASTRAL_EXPLORERS_VERIFY_REPLAY":"2","ASTRAL_EXPLORERS_VULKAN_MSAA":samples})
        check_depth_hud(raw, samples)
    if args.fixture_only:
        print("Vulkan depth/HUD and orientation fixture passed at 1x and 4x.")
        return
    alias=out/"alias.kfr"
    alias.unlink(missing_ok=True);os.link(record,alias)
    original=record.read_bytes()
    run("--replay-frame",record,alias,success=False)
    assert record.read_bytes()==original
    invalid=out/"truncated.kfr";invalid.write_bytes(original[:-1])
    absent=out/"invalid.png";absent.unlink(missing_ok=True)
    run("--replay-frame",invalid,absent,success=False);assert not absent.exists()
    for name,scene in [("bay",["bay"]),("flight",["flight","1"]),("map",["map","1500"]),("track",["track","8.6","pair"])]:
        png=out/f"{name}.png";kfr=out/f"{name}.kfr";replay=out/f"{name}-replay.png"
        run("--capture",png,*scene,extra={"ASTRAL_EXPLORERS_RECORD_FRAME":str(kfr)})
        run("--replay-frame",kfr,replay,extra={"ASTRAL_EXPLORERS_VERIFY_REPLAY":"2"})
        assert png.read_bytes()==replay.read_bytes(),name
    if args.window:
        run(extra={"ASTRAL_EXPLORERS_VULKAN_SMOKE_FRAMES":"3",
                   "ASTRAL_EXPLORERS_VULKAN_WINDOW_TIMINGS":"1"})
    print("Vulkan depth/HUD, same-file/invalid record guards, stock bay/flight/map/track capture and repeat replay checks passed.")
if __name__=="__main__":main()
