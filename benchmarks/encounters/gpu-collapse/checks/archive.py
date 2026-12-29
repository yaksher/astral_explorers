"""Save compact, replayable raw CSVs and the solver/kernel IDs alongside the report."""
from pathlib import Path
import shutil
import sys
import tarfile

from controls import CASES, HERE
from run import sha


def archive(directory, name):
    target = HERE/name
    target.mkdir()
    solver = directory.parent/"solver"
    header = directory.parent/"advance.h"
    assert sha(solver) == (directory/"solver.sha256").read_text().strip()
    metadata = "".join(sha(p)+"  "+p.name+"\n" for p in (solver,header))
    (target/"inputs.sha256").write_text(metadata)
    shutil.copyfile(directory/"summary.csv",target/"summary.csv")
    with tarfile.open(target/"traces.tar.gz","w:gz",format=tarfile.USTAR_FORMAT) as tar:
        for case in CASES:
            for steps in case.steps:
                path = directory/f"{case.name}-{case.mode}-{steps}"
                for file in ("nodes.csv","bonds.csv","events.csv","stats.csv","output.txt"):
                    entry = tar.gettarinfo(path/file,arcname=path.name+"/"+file)
                    entry.mtime = entry.uid = entry.gid = 0
                    entry.uname = entry.gname = ""
                    with (path/file).open("rb") as source:
                        tar.addfile(entry,source)


if __name__ == "__main__":
    archive(Path(sys.argv[1]),sys.argv[2])
