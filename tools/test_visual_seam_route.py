"""Actual neutral decorative art seam captures. No flight or simulation.

The temporary content roots use identical stock manifest and hard-linked
authored visual data, changing only the optional seam metadata/opt-in.
"""
from pathlib import Path
import argparse
import os
import shutil
import struct
import subprocess
import tempfile
import tomllib
import zlib

STRIDES=(12,20,40,4,64,32,32,32,32,56,1,20,1,20,64)
CODES=(608,640,641)

def frame(path):
    b=path.read_bytes()
    if b[:4]!=b"KFR\x09" or zlib.crc32(b[:-4])!=struct.unpack_from("<I",b,len(b)-4)[0]:
        raise ValueError("wrong frame version/checksum")
    pos=404; batches=[]
    for stride in STRIDES:
        n=struct.unpack_from("<I",b,pos)[0]
        end=pos+4+n*stride
        if end>len(b)-4: raise ValueError("truncated counted batch")
        batches.append(b[pos+4:end]);pos=end
    if pos!=len(b)-4: raise ValueError("wrong frame length")
    return b[:404],batches

def change_slots(before,after):
    header,a=before;other,b=after
    if header!=other or any(x!=y for i,(x,y) in enumerate(zip(a,b)) if i!=2):
        raise ValueError("a non-vertex frame batch changed")
    if len(a[2])!=len(b[2]): raise ValueError("vertex topology changed")
    changed=set()
    for k in range(0,len(a[2]),40):
        x,y=a[2][k:k+40],b[2][k:k+40]
        if x!=y:
            if x[24:]!=y[24:]: raise ValueError("cosmetic morph changed flags/material/slot")
            flags,=struct.unpack_from("<I",x,28)
            if not flags&(1<<24): raise ValueError("non-art vertex changed")
            changed.add(struct.unpack_from("<I",x,36)[0])
    return changed

def call(cmd,env,log):
    proc=subprocess.run(cmd,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,timeout=120)
    log.write_bytes(proc.stdout)
    if proc.returncode or b"Validation Error" in proc.stdout or b"Assertion failure" in proc.stdout:
        raise RuntimeError(f"capture/replay failed: {log}")

def prepare_content(dest,source,mode):
    dest.mkdir();shutil.copyfile(source,dest/"parts.toml")
    art=dest/"art";art.mkdir()
    if mode=="noart": return dest/"parts.toml"
    original=source.parent/"art"
    rows=tomllib.loads((original/"visuals.toml").read_text())["parts"]
    with (art/"visuals.toml").open("w") as f:
        for row in rows:
            if row["code"] not in CODES:continue
            name=Path(row["model"]);folder=art/name.parent
            folder.mkdir(parents=True,exist_ok=True)
            original_folder=(original/name).parent
            if mode!="missing-art":
                for src in original_folder.iterdir():
                    if src.name=="model.aem" or src.suffix==".rgba":
                        os.link(src,folder/src.name)
            if mode=="invalid":
                (folder/"seams.json").write_text('{"version":1,"lower":{}}')
            elif mode!="missing":
                os.link(original_folder/"seams.json",folder/"seams.json")
            f.write(f'[[parts]]\ncode={row["code"]}\nassembly=true\nmodel="{row["model"]}"\n')
            if mode!="off": f.write("seams=true\n")
    return dest/"parts.toml"

