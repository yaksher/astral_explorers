"""Verify the generated atlas against local DEM files in headless Chromium."""

import argparse
import json
from pathlib import Path
import re
import struct
import subprocess
from tempfile import NamedTemporaryFile, TemporaryDirectory
from zipfile import ZipFile

import gallery


def samples(world, archive):
    """Decode four cells at each level independently of the browser."""
    raw = (gallery.ROOT / world["download"]).read_bytes()
    _, width, mask, scale = struct.unpack_from("<4sHHf", raw)
    name = world["body"].lower() + ".weights"
    extra = archive.read(name) if name in archive.namelist() else b""
    count, remainder = divmod(len(raw) - 12, 2 + mask)
    if remainder or len(extra) % count:
        raise ValueError(f"Incorrect plane length for {name}")
    start = 0
    result = []
    while width >= 8:
        cells = width * width // 2
        tests = []
        for i in (0, cells // 3, cells // 2 + 1, cells - 1):
            j = start + i
            height = struct.unpack_from("<h", raw, 12 + j * 2)[0] * scale
            support = raw[12 + 2 * count + j] if mask else 255
            layers = list(extra[j::count])
            layers.append(support - sum(layers))
            if mask:
                layers.append(255 - support)
            tests.append((i, height, support, layers))
        result.append((width, tests))
        start += cells
        width //= 2
    if start != count:
        raise ValueError(f"Unexpected level count for {name}")
    return result


EXERCISE = r"""
function require(ok,msg) {if(!ok)throw Error(msg);}
async function exercise() {
  let samples=0,levels=0;
  const expected=REPLACE_ME;
  require(current.body==="Titan" && mode==="origins","Direct link");
  require(worlds.length===Object.keys(expected).length,"Missing worlds");
  for (const [i,world] of worlds.entries()) {
    buttons[i].click();
    require(current.body===world.body,"Navigation");
    $("height").click();
    for(let attempt=0;!data&&attempt<100;attempt++)await new Promise(r=>setTimeout(r,10));
    require(data && plane && !$("grid").hidden,"Load "+world.body);
    require(document.documentElement.scrollWidth<=innerWidth,"Overflow "+world.body);
    $("origins").click();
    require(!$("shares").hidden && location.hash==="#"+world.body+"/sources","Sources");
    for(const [lod,[width,tests]] of expected[world.body].entries()){
      $("lod").value=lod;
      $("lod").dispatchEvent(new Event("input"));
      require($("map").width===width && $("map").height===width/2, "Size "+world.body+lod);
      for(const [idx,high,support,weights] of tests){
        require(high===plane.height(idx) && support===plane.weight(idx),"Data "+world.body+lod);
        require(weights.join(",")===plane.sources(idx).join(","),"Sources "+world.body+lod);
        samples++;
      }
      const rows=Array.from($("fractions").querySelectorAll("tr"));
      require(rows.length===tests[0][3].length, "Row count "+world.body);
      const surface=rows.reduce((v,r)=>v+parseFloat(r.children[1].textContent.replace("<","")),0);
      require(Math.abs(surface-100)<0.005,"Area sum "+world.body+lod+" "+surface);
      rows.forEach((row,c)=>{
       const b=row.querySelector("button");if(!b)return;
       b.click();
       const [x,y]=cell();
       require(plane.sources(y*width+x)[c]>0,"Jump "+world.body+lod+" "+c);
      });
      levels++;
    }
    $("mask").click();
    require(!$("grid").hidden && mode==="mask" && $("shares").hidden,"Mask");
    const before=cell();
    $("plane").dispatchEvent(new KeyboardEvent("keydown",{key:"ArrowRight"}));
    require(cell()[0]===(before[0]+1)%8,"Wrap key");
    $("globe").click();
    require($("grid").hidden && !$("photo").hidden,"Photo");
  }
  $("next").click();require(current.body==="Mercury","wrap next");
  $("prev").click();require(current.body==="Charon","wrap prev");
  $("allRecords").click();
  require($("archive").open && $("records").querySelectorAll("section").length===40,"page");
  $("records").querySelector("button").click();
  require($("records").querySelectorAll("section").length===80,"paging");
  for(const term of ["Io","1999 RQ36","Callisto","Ceres","nonexistent-a93"]){
    $("search").value=term;$("search").dispatchEvent(new Event("input"));
    const count = records.filter(r=>r.names.includes(normalize(term))).length;
    require($("records").querySelectorAll("section").length===Math.min(40,count),"search "+term);
  }
  $("close").click();require(!$("archive").open,"modal close");
  return "PASS "+worlds.length+" bodies "+levels+" levels "+samples+" samples, navigation and searches pass";
}
exercise().then(v=>document.body.dataset.qa=v).catch(err=>document.body.dataset.qa=err.stack);
"""


def check(folder, browser):
    with ZipFile(gallery.find.DATA / "provenance.zip") as archive:
        expected = {w["body"]: samples(w, archive) for w in gallery.inventory()["worlds"]}
    script = EXERCISE.replace("REPLACE_ME", json.dumps(expected, separators=(",", ":")))
    index = (folder / "index.html").read_text(encoding="utf-8")
    test = index.replace("</body>", f"<script>{script}</script></body>")
    with TemporaryDirectory() as profile, NamedTemporaryFile(
            mode="w", dir=folder, suffix=".html", encoding="utf-8") as page:
        page.write(test)
        page.flush()
        args = [
            browser, "--headless", "--no-first-run", "--disable-background-networking",
            "--disable-sync", "--disable-extensions", f"--user-data-dir={profile}",
            "--virtual-time-budget=8500", "--window-size=1280,850", "--dump-dom",
            Path(page.name).resolve().as_uri() + "#Titan/sources",
        ]
        run = subprocess.run(args, capture_output=True, encoding="utf-8", timeout=90)
    status = re.search(r'<body data-qa="([^"]+)"', run.stdout)
    if run.returncode or not status or not status[1].startswith("PASS "):
        detail = status[1] if status else run.stderr[-500:]
        raise SystemExit(f"Atlas check failed. {detail}")
    print(status[1])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("atlas", type=Path)
    parser.add_argument("--browser", default="chromium", help="path to Chrome or Chromium")
    args = parser.parse_args()
    check(args.atlas, args.browser)
