"""Neutral desktop art-route capture gate: actual editor only, no simulation."""
from pathlib import Path
import argparse, os, shutil, struct, subprocess, tempfile, tomllib, zlib

STRIDES=(12,20,40,4,64,32,32,32,32,56,1,20,1,20,64)
GEOMETRY=tuple(range(2,11))+(13,14)
def parse(path):
    data=path.read_bytes()
    if data[:4]!=b"KFR\x19" or len(data)<404+4*16:
        raise ValueError("unexpected KFR version/size")
    if zlib.crc32(data[:-4])!=struct.unpack_from("<I",data,len(data)-4)[0]:
        raise ValueError("bad KFR CRC")
    p=404; batches=[]
    for stride in STRIDES:
        n=struct.unpack_from("<I",data,p)[0]; end=p+4+n*stride
        if end>len(data)-4:raise ValueError("truncated batch")
        batches.append(data[p:end]);p=end
    if p!=len(data)-4:raise ValueError("unaccounted KFR bytes")
    return data[:404],batches

def run(args, env, log, outputs, frames=3):
    # Require new output from this process even in a reused directory.
    for path in outputs:
        path.unlink(missing_ok=True)
    result=subprocess.run(args,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,
                          timeout=max(120, frames))
    log.write_bytes(result.stdout)
    if result.returncode or any(message in result.stdout for message in
                                (b"Validation Error", b"Assertion failure", b"[mvk-error]")):
        raise RuntimeError(f"native capture failed, see {log}")
    if any(not path.is_file() or path.stat().st_size == 0 for path in outputs):
        raise RuntimeError(f"missing or empty native output, see {log}")

def main():
    p=argparse.ArgumentParser()
    p.add_argument("binary",type=Path);p.add_argument("--stock",type=Path,default=Path("content/parts.toml"))
    p.add_argument("--out",type=Path,required=True);p.add_argument("--query",default="NDS")
    p.add_argument("--code",type=int,default=420)
    p.add_argument("--hover",nargs=3,default=["80","145","0.65"])
    a=p.parse_args()
    binary=a.binary.resolve();stock=a.stock.resolve();out=a.out.resolve();out.mkdir(parents=True,exist_ok=True)
    base=os.environ.copy();base.pop("ASTRAL_KSP_PARTS",None)
    base.update(SDL_VIDEODRIVER="offscreen",SDL_AUDIODRIVER="dummy",ASTRAL_EXPLORERS_VULKAN_DEBUG="1",ASTRAL_EXPLORERS_VULKAN_MSAA="1",ASTRAL_EXPLORERS_VERIFY_CAPTURE="3")
    def capture(name,manifest,hover=False):
        png=out/(name+".png");kfr=out/(name+".kfr")
        env={**base,"ASTRAL_STOCK_PARTS":str(manifest),"ASTRAL_EXPLORERS_RECORD_FRAME":str(kfr)}
        cmd=[str(binary),"--capture",str(png),"bay","--find",a.query]
        if hover:cmd+=["--hover-preview",*a.hover]
        run(cmd,env,out/(name+".log"),[png,kfr])
        return parse(kfr)
    with tempfile.TemporaryDirectory(dir=out) as t:
        temp=Path(t)
        none=temp/"none";bad=temp/"bad";valid=temp/"valid"
        none.mkdir();(bad/"art").mkdir(parents=True);(valid/"art").mkdir(parents=True)
        for directory in (none,bad,valid):
            shutil.copyfile(stock,directory/"parts.toml")
        row=next(p for p in tomllib.loads((stock.parent/"art/visuals.toml").read_text())["parts"] if p["code"]==a.code)
        source=stock.parent/"art"/row["model"]
        # Isolate the preview test from other artwork and fitted hull
        # routes, even when the default bay design includes fitted shells.
        shutil.copyfile(source,valid/"art/model.aem")
        for page in source.parent.glob("*.rgba"):
            shutil.copyfile(page,valid/"art"/page.name)
        (valid/"art/visuals.toml").write_text(f'[[parts]]\ncode={a.code}\nmodel="model.aem"\n')
        (bad/"art/visuals.toml").write_text(f'[[parts]]\ncode={a.code}\nmodel="bad.aem"\n')
        (bad/"art/bad.aem").write_bytes(b"AEM1")
        absent=capture("absent",none/"parts.toml")
        malformed=capture("malformed",bad/"parts.toml")
        if (out/"absent.kfr").read_bytes()!=(out/"malformed.kfr").read_bytes() or (out/"absent.png").read_bytes()!=(out/"malformed.png").read_bytes():
            raise ValueError("malformed art did not preserve complete no-art capture")
        art=capture("art",valid/"parts.toml")
        hover=capture("hover",valid/"parts.toml",True)
        for other in (art,hover):
            if any(other[1][i]!=absent[1][i] for i in GEOMETRY):
                raise ValueError("non-thumbnail model geometry changed")
        if art[1][12]==absent[1][12] or art[1][12]==hover[1][12]:
            raise ValueError("art tile or hover texture did not change")
        if (out/"art.png").read_bytes()==(out/"absent.png").read_bytes() or (out/"art.png").read_bytes()==(out/"hover.png").read_bytes():
            raise ValueError("expected visible art/hover image differences")
        # Actual independent native replay of both neutral editor captures.
        env=base.copy();env.pop("ASTRAL_EXPLORERS_RECORD_FRAME",None);env.pop("ASTRAL_EXPLORERS_VERIFY_CAPTURE",None)
        env.update(ASTRAL_EXPLORERS_VERIFY_REPLAY="3",ASTRAL_STOCK_PARTS=str(stock))
        for name in ("art","hover"):
            replay=out/(name+"-replay.png")
            run([str(binary),"--replay-frame",str(out/(name+".kfr")),str(replay)],env,out/(name+"-replay.log"),[replay])
            if replay.read_bytes()!=(out/(name+".png")).read_bytes():raise ValueError("capture/replay mismatch")
    print("Neutral editor: absent/malformed complete KFR and PNG exact; stock geometry batches unchanged; art/hover PNG and thumbnail pixels changed; actual native replay exact")
if __name__=="__main__":main()
