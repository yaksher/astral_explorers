#!/usr/bin/env python3
"""Guard capture/replay outputs before they can overwrite mission data."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def main():
    binary = Path(sys.argv[1]).resolve()
    tape = Path(__file__).resolve().parents[1] / "benchmarks/mission/lune.kmr"
    with tempfile.TemporaryDirectory(prefix="astral-capture-guard-") as root:
        root = Path(root)
        env = os.environ.copy()
        env.pop("ASTRAL_EXPLORERS_RECORD_FRAME", None)

        def reject(png, save, record=None):
            e = env.copy()
            if record:
                e["ASTRAL_EXPLORERS_RECORD_FRAME"] = str(record)
            run = subprocess.run(
                [
                    binary, "--capture", png, "recording", tape,
                    "--tick", "0", "--save-flight", save,
                ],
                capture_output=True, env=e, timeout=60,
            )
            assert run.returncode != 0, run
            assert b"Choose separate paths for flight data and capture outputs" in run.stderr, run

        save = root / "existing"
        save.mkdir()
        alias = f"{save}/../existing/1.kms"
        reject(alias, save)
        assert not list(save.iterdir())
        png = root / "out.png"
        reject(png, save, record=alias)
        assert not png.exists()
        assert not list(save.iterdir())

        # A dangling output symlink can refer to a slot not yet created.
        if os.name != "nt":
            link = root / "dangling.png"
            link.symlink_to(save / "1.kms")
            reject(link, save)
            assert link.is_symlink() and not link.exists()
            assert not list(save.iterdir())

        # The parent itself does not yet exist. The prospective guard
        # should catch this too, without creating a checkpoint directory.
        save = root / "missing"
        alias = f"{save}/../missing/1.kms"
        reject(alias, save)
        assert not save.exists()
        print("Capture output alias guards passed")


if __name__ == "__main__":
    main()
