#!/bin/bash
# Optional network step only when the pinned archive is not already present.
set -euo pipefail
cd "$1"
sysroot=$(rustc --print sysroot)
manifest="$sysroot/lib/rustlib/multirust-channel-manifest.toml"
item=llvm-tools-1.101.0-aarch64-apple-darwin
url="https://static.rust-lang.org/dist/2026-12-24/$item.tar.xz"
hash=eefa29c768842aa2f5276cd81eab1d6406f92e500a31b3f8016be0c092f6ef7e
grep -FA5 '[pkg.llvm-tools-preview.target.aarch64-apple-darwin]' "$manifest" > component.txt
grep -Fx "xz_url = \"$url\"" component.txt
grep -Fx "xz_hash = \"$hash\"" component.txt
if [ ! -e llvm-tools.tar.xz ]; then
    curl --proto '=https' --fail --silent --show-error --max-time 120 -o llvm-tools.tar.xz "$url"
fi
echo "$hash  llvm-tools.tar.xz" | shasum -a 256 -c -
mkdir tool
part="$item/llvm-tools-preview/lib/rustlib/aarch64-apple-darwin"
tar -xf llvm-tools.tar.xz -C tool --strip-components 5 "$part/bin/llvm-profdata" \
    "$part/lib/libLLVM.dylib" "$part/bin/llvm-dis" "$part/bin/llvm-ar"
tool/bin/llvm-profdata --version | grep '23.1.8-rust-1.101.0-stable'
