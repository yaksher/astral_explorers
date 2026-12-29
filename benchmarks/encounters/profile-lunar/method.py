"""The desktop check is versioned independently from the game under test."""
from pathlib import Path
import subprocess

REV = '24966e1539181072dca76c82cb2978dc3ac1ba19'

def original(name):
    return subprocess.check_output(['git','show',f'{REV}:benchmarks/encounters/profile-desktop/{name}'],
                                   cwd=Path(__file__).resolve().parent,text=True)
