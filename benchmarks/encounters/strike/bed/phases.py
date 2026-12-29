"""Natural game-clock variants. Each output directory must be fresh."""
import argparse
import math
import os
from pathlib import Path
import run_bed

INPUTS = {
    "n-minus": "8000,0,7.8",
    "n-plus": "8000,0,8.2",
    "n-late": "8000,0,8.9",
    "o-minus": "4800,6400,4.6",
    "o-plus": "4800,6400,5",
    "o-late": "4800,6400,5.7",
    "steep": "6400,4800,6.4",
    "shallow": f"3200,{math.sqrt(53760000)},3.2",
    "near": "8000,0,595",
    "groove": "8000,0,8",
}

if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("folder", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("names", nargs='*')
    args = p.parse_args()
    for name in (args.names or INPUTS):
        print(name,flush=True)
        os.environ.pop("BED_TROUGH",None)
        if name=="groove":
            os.environ["BED_TROUGH"]="1"
        run_bed.capture(args.folder.resolve(), (args.out / name).resolve(),
                        "clear" if name == "near" else "normal", INPUTS[name])