def main():
    p=argparse.ArgumentParser()
    p.add_argument("binary",type=Path)
    p.add_argument("--stock",type=Path,default=Path("content/parts.toml"))
    p.add_argument("--out",type=Path,required=True)
    p.add_argument("--reuse-chain",action="store_true",help="reuse already captured chain controls from this exact binary")
    args=p.parse_args();binary=args.binary.resolve();stock=args.stock.resolve();out=args.out.resolve();out.mkdir(parents=True,exist_ok=True)
    env=os.environ.copy();env.pop("ASTRAL_KSP_PARTS",None)
    env.update(SDL_VIDEODRIVER="offscreen",SDL_AUDIODRIVER="dummy",ASTRAL_EXPLORERS_VULKAN_DEBUG="1",ASTRAL_EXPLORERS_VULKAN_MSAA="1",ASTRAL_EXPLORERS_VERIFY_CAPTURE="3")
    # Neutral decorative codes only. The separation is a visual editor pose
    # (not a physical test or any actual hardware connection).
    designs={
        "chain":"KSP7 0 ~0280a~0281a~0280a\n",
        "mismatch":"KSP7 0 ~0280a~0260a\n",
        "gap":"KSP7 0 ~0280a~0281a;1,-1,0,-20,0,0,0,0\n",
        "single":"KSP7 0 ~0280a\n",
    }
    with tempfile.TemporaryDirectory(dir=out) as temp:
        t=Path(temp);stock_paths={mode:prepare_content(t/mode,stock,mode) for mode in ("on","off","missing","invalid","noart","missing-art")}
        def capture(case,mode):
            craft=t/(case+".craft");craft.write_text(designs[case])
            tag=f"{case}-{mode}"
            png=out/(tag+".png");kfr=out/(tag+".kfr")
            if case=="chain" and args.reuse_chain:
                log=(out/(tag+".log")).read_bytes()
                if not kfr.is_file() or not png.is_file() or b"3 identical Vulkan capture frames" not in log or b"Validation Error" in log:
                    raise ValueError("missing/invalid previous chain control")
                return kfr,png
            e={**env,"ASTRAL_STOCK_PARTS":str(stock_paths[mode]),"ASTRAL_EXPLORERS_RECORD_FRAME":str(kfr)}
            call([str(binary),"--capture",str(png),"bay","--craft",str(craft)],e,out/(tag+".log"))
            return kfr,png
        for case in designs:
            off,off_png=capture(case,"off")
            on,on_png=capture(case,"on")
            if case=="chain":
                slots=change_slots(frame(off),frame(on))
                if slots!={0,1,2} or off_png.read_bytes()==on_png.read_bytes():
                    raise ValueError(f"expected both cosmetic joins across three neutral pieces, got slots {slots}")
                for mode in ("missing","invalid"):
                    fallback,png=capture(case,mode)
                    if fallback.read_bytes()!=off.read_bytes() or png.read_bytes()!=off_png.read_bytes():
                        raise ValueError(f"{mode} metadata did not preserve original rounded art")
                absent,absent_png=capture(case,"noart")
                missing_art,missing_art_png=capture(case,"missing-art")
                if absent.read_bytes()!=missing_art.read_bytes() or absent_png.read_bytes()!=missing_art_png.read_bytes():
                    raise ValueError("missing art did not preserve procedural fallback")
                replay=out/"chain-on-replay.png"
                replay_env={**env,"ASTRAL_STOCK_PARTS":str(stock_paths["on"]),"ASTRAL_EXPLORERS_VERIFY_REPLAY":"3"}
                replay_env.pop("ASTRAL_EXPLORERS_RECORD_FRAME",None)
                replay_env.pop("ASTRAL_EXPLORERS_VERIFY_CAPTURE",None)
                call([str(binary),"--replay-frame",str(on),str(replay)],replay_env,out/"chain-on-replay.log")
                if replay.read_bytes()!=on_png.read_bytes():raise ValueError("morphed native replay differs")
                print("chain: all and only cosmetic vertex positions/normals changed on slots 0,1,2; all other KFR batches identical; missing/invalid metadata and absent/missing art controls exact, replay PNG exact")
            else:
                if on.read_bytes()!=off.read_bytes() or on_png.read_bytes()!=off_png.read_bytes():
                    raise ValueError(f"{case}: unexpectedly morphed cosmetic shape")
                print(f"{case}: complete on/off KFR and PNG byte-identical")

if __name__=="__main__":main()
