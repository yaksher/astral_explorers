#!/usr/bin/env python3
"""Pair exact source-linked cold visual-only catalogue previews (Linux/Rust).

No desktop build, stock manifest, game simulation or native renderer needed.
Compile the real AEM reader and the unchanged preview construction/raster
methods from each checkout, exercising only independent decorative artwork.
"""
import argparse
import pathlib
import subprocess
import struct

ROOT = pathlib.Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--base', default='4e660edcfc1531e5226d099940eec57502ec855e')
parser.add_argument('--build', type=pathlib.Path, required=True)
args = parser.parse_args()
args.build.mkdir(parents=True, exist_ok=True)


def source(name, base):
    path = 'src/' + name
    return (subprocess.check_output(['git', '-C', ROOT, 'show', f'{args.base}:{path}'], text=True)
            if base else (ROOT / path).read_text())


def section(s, start, end):
    return s[s.index(start):s.index(end, s.index(start))]


for variant in ['baseline', 'candidate']:
    directory = args.build / variant
    directory.mkdir(exist_ok=True)
    base = variant == 'baseline'
    for name in ['imported_mesh.rs', 'thumbnail_mesh.rs']:
        (directory / name).write_text(source(name, base))
    p = source('part_preview.rs', base)
    preview = section(p, 'const SIDE:', '// Full turn') + section(p, 'pub(crate) const PHASES:', 'pub(crate) fn civilian')
    preview += section(p, 'pub(crate) struct Preview', '// Only visible previews')
    preview += section(p, '#[derive(Default)]\npub(crate) struct Scratch', 'impl Preview {')
    preview += 'impl Preview {\n' + section(p, '    fn from_geometry', '    pub(crate) fn animate(')
    preview += section(p, '    fn render(', '\n}\n\n#[cfg(test)]') + '\n}\n'
    # Only the same already-decoded independent visual data as the production
    # artwork branch. Never call the legacy vehicle constructor here.
    data = 'art.pixels' if base else 'art.pages.iter().map(Vec::as_slice)'
    preview += f'''
pub fn load(path: &std::path::Path, scratch: &mut Scratch) -> Option<Preview> {{
    let art = imported::visual_mesh(path)?;
    Preview::from_geometry(art.vertices, art.indices, {data}, scratch)
}}
impl Preview {{
    pub fn phase_image(&self, phase: u16, scratch: &mut Scratch, out: &mut Vec<u8>) -> bool {{
        self.render(phase, scratch, out).is_some()
    }}
    pub fn map_bytes(&self) -> &[u8] {{ &self.maps }}
}}
'''
    (directory / 'mod.rs').write_text('''use super::{Vertex,HULL};
#[path="imported_mesh.rs"] mod imported;
''' + preview)

# Keep each version in the same optimized binary so correctness can directly
# compare every byte (not hashes); alternate process order for timing runs.
main = args.build / 'main.rs'
main.write_text((ROOT / 'tools/bench_neutral_preview.rs').read_text())
subprocess.run(['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'codegen-units=8', '-Awarnings', main,
                '-o', args.build / 'bench'], check=True)

# Neutral synthetic multilayer control with separate colored triangles and
# one model without textures. Original runtime loader validates these too.
for layers in [0, 2, 5, 16]:
    directory = args.build / str(layers)
    directory.mkdir(exist_ok=True)
    vertices, indices = [], []
    for i in range(max(1, layers)):
        # One offset, nondegenerate plane per layer, each with wrapped UVs.
        base = len(vertices)
        for x, y in [(-1., -1.), (1., -1.), (0., 1.)]:
            vertices.append(struct.pack('<8fI', x, y, i / 8, 0., 0., 1., x * .7, y * 2, i + 1 if layers else 0))
        indices.extend([base, base + 1, base + 2])
    data = (b'AEM1' + struct.pack('<3I', len(vertices), len(indices), layers)
            + b''.join(vertices) + struct.pack(f'<{len(indices)}I', *indices)
            + struct.pack(f'<{layers}I', *range(layers)))
    (directory / 'control.aem').write_bytes(data)
    # One deterministic original tile repeated; all channels and layer
    # offsets vary independently across the actual 512x512 map.
    for i in range(layers):
        row = bytes(v for x in range(512) for v in ((x+i*7)&255,(x*3+i*13)&255,(x*11+i)&255,255))
        (directory / f'{i}.rgba').write_bytes(row * 512)
