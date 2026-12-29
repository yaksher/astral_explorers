#!/bin/bash
set -euo pipefail
root=$(cd "$1" && pwd)
pilot=$(cd "$2" && pwd)
cd "$pilot"
sha=eefa29c768842aa2f5276cd81eab1d6406f92e500a31b3f8016be0c092f6ef7e
echo "$sha  llvm-tools.tar.xz" | shasum -a 256 -c -
prefix=llvm-tools-1.101.0-aarch64-apple-darwin/llvm-tools-preview/lib/rustlib/aarch64-apple-darwin
for file in bin/llvm-profdata bin/llvm-ar bin/llvm-dis lib/libLLVM.dylib; do
    tar -xOf llvm-tools.tar.xz "$prefix/$file" | cmp - "tool/$file"
done
ln -s "$pilot/tool" "$root/tool"
shasum -a 256 tool/bin/llvm-* tool/lib/libLLVM.dylib > "$root/tool.sha"
{ rustc -vV; cargo -V; clang --version; sw_vers; tool/bin/llvm-profdata --version; } > "$root/versions.txt"
grep '23.1.8-rust-1.101.0-stable' "$root/versions.txt"
