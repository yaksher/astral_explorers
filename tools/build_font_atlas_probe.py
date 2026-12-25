#!/usr/bin/env python3
"""Extract the exact old Vulkan font function for a source-linked native probe."""
import argparse
from pathlib import Path
import subprocess
ROOT = Path(__file__).resolve().parents[1]
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('output', type=Path)
p.add_argument('--base', default='7fc60da58b79fd9738d5936f333e719ac1de7570')
a = p.parse_args()
s = subprocess.check_output(['git', '-C', ROOT, 'show', f'{a.base}:native/vulkan/host.c'], text=True)
start = s.index('static bool font(Renderer *r,SDL_GPUCommandBuffer *cmd) {')
end = s.index('static bool setup(Renderer *r){', start)
a.output.parent.mkdir(parents=True, exist_ok=True)
a.output.write_text(s[start:end].replace('static bool font(', 'static bool legacy_font(', 1))
