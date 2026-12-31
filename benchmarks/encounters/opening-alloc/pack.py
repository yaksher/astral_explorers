"""Verify pins and raw observations. Export only the portable projections."""
import argparse
import csv
from hashlib import sha256
import json
import lzma
from pathlib import Path

from analyze import ALL, FLY, HERE, WORKERS, save
from controls import check
from run import verify

ARMS = (("stock","grants","observed","fly-stock"),("trial","reuse","candidate","fly-reuse"))
TABLES = ("calls","sites","retained","attempts")
REVISION = "525f8ccf0a14e21313cb15b7510b9045006962ab"


def digest(file):
    return sha256(file.read_bytes()).hexdigest()


def build(arm):
    pin = verify(arm)
    assert (arm/"revision").read_text().strip() == REVISION
    artifacts = [r for r in map(json.loads,(arm/"log.json").read_text().splitlines())
                 if r["reason"]=="compiler-artifact" and "astral-explorers" in r["package_id"]]
    assert artifacts and all(not r["fresh"] and Path(r["target"]["src_path"]).is_relative_to(
        arm/"source") for r in artifacts)
    assert sum(bool(r["executable"]) for r in artifacts)==1
    if arm.name in ("reuse","controls"):
        assert (arm/"patch.sha").read_text().strip()==digest(HERE/"reuse.patch")
    return digest(pin)


def pack(root, dest):
    dest.mkdir()
    fingerprints = []
    for label,name in (("initial","stock"),("stock","grants"),("trial","reuse"),("tests","controls")):
        arm = root/name
        if label == "initial" and not arm.exists():
            continue
        fingerprints.append(dict(arm=label,sha256=build(arm),revision=REVISION,
                                 patch=digest(HERE/"reuse.patch") if name in ("reuse","controls") else ""))
    save(dest/"pins.csv",fingerprints)
    check(root/"check",dest/"controls.csv")
    manifest = []
    ter = {}
    for label,_,parked,fly in ARMS:
        folder = dest/label
        folder.mkdir()
        for name in TABLES:
            with lzma.open(folder/(name+".csv.xz"),"xt",newline="",preset=4) as out:
                writer = csv.writer(out,lineterminator="\n")
                header = None
                for w in WORKERS:
                    for case in ALL:
                        src = root/(fly if case in FLY else parked)/w/case
                        assert not (src/"output.log").read_bytes()
                        if name=="calls":
                            final = (src/"final.ter").read_bytes()
                            assert ter.setdefault(case,final)==final
                            manifest.append(dict(arm=label,workers=w,case=case,final_ter=sha256(final).hexdigest(),
                                **{k:digest(src/(k+".csv")) for k in TABLES}))
                        with (src/(name+".csv")).open() as f:
                            records=csv.reader(f,strict=True)
                            fields=next(records)
                            if header is None:
                                header=fields
                                writer.writerow(["workers","case",*fields])
                            assert fields==header
                            for r in records:
                                assert len(r)==len(header)
                                writer.writerow([w,case,*r])
    save(dest/"manifest.csv",manifest)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw",type=Path)
    parser.add_argument("out",type=Path)
    args=parser.parse_args()
    pack(args.raw.resolve(),args.out)
