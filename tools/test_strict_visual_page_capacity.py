#!/usr/bin/env python3
"""Pair actual strict decorative visual loaders on synthetic neutral art."""
from pathlib import Path
import os
import struct
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BASE = "19288b3ea7bc6ad3c077a84c19c6e510bd095f69"
PAGE = 512 * 512 * 4

with tempfile.TemporaryDirectory(prefix="astral-exact-visual-pages-") as tmp:
    directory = Path(tmp)
    for variant in ("before", "after"):
        folder = directory / variant
        folder.mkdir()
        for name in ("imported_mesh.rs", "thumbnail_mesh.rs"):
            relative = "src/" + name
            source = (
                subprocess.check_output(["git", "show", f"{BASE}:{relative}"], cwd=ROOT)
                if variant == "before" else (ROOT / relative).read_bytes()
            )
            (folder / name).write_bytes(source)
        (folder / "mod.rs").write_text(
            'use super::{Vertex, HULL};\n#[path = "imported_mesh.rs"] mod imported;\n'
            'pub(crate) use imported::{visual_mesh, render_visual_thumbnail};\n'
        )
    harness = directory / "main.rs"
    harness.write_text(r'''
extern crate self as astral_explorers;
mod render { pub const ALBEDO_BYTES: usize = 512 * 512 * 4; }
#[derive(Debug, PartialEq, Clone, Copy)]
struct Vertex {
    pos: [f32; 3], normal: [f32; 3], color: u32, part: u32, logical: u32, slot: u32,
}
const HULL: u32 = 0xebece6ff;
mod before;
mod after;

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let path = std::path::Path::new(&args[2]);
    if args[1] == "reject" {
        assert!(before::visual_mesh(path).is_none());
        assert!(after::visual_mesh(path).is_none());
        assert!(before::render_visual_thumbnail(path).is_none());
        assert!(after::render_visual_thumbnail(path).is_none());
        return;
    }
    let a = before::visual_mesh(path).unwrap();
    let b = after::visual_mesh(path).unwrap();
    assert_eq!(a.vertices, b.vertices);
    assert_eq!(a.indices, b.indices);
    assert_eq!(a.pages, b.pages);
    assert_eq!(before::render_visual_thumbnail(path), after::render_visual_thumbnail(path));
    let capacity = |pages: &[Vec<u8>]| pages.iter().map(Vec::capacity).sum::<usize>();
    let len = b.pages.iter().map(Vec::len).sum::<usize>();
    assert_eq!(capacity(&b.pages), len);
    assert!(capacity(&b.pages) <= capacity(&a.pages));
    println!("{} pages, {} exact bytes, requested capacity {} -> {}",
             b.pages.len(), len, capacity(&a.pages), capacity(&b.pages));
}
''')
    binary = directory / "check"
    subprocess.run(["rustc", "--edition=2024", "-Awarnings", str(harness), "-o", str(binary)], check=True)
    for count in (1, 4, 16):
        fixtures = directory / str(count)
        fixtures.mkdir()
        mesh = fixtures / "art.aem"
        # Independent original decorative triangle, no dimensions from any
        # physical model. Every RGBA page is loaded by the strict art path.
        vertices = b"".join(
            struct.pack("<8fI", x, y, 0., 0., 0., 1., x, y, 1)
            for x, y in [(-1., -1.), (1., -1.), (0., 1.)]
        )
        mesh.write_bytes(
            b"AEM1" + struct.pack("<3I", 3, 3, count) + vertices
            + struct.pack("<3I", 0, 1, 2) + struct.pack(f"<{count}I", *range(count))
        )
        for i in range(count):
            row = bytes(v for x in range(512) for v in ((x+i*7)&255, (x*3+i)&255, (x+i*11)&255, 255))
            (fixtures / f"{i}.rgba").write_bytes(row * 512)
        subprocess.run([str(binary), "accept", str(mesh)], check=True, timeout=15)
        if count == 1:
            page = fixtures / "0.rgba"
            for size in (0, PAGE - 1, PAGE + 1):
                page.write_bytes(b"x" * size)
                subprocess.run([str(binary), "reject", str(mesh)], check=True, timeout=15)
            page.unlink()
            subprocess.run([str(binary), "reject", str(mesh)], check=True, timeout=15)
            page.mkdir()
            subprocess.run([str(binary), "reject", str(mesh)], check=True, timeout=15)
            page.rmdir()
            if hasattr(os, "symlink") and os.name == "posix":
                target = fixtures / "alias-target.rgba"
                target.write_bytes(b"x" * PAGE)
                page.symlink_to(target)
                subprocess.run([str(binary), "reject", str(mesh)], check=True, timeout=15)
                page.unlink()
            if hasattr(os, "mkfifo"):
                os.mkfifo(page)
                subprocess.run([str(binary), "reject", str(mesh)], check=True, timeout=15)
                page.unlink()
    print("Exact neutral art bytes, thumbnail output and malformed-page fallback: PASS")
